use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, Cursor, Write};
use std::iter::once;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use catalog_model::catalog::EmoteCatalogManifest;
use catalog_model::transport::MANIFEST_PATH;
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
    #[error("invalid catalog manifest: {0}")]
    ManifestJson(#[from] serde_json::Error),
    #[error("catalog manifest has an empty emote code")]
    EmptyCode,
    #[error("catalog manifest has duplicate emote code: {0}")]
    DuplicateCode(String),
    #[error("catalog manifest has duplicate archive path: {0}")]
    DuplicatePath(String),
    #[error("catalog archive path is reserved for the manifest: {0}")]
    ReservedPath(String),
    #[error("failed to read catalog asset {asset} at {path}: {source}")]
    Asset {
        asset: String,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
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
    bytes: Arc<[u8]>,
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
        let manifest: EmoteCatalogManifest = serde_json::from_slice(&manifest_bytes)?;
        let manifest_json = serde_json::to_vec(&manifest)?;

        let mut codes = HashSet::new();
        let mut paths = HashSet::new();
        let mut asset_files = BTreeMap::new();

        for emote in &manifest.emotes {
            if emote.code.is_empty() {
                return Err(CatalogError::EmptyCode);
            }
            if !codes.insert(emote.code.as_str()) {
                return Err(CatalogError::DuplicateCode(emote.code.clone()));
            }

            for archive_path in once(&emote.path).chain(emote.poster.iter()) {
                let relative = archive_path.as_str();
                if relative == MANIFEST_PATH {
                    return Err(CatalogError::ReservedPath(relative.to_string()));
                }
                if !paths.insert(relative.to_string()) {
                    return Err(CatalogError::DuplicatePath(relative.to_string()));
                }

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
            writer.start_file(archive_path.as_str(), options)?;
            writer.write_all(&bytes)?;
        }

        let bytes: Arc<[u8]> = Arc::from(writer.finish()?.into_inner());
        let digest = Sha256::digest(&bytes);
        let etag = format!("\"{}\"", URL_SAFE_NO_PAD.encode(digest));

        Ok(Self { bytes, etag })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn etag(&self) -> &str {
        &self.etag
    }

    pub fn is_not_modified(&self, if_none_match: Option<&str>) -> bool {
        if_none_match.is_some_and(|header| {
            header.split(',').any(|candidate| {
                let candidate = candidate.trim();
                candidate == "*"
                    || candidate == self.etag
                    || candidate.strip_prefix("W/") == Some(self.etag.as_str())
            })
        })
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
