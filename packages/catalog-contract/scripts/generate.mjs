import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateApi } from "swagger-typescript-api";
import Ajv2020 from "ajv/dist/2020.js";
import standaloneCode from "ajv/dist/standalone/index.js";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const input = resolve(packageRoot, "../../generated/catalog.openapi.json");
const transportInput = resolve(
	packageRoot,
	"../../generated/catalog.transport.json",
);
const output = resolve(packageRoot, "generated");
const check = process.argv.includes("--check");

const { files } = await generateApi({
	input,
	generateClient: false,
	enumStyle: "union",
	modular: true,
	silent: true,
});

if (files.length !== 1 || files[0].fileName !== "data-contracts") {
	const names = files
		.map((file) => `${file.fileName}${file.fileExtension}`)
		.join(", ");
	throw new Error(`expected only data-contracts.ts, got: ${names}`);
}

const openapi = JSON.parse(await readFile(input, "utf8"));
const transport = JSON.parse(await readFile(transportInput, "utf8"));
const requiredTransportKeys = [
	"version",
	"archiveFormat",
	"manifestPath",
	"mediaType",
	"versionHeader",
	"limits",
	"compatibility",
];
const missingKeys = requiredTransportKeys.filter(
	(key) => transport[key] === undefined,
);
if (missingKeys.length > 0) {
	throw new Error(`catalog transport is missing: ${missingKeys.join(", ")}`);
}
for (const key of [
	"maxArchiveBytes",
	"maxArchiveEntries",
	"maxAssetBytes",
	"maxEmoteCount",
	"maxManifestBytes",
	"maxTotalUncompressedBytes",
]) {
	const value = transport.limits?.[key];
	if (!Number.isInteger(value) || value <= 0) {
		throw new Error(
			`catalog transport limit ${key} must be a positive integer.`,
		);
	}
}
const compatibility = transport.compatibility;
if (
	compatibility?.manifestChanges !== "additive-within-transport-version" ||
	compatibility?.breakingChanges !==
		"new-transport-version-and-coordinated-release" ||
	compatibility?.extensionSupport !== "exact-transport-version"
) {
	throw new Error("catalog transport compatibility policy is not recognized.");
}

const schema = openapi?.components?.schemas;
if (typeof schema !== "object" || schema === null) {
	throw new Error("catalog contract has no component schemas.");
}
const emoteFormats = schema?.EmoteFormat?.enum;
if (
	!Array.isArray(emoteFormats) ||
	!emoteFormats.every((value) => typeof value === "string")
) {
	throw new Error("catalog contract has no EmoteFormat enum.");
}
const archivePathPattern = schema?.ArchivePath?.pattern;
if (typeof archivePathPattern !== "string" || archivePathPattern === "") {
	throw new Error("catalog contract has no ArchivePath pattern.");
}
new RegExp(archivePathPattern);
if (
	schema?.EmoteCatalogManifest?.properties?.emotes?.maxItems !==
	transport.limits.maxEmoteCount
) {
	throw new Error(
		"catalog contract emote limit does not match transport limits.",
	);
}

function rewriteRefs(value) {
	if (Array.isArray(value)) return value.map(rewriteRefs);
	if (typeof value !== "object" || value === null) return value;
	const result = {};
	for (const [key, child] of Object.entries(value)) {
		result[key] =
			key === "$ref" && typeof child === "string"
				? child.replace("#/components/schemas/", "#/$defs/")
				: rewriteRefs(child);
	}
	return result;
}

const manifestSchema = {
	$schema: "https://json-schema.org/draft/2020-12/schema",
	$id: "urn:sapa-tv:catalog-manifest",
	$ref: "#/$defs/EmoteCatalogManifest",
	$defs: rewriteRefs(schema),
};

const ajv = new Ajv2020({
	allErrors: true,
	code: { esm: true, source: true },
	strict: true,
});
const validateManifest = ajv.compile(manifestSchema);
const validatorSource = `// Generated from generated/catalog.openapi.json. Do not edit.\n${standaloneCode(ajv, validateManifest)}`;
const validatorTypes = `// Generated from generated/catalog.openapi.json. Do not edit.

export interface CatalogManifestValidationError {
	instancePath?: string;
	message?: string;
}

export interface CatalogManifestValidator {
	(data: unknown): boolean;
	errors?: CatalogManifestValidationError[] | null;
}

export declare const validate: CatalogManifestValidator;
export default validate;
`;

const [contract] = files;
const transportSource = `// Generated from generated/catalog.transport.json. Do not edit.

export const CATALOG_TRANSPORT = ${JSON.stringify(transport, null, 2)} as const;
`;
const runtimeSource = `// Generated from generated/catalog.openapi.json. Do not edit.

export const EMOTE_FORMATS = ${JSON.stringify(emoteFormats, null, 2)} as const;
export const ARCHIVE_PATH_PATTERN =
	${JSON.stringify(archivePathPattern)};
export const CATALOG_MANIFEST_SCHEMA = ${JSON.stringify(manifestSchema, null, 2)};
`;

const contractSource = `// Generated from generated/catalog.openapi.json by swagger-typescript-api. Do not edit.\n\n${contract.fileContent}`;
const expectedFiles = new Map([
	[`${contract.fileName}${contract.fileExtension}`, contractSource],
	["transport.ts", transportSource],
	["runtime.ts", runtimeSource],
	["validator.js", validatorSource],
	["validator.d.ts", validatorTypes],
]);

if (check) {
	let entries;
	try {
		entries = await readdir(output);
	} catch (error) {
		if (error?.code === "ENOENT") {
			throw new Error(
				`catalog contract generated directory is missing: ${output}`,
			);
		}
		throw error;
	}
	const unexpected = entries.filter((name) => !expectedFiles.has(name));
	const stale = [];
	for (const [name, content] of expectedFiles) {
		try {
			if ((await readFile(join(output, name), "utf8")) !== content) {
				stale.push(name);
			}
		} catch (error) {
			if (error?.code === "ENOENT") {
				stale.push(name);
				continue;
			}
			throw error;
		}
	}
	if (stale.length > 0 || unexpected.length > 0) {
		const details = [];
		if (stale.length > 0) {
			details.push(`stale: ${stale.join(", ")}`);
		}
		if (unexpected.length > 0) {
			details.push(`unexpected: ${unexpected.join(", ")}`);
		}
		throw new Error(
			`catalog contract generated files do not match: ${details.join("; ")}`,
		);
	}
	console.log(`catalog contract generated files are up to date: ${output}`);
} else {
	await rm(output, { recursive: true, force: true });
	await mkdir(output, { recursive: true });
	await writeFile(
		join(output, `${contract.fileName}${contract.fileExtension}`),
		contractSource,
	);
	await writeFile(join(output, "transport.ts"), transportSource);
	await writeFile(join(output, "runtime.ts"), runtimeSource);
	await writeFile(join(output, "validator.js"), validatorSource);
	await writeFile(join(output, "validator.d.ts"), validatorTypes);
}
