use std::error::Error;
use std::fmt;

use serde::de::Error as DeError;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidArchivePath(&'static str);

impl fmt::Display for InvalidArchivePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for InvalidArchivePath {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, ToSchema)]
#[serde(transparent)]
#[schema(
    value_type = String,
    pattern = "^(?!/)(?!.*[\\u0000-\\u001f\\u007f])(?!.*\\\\)(?!.*:)(?!.*[?#])(?!.*(?:^|/)\\.{1,2}(?:/|$))(?!.*//)(?!.*/$)[\\s\\S]+$",
    description = "Path of a file inside the catalog archive, relative to the archive root."
)]
pub struct ArchivePath(String);

impl ArchivePath {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidArchivePath> {
        let value = value.into();
        if value.is_empty() {
            return Err(InvalidArchivePath("archive path must not be empty"));
        }
        if value.chars().any(char::is_control) {
            return Err(InvalidArchivePath(
                "archive path must not contain control characters",
            ));
        }
        if value.contains('\\') {
            return Err(InvalidArchivePath("archive path must use forward slashes"));
        }
        if value.contains(':') {
            return Err(InvalidArchivePath(
                "archive path must not contain URL schemes or drive prefixes",
            ));
        }
        if value.contains('?') || value.contains('#') {
            return Err(InvalidArchivePath(
                "archive path must not contain query or fragment markers",
            ));
        }
        if value
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return Err(InvalidArchivePath(
                "archive path must be relative and must not contain empty or traversal segments",
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ArchivePath {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(DeError::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum EmoteFormat {
    Svg,
    Webp,
    Gif,
    Apng,
    Png,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EmoteEntry {
    pub code: String,
    /// Path to the emote image inside the archive.
    pub path: ArchivePath,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    /// Optional path to the poster image inside the archive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<ArchivePath>,
    /// Canonical image format, independent of the path extension.
    pub format: EmoteFormat,
    pub animated: bool,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
}

/// Manifest stored at the root of the catalog archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EmoteCatalogManifest {
    pub version: String,
    /// Emote entries with paths relative to the archive root.
    pub emotes: Vec<EmoteEntry>,
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;
