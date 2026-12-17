import { CATALOG_TRANSPORT } from "@sapa-tv-ru/catalog-contract";
import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import { unzipSync } from "fflate";
import {
	CatalogValidationError,
	isSafeArchivePath,
	validateManifest,
} from "./validation";

export interface DecodedArchive {
	manifest: EmoteCatalogManifest;
	assets: Map<string, Uint8Array>;
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

export function decodeCatalogArchive(archive: Uint8Array): DecodedArchive {
	if (CATALOG_TRANSPORT.archiveFormat !== "zip") {
		throw new CatalogValidationError(
			`Unsupported catalog archive format: ${CATALOG_TRANSPORT.archiveFormat}.`,
		);
	}

	let files: Record<string, Uint8Array>;
	try {
		files = unzipSync(archive);
	} catch (error) {
		throw new CatalogValidationError(
			`Catalog archive is not a valid ZIP file: ${errorMessage(error)}`,
		);
	}

	for (const name of Object.keys(files)) {
		if (!isSafeArchivePath(name)) {
			throw new CatalogValidationError(
				`Catalog archive contains an invalid path: ${name}.`,
			);
		}
	}

	const manifestBytes = files[CATALOG_TRANSPORT.manifestPath];
	if (manifestBytes === undefined) {
		throw new CatalogValidationError(
			`Catalog archive has no ${CATALOG_TRANSPORT.manifestPath}.`,
		);
	}

	let manifestValue: unknown;
	try {
		manifestValue = JSON.parse(new TextDecoder().decode(manifestBytes));
	} catch (error) {
		throw new CatalogValidationError(
			`Catalog manifest is not valid JSON: ${errorMessage(error)}`,
		);
	}
	const manifest = validateManifest(manifestValue);

	const assets = new Map<string, Uint8Array>();
	for (const emote of manifest.emotes) {
		const paths = emote.poster ? [emote.path, emote.poster] : [emote.path];
		for (const path of paths) {
			const bytes = files[path];
			if (bytes === undefined) {
				throw new CatalogValidationError(
					`Catalog archive is missing the file ${path}.`,
				);
			}
			assets.set(path, bytes);
		}
	}
	return { manifest, assets };
}
