// Generated from generated/catalog.transport.json. Do not edit.

export const CATALOG_TRANSPORT = {
  "archiveFormat": "zip",
  "compatibility": {
    "breakingChanges": "new-transport-version-and-coordinated-release",
    "extensionSupport": "exact-transport-version",
    "manifestChanges": "additive-within-transport-version"
  },
  "limits": {
    "maxArchiveBytes": 16777216,
    "maxArchiveEntries": 1025,
    "maxAssetBytes": 4194304,
    "maxEmoteCount": 512,
    "maxManifestBytes": 1048576,
    "maxTotalUncompressedBytes": 16777216
  },
  "manifestPath": "manifest.json",
  "mediaType": "application/zip",
  "version": 1,
  "versionHeader": "x-catalog-transport-version"
} as const;
