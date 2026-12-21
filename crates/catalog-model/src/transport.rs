use serde_json::json;

pub const TRANSPORT_VERSION: u32 = 1;
pub const TRANSPORT_VERSION_HEADER: &str = "x-catalog-transport-version";
pub const ARCHIVE_FORMAT: &str = "zip";
pub const MANIFEST_PATH: &str = "manifest.json";
pub const ARCHIVE_MEDIA_TYPE: &str = "application/zip";
pub const MAX_ARCHIVE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_EMOTE_COUNT: usize = 512;
pub const MAX_ARCHIVE_ENTRIES: usize = MAX_EMOTE_COUNT * 2 + 1;
pub const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: usize = 16 * 1024 * 1024;
pub const COMPATIBILITY_MANIFEST_CHANGES: &str = "additive-within-transport-version";
pub const COMPATIBILITY_BREAKING_CHANGES: &str = "new-transport-version-and-coordinated-release";
pub const COMPATIBILITY_EXTENSION_SUPPORT: &str = "exact-transport-version";

pub fn contract_transport() -> serde_json::Value {
    json!({
        "version": TRANSPORT_VERSION,
        "archiveFormat": ARCHIVE_FORMAT,
        "manifestPath": MANIFEST_PATH,
        "mediaType": ARCHIVE_MEDIA_TYPE,
        "versionHeader": TRANSPORT_VERSION_HEADER,
        "limits": {
            "maxArchiveBytes": MAX_ARCHIVE_BYTES,
            "maxArchiveEntries": MAX_ARCHIVE_ENTRIES,
            "maxAssetBytes": MAX_ASSET_BYTES,
            "maxEmoteCount": MAX_EMOTE_COUNT,
            "maxManifestBytes": MAX_MANIFEST_BYTES,
            "maxTotalUncompressedBytes": MAX_UNCOMPRESSED_BYTES,
        },
        "compatibility": {
            "breakingChanges": COMPATIBILITY_BREAKING_CHANGES,
            "extensionSupport": COMPATIBILITY_EXTENSION_SUPPORT,
            "manifestChanges": COMPATIBILITY_MANIFEST_CHANGES,
        },
    })
}
