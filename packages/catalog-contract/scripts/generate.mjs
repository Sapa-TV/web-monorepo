import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateApi } from "swagger-typescript-api";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const input = resolve(packageRoot, "../../generated/catalog.openapi.json");
const transportInput = resolve(
	packageRoot,
	"../../generated/catalog.transport.json",
);
const output = resolve(packageRoot, "generated");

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

const transport = JSON.parse(await readFile(transportInput, "utf8"));
const requiredTransportKeys = [
	"version",
	"archiveFormat",
	"manifestPath",
	"mediaType",
];
const missingKeys = requiredTransportKeys.filter(
	(key) => transport[key] === undefined,
);
if (missingKeys.length > 0) {
	throw new Error(`catalog transport is missing: ${missingKeys.join(", ")}`);
}

const [contract] = files;
const transportSource = `// Generated from generated/catalog.transport.json. Do not edit.

export const CATALOG_TRANSPORT = ${JSON.stringify(transport, null, 2)} as const;
`;

await rm(output, { recursive: true, force: true });
await mkdir(output, { recursive: true });
await writeFile(
	join(output, `${contract.fileName}${contract.fileExtension}`),
	`// Generated from generated/catalog.openapi.json by swagger-typescript-api. Do not edit.\n\n${contract.fileContent}`,
);
await writeFile(join(output, "transport.ts"), transportSource);
