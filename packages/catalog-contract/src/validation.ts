import type {
	EmoteCatalogManifest,
	EmoteEntry,
} from "../generated/data-contracts";
import { ARCHIVE_PATH_PATTERN } from "../generated/runtime";
import { CATALOG_TRANSPORT } from "../generated/transport";
import validateSchema from "../generated/validator.js";

const archivePath = new RegExp(ARCHIVE_PATH_PATTERN);

export class CatalogValidationError extends Error {
	constructor(message: string) {
		super(message);
		this.name = "CatalogValidationError";
	}
}

export function isSafeArchivePath(value: unknown): value is string {
	return typeof value === "string" && archivePath.test(value);
}

function schemaErrorMessage(
	error: { instancePath?: string; message?: string } | undefined,
): string {
	if (error === undefined) return "catalog manifest does not match schema";
	const path = error.instancePath ?? "";
	return `catalog manifest${path.replaceAll("/", ".")} ${error.message ?? "is invalid"}`;
}

function requireAssetPath(value: string, context: string): string {
	if (!isSafeArchivePath(value)) {
		throw new CatalogValidationError(
			`${context} must be a relative archive path.`,
		);
	}
	if (value === CATALOG_TRANSPORT.manifestPath) {
		throw new CatalogValidationError(
			`${context} must not point to the manifest.`,
		);
	}
	return value;
}

export function parseCatalogManifest(value: unknown): EmoteCatalogManifest {
	if (!validateSchema(value)) {
		throw new CatalogValidationError(
			schemaErrorMessage(validateSchema.errors?.[0]),
		);
	}

	const source = value as EmoteCatalogManifest;
	const codes = new Set<string>();
	const paths = new Set<string>();
	const emotes: EmoteEntry[] = [];

	for (const [index, raw] of source.emotes.entries()) {
		const context = `manifest.emotes[${index}]`;
		if (codes.has(raw.code)) {
			throw new CatalogValidationError(`Duplicate emote code: ${raw.code}.`);
		}
		codes.add(raw.code);

		const path = requireAssetPath(raw.path, `${context}.path`);
		if (paths.has(path)) {
			throw new CatalogValidationError(`Duplicate archive path: ${path}.`);
		}
		paths.add(path);

		const poster =
			raw.poster === null || raw.poster === undefined
				? null
				: requireAssetPath(raw.poster, `${context}.poster`);
		if (poster !== null) {
			if (paths.has(poster)) {
				throw new CatalogValidationError(`Duplicate archive path: ${poster}.`);
			}
			paths.add(poster);
		}

		const entry: EmoteEntry = {
			code: raw.code,
			path,
			format: raw.format,
			animated: raw.animated,
			source: raw.source,
		};
		if (raw.alt !== null && raw.alt !== undefined) entry.alt = raw.alt;
		if (poster !== null) entry.poster = poster;
		if (raw.license !== null && raw.license !== undefined) {
			entry.license = raw.license;
		}
		if (raw.attribution !== null && raw.attribution !== undefined) {
			entry.attribution = raw.attribution;
		}
		emotes.push(entry);
	}

	return { emotes };
}
