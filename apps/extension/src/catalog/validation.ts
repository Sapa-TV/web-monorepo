import {
	ARCHIVE_PATH_PATTERN,
	CATALOG_TRANSPORT,
	EMOTE_FORMATS,
} from "@sapa-tv-ru/catalog-contract";
import type {
	EmoteCatalogManifest,
	EmoteEntry,
	EmoteFormat,
} from "@sapa-tv-ru/catalog-contract";

const ARCHIVE_PATH = new RegExp(ARCHIVE_PATH_PATTERN);

function isEmoteFormat(value: string): value is EmoteFormat {
	return (EMOTE_FORMATS as readonly string[]).includes(value);
}

export class CatalogValidationError extends Error {
	constructor(message: string) {
		super(message);
		this.name = "CatalogValidationError";
	}
}

export function isSafeArchivePath(value: unknown): value is string {
	return typeof value === "string" && ARCHIVE_PATH.test(value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function requireString(
	record: Record<string, unknown>,
	field: string,
	context: string,
): string {
	const value = record[field];
	if (typeof value !== "string") {
		throw new CatalogValidationError(`${context}.${field} must be a string.`);
	}
	return value;
}

function optionalString(
	record: Record<string, unknown>,
	field: string,
	context: string,
): string | null {
	const value = record[field];
	if (value === undefined || value === null) return null;
	if (typeof value !== "string") {
		throw new CatalogValidationError(
			`${context}.${field} must be a string when present.`,
		);
	}
	return value;
}

function requireArchivePath(
	record: Record<string, unknown>,
	field: string,
	context: string,
): string {
	const value = record[field];
	if (!isSafeArchivePath(value)) {
		throw new CatalogValidationError(
			`${context}.${field} must be a relative archive path.`,
		);
	}
	if (value === CATALOG_TRANSPORT.manifestPath) {
		throw new CatalogValidationError(
			`${context}.${field} must not point to the manifest.`,
		);
	}
	return value;
}

function optionalArchivePath(
	record: Record<string, unknown>,
	field: string,
	context: string,
): string | null {
	const value = record[field];
	if (value === undefined || value === null) return null;
	if (!isSafeArchivePath(value)) {
		throw new CatalogValidationError(
			`${context}.${field} must be a relative archive path when present.`,
		);
	}
	if (value === CATALOG_TRANSPORT.manifestPath) {
		throw new CatalogValidationError(
			`${context}.${field} must not point to the manifest.`,
		);
	}
	return value;
}

function parseEmote(
	value: unknown,
	index: number,
	codes: Set<string>,
	paths: Set<string>,
): EmoteEntry {
	const context = `emotes[${index}]`;
	if (!isRecord(value)) {
		throw new CatalogValidationError(`${context} must be an object.`);
	}

	const code = requireString(value, "code", context);
	if (code.trim() === "") {
		throw new CatalogValidationError(`${context}.code must not be empty.`);
	}
	if (codes.has(code)) {
		throw new CatalogValidationError(`Duplicate emote code: ${code}.`);
	}
	codes.add(code);

	const path = requireArchivePath(value, "path", context);
	if (paths.has(path)) {
		throw new CatalogValidationError(`Duplicate archive path: ${path}.`);
	}
	paths.add(path);

	const poster = optionalArchivePath(value, "poster", context);
	if (poster !== null) {
		if (paths.has(poster)) {
			throw new CatalogValidationError(`Duplicate archive path: ${poster}.`);
		}
		paths.add(poster);
	}

	const format = requireString(value, "format", context);
	if (!isEmoteFormat(format)) {
		throw new CatalogValidationError(
			`${context}.format must be a supported emote format.`,
		);
	}
	if (typeof value.animated !== "boolean") {
		throw new CatalogValidationError(`${context}.animated must be a boolean.`);
	}
	requireString(value, "source", context);
	const alt = optionalString(value, "alt", context);
	const license = optionalString(value, "license", context);
	const attribution = optionalString(value, "attribution", context);

	const entry: EmoteEntry = {
		code,
		path,
		format,
		animated: value.animated,
		source: value.source as string,
	};
	if (alt !== null) entry.alt = alt;
	if (poster !== null) entry.poster = poster;
	if (license !== null) entry.license = license;
	if (attribution !== null) {
		entry.attribution = attribution;
	}
	return entry;
}

export function validateManifest(value: unknown): EmoteCatalogManifest {
	if (!isRecord(value)) {
		throw new CatalogValidationError("Catalog manifest must be an object.");
	}
	const version = requireString(value, "version", "manifest");
	if (!Array.isArray(value.emotes)) {
		throw new CatalogValidationError("manifest.emotes must be an array.");
	}

	const codes = new Set<string>();
	const paths = new Set<string>();
	const emotes = value.emotes.map((emote, index) =>
		parseEmote(emote, index, codes, paths),
	);
	return { version, emotes };
}
