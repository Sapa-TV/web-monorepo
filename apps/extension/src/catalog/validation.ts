import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import type {
	EmoteCatalogManifest,
	EmoteEntry,
	EmoteFormat,
} from "@sapa-tv-ru/catalog-contract";

const EMOTE_FORMATS: ReadonlySet<string> = new Set([
	"svg",
	"webp",
	"gif",
	"apng",
	"png",
]);

export class CatalogValidationError extends Error {
	constructor(message: string) {
		super(message);
		this.name = "CatalogValidationError";
	}
}

export function isSafeArchivePath(value: unknown): value is string {
	if (typeof value !== "string" || value.length === 0) return false;
	if (value.startsWith("/")) return false;
	if (/[\u0000-\u001f\u007f]/.test(value)) return false;
	if (value.includes("\\")) return false;
	if (value.includes(":")) return false;
	if (value.includes("?") || value.includes("#")) return false;
	return !value
		.split("/")
		.some((segment) => segment === "" || segment === "." || segment === "..");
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
): void {
	const value = record[field];
	if (value !== undefined && typeof value !== "string") {
		throw new CatalogValidationError(
			`${context}.${field} must be a string when present.`,
		);
	}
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
	if (value === undefined) return null;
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
	if (!EMOTE_FORMATS.has(format)) {
		throw new CatalogValidationError(
			`${context}.format must be a supported emote format.`,
		);
	}
	if (typeof value.animated !== "boolean") {
		throw new CatalogValidationError(`${context}.animated must be a boolean.`);
	}
	requireString(value, "source", context);
	optionalString(value, "alt", context);
	optionalString(value, "license", context);
	optionalString(value, "attribution", context);

	const entry: EmoteEntry = {
		code,
		path,
		format: format as EmoteFormat,
		animated: value.animated,
		source: value.source as string,
	};
	if (typeof value.alt === "string") entry.alt = value.alt;
	if (poster !== null) entry.poster = poster;
	if (typeof value.license === "string") entry.license = value.license;
	if (typeof value.attribution === "string") {
		entry.attribution = value.attribution;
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
