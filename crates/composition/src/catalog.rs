use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Cursor, Write};
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use catalog_model::catalog::EmoteCatalogManifest;
use catalog_model::transport::{
    MANIFEST_PATH, MAX_ARCHIVE_BYTES, MAX_ASSET_BYTES, MAX_MANIFEST_BYTES, MAX_UNCOMPRESSED_BYTES,
};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("failed to read catalog directory {path}: {source}")]
    Root {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to read catalog manifest {path}: {source}")]
    Manifest {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("catalog manifest exceeds {MAX_MANIFEST_BYTES} bytes")]
    ManifestTooLarge,
    #[error("invalid catalog manifest: {0}")]
    ManifestJson(#[from] serde_json::Error),
    #[error("failed to read catalog asset {asset} at {path}: {source}")]
    Asset {
        asset: String,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("catalog asset {asset} exceeds {MAX_ASSET_BYTES} bytes")]
    AssetTooLarge { asset: String },
    #[error("catalog archive content exceeds {MAX_UNCOMPRESSED_BYTES} uncompressed bytes")]
    UncompressedTooLarge,
    #[error("catalog archive exceeds {MAX_ARCHIVE_BYTES} bytes")]
    ArchiveTooLarge,
    #[error("catalog asset {0} resolves outside the catalog directory")]
    AssetEscape(String),
    #[error("catalog asset {0} is not a regular file")]
    AssetNotFile(String),
    #[error("failed to build catalog archive: {0}")]
    Archive(#[from] ZipError),
    #[error("failed to write catalog archive: {0}")]
    ArchiveIo(#[from] io::Error),
}

#[non_exhaustive]
#[derive(Clone)]
pub struct CatalogArchive {
    bytes: Bytes,
    etag: String,
}

impl fmt::Debug for CatalogArchive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogArchive")
            .field("bytes", &self.bytes.len())
            .field("etag", &self.etag)
            .finish()
    }
}

impl CatalogArchive {
    pub fn load_from_dir(dir: &Path) -> Result<Self, CatalogError> {
        let root = fs::canonicalize(dir).map_err(|source| CatalogError::Root {
            path: dir.to_path_buf(),
            source,
        })?;
        let manifest_path = root.join(MANIFEST_PATH);
        let manifest_bytes = fs::read(&manifest_path).map_err(|source| CatalogError::Manifest {
            path: manifest_path.clone(),
            source,
        })?;
        if manifest_bytes.len() > MAX_MANIFEST_BYTES {
            return Err(CatalogError::ManifestTooLarge);
        }
        let manifest: EmoteCatalogManifest = serde_json::from_slice(&manifest_bytes)?;
        let manifest_json = serde_json::to_vec(&manifest)?;
        if manifest_json.len() > MAX_MANIFEST_BYTES {
            return Err(CatalogError::ManifestTooLarge);
        }

        let mut asset_files = BTreeMap::new();
        let mut total_uncompressed = manifest_json.len();

        for emote in manifest.emotes() {
            for archive_path in iter::once(emote.path()).chain(emote.poster()) {
                let relative = archive_path.as_str();
                let source_path = root.join(relative);
                let canonical =
                    fs::canonicalize(&source_path).map_err(|source| CatalogError::Asset {
                        asset: relative.to_string(),
                        path: source_path.clone(),
                        source,
                    })?;
                if !canonical.starts_with(&root) {
                    return Err(CatalogError::AssetEscape(relative.to_string()));
                }
                let metadata = fs::metadata(&canonical).map_err(|source| CatalogError::Asset {
                    asset: relative.to_string(),
                    path: source_path,
                    source,
                })?;
                if !metadata.is_file() {
                    return Err(CatalogError::AssetNotFile(relative.to_string()));
                }
                if metadata.len() > MAX_ASSET_BYTES as u64 {
                    return Err(CatalogError::AssetTooLarge {
                        asset: relative.to_string(),
                    });
                }
                total_uncompressed = total_uncompressed
                    .checked_add(metadata.len() as usize)
                    .ok_or(CatalogError::UncompressedTooLarge)?;
                if total_uncompressed > MAX_UNCOMPRESSED_BYTES {
                    return Err(CatalogError::UncompressedTooLarge);
                }
                asset_files.insert(relative.to_string(), canonical);
            }
        }

        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);

        writer.start_file(MANIFEST_PATH, options)?;
        writer.write_all(&manifest_json)?;

        for (archive_path, source_path) in &asset_files {
            let bytes = fs::read(source_path).map_err(|source| CatalogError::Asset {
                asset: archive_path.clone(),
                path: source_path.clone(),
                source,
            })?;
            if bytes.len() > MAX_ASSET_BYTES {
                return Err(CatalogError::AssetTooLarge {
                    asset: archive_path.clone(),
                });
            }
            writer.start_file(archive_path.as_str(), options)?;
            writer.write_all(&bytes)?;
        }

        let bytes = Bytes::from(writer.finish()?.into_inner());
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(CatalogError::ArchiveTooLarge);
        }
        let digest = Sha256::digest(&bytes);
        let etag = format!("\"{}\"", URL_SAFE_NO_PAD.encode(digest));

        Ok(Self { bytes, etag })
    }

    pub fn bytes(&self) -> Bytes {
        self.bytes.clone()
    }

    pub fn etag(&self) -> &str {
        &self.etag
    }
}

#[derive(Clone, Debug, Default)]
pub enum CatalogState {
    #[default]
    Unconfigured,
    Ready(Arc<CatalogArchive>),
}

impl CatalogState {
    pub fn load(dir: Option<&Path>) -> Result<Self, CatalogError> {
        match dir {
            None => Ok(Self::Unconfigured),
            Some(dir) => CatalogArchive::load_from_dir(dir)
                .map(Arc::new)
                .map(Self::Ready),
        }
    }
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;
