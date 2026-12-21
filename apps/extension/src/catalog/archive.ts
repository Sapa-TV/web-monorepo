import {
	CATALOG_TRANSPORT,
	CatalogValidationError,
	isSafeArchivePath,
	parseCatalogManifest,
} from "@sapa-tv-ru/catalog-contract";
import type { EmoteCatalogManifest } from "@sapa-tv-ru/catalog-contract";
import { unzip } from "fflate";

export interface DecodedArchive {
	manifest: EmoteCatalogManifest;
	assets: Map<string, Uint8Array>;
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

function unzipBounded(
	archive: Uint8Array,
	maxArchiveEntries: number,
	maxAssetBytes: number,
	maxManifestBytes: number,
	maxTotalUncompressedBytes: number,
): Promise<Record<string, Uint8Array>> {
	const names = new Set<string>();
	let entryCount = 0;
	let declaredTotal = 0;
	return new Promise<Record<string, Uint8Array>>((resolve, reject) => {
		unzip(
			archive,
			{
				filter: (info) => {
					entryCount += 1;
					if (entryCount > maxArchiveEntries) {
						throw new CatalogValidationError(
							`Catalog archive has more than ${maxArchiveEntries} entries.`,
						);
					}
					if (!isSafeArchivePath(info.name)) {
						throw new CatalogValidationError(
							`Catalog archive contains an invalid path: ${info.name}.`,
						);
					}
					if (names.has(info.name)) {
						throw new CatalogValidationError(
							`Catalog archive contains a duplicate path: ${info.name}.`,
						);
					}
					names.add(info.name);
					if (!Number.isInteger(info.originalSize) || info.originalSize < 0) {
						throw new CatalogValidationError(
							`Catalog archive entry ${info.name} has an invalid size.`,
						);
					}
					const entryLimit =
						info.name === CATALOG_TRANSPORT.manifestPath
							? maxManifestBytes
							: maxAssetBytes;
					if (info.originalSize > entryLimit) {
						throw new CatalogValidationError(
							`Catalog archive entry ${info.name} exceeds ${entryLimit} bytes.`,
						);
					}
					declaredTotal += info.originalSize;
					if (declaredTotal > maxTotalUncompressedBytes) {
						throw new CatalogValidationError(
							`Catalog archive exceeds ${maxTotalUncompressedBytes} uncompressed bytes.`,
						);
					}
					return true;
				},
			},
			(error, files) => {
				if (error) {
					reject(error);
					return;
				}
				resolve(files);
			},
		);
	});
}

export async function decodeCatalogArchive(
	archive: Uint8Array,
): Promise<DecodedArchive> {
	if (CATALOG_TRANSPORT.archiveFormat !== "zip") {
		throw new CatalogValidationError(
			`Unsupported catalog archive format: ${CATALOG_TRANSPORT.archiveFormat}.`,
		);
	}
	const limits = CATALOG_TRANSPORT.limits;
	if (archive.length > limits.maxArchiveBytes) {
		throw new CatalogValidationError(
			`Catalog archive exceeds ${limits.maxArchiveBytes} bytes.`,
		);
	}

	let files: Record<string, Uint8Array>;
	try {
		files = await unzipBounded(
			archive,
			limits.maxArchiveEntries,
			limits.maxAssetBytes,
			limits.maxManifestBytes,
			limits.maxTotalUncompressedBytes,
		);
	} catch (error) {
		if (error instanceof CatalogValidationError) throw error;
		throw new CatalogValidationError(
			`Catalog archive is not a valid ZIP file: ${errorMessage(error)}`,
		);
	}

	let actualTotal = 0;
	for (const [name, bytes] of Object.entries(files)) {
		actualTotal += bytes.length;
		if (name === CATALOG_TRANSPORT.manifestPath) {
			if (bytes.length > limits.maxManifestBytes) {
				throw new CatalogValidationError(
					`Catalog manifest exceeds ${limits.maxManifestBytes} bytes.`,
				);
			}
		} else if (bytes.length > limits.maxAssetBytes) {
			throw new CatalogValidationError(
				`Catalog archive entry ${name} exceeds ${limits.maxAssetBytes} bytes.`,
			);
		}
	}
	if (actualTotal > limits.maxTotalUncompressedBytes) {
		throw new CatalogValidationError(
			`Catalog archive exceeds ${limits.maxTotalUncompressedBytes} uncompressed bytes.`,
		);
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
	const manifest = parseCatalogManifest(manifestValue);

	const assets = new Map<string, Uint8Array>();
	const referenced = new Set<string>([CATALOG_TRANSPORT.manifestPath]);
	for (const emote of manifest.emotes) {
		const paths = emote.poster ? [emote.path, emote.poster] : [emote.path];
		for (const path of paths) {
			const bytes = files[path];
			if (bytes === undefined) {
				throw new CatalogValidationError(
					`Catalog archive is missing the file ${path}.`,
				);
			}
			referenced.add(path);
			assets.set(path, bytes);
		}
	}
	for (const name of Object.keys(files)) {
		if (!referenced.has(name)) {
			throw new CatalogValidationError(
				`Catalog archive contains an unreferenced file: ${name}.`,
			);
		}
	}
	return { manifest, assets };
}
