use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::iter;

use serde::de::Error as DeError;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::transport::{MANIFEST_PATH, MAX_EMOTE_COUNT};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidEmoteCode(&'static str);

impl fmt::Display for InvalidEmoteCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for InvalidEmoteCode {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, ToSchema)]
#[serde(transparent)]
#[schema(
    value_type = String,
    pattern = "\\S",
    description = "Emote code shown in chat. It must contain a non-whitespace character."
)]
pub struct EmoteCode(String);

impl EmoteCode {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidEmoteCode> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(InvalidEmoteCode(
                "emote code must contain a non-whitespace character",
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for EmoteCode {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidEmoteEntry(&'static str);

impl fmt::Display for InvalidEmoteEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for InvalidEmoteEntry {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EmoteEntry {
    code: EmoteCode,
    path: ArchivePath,
    #[serde(skip_serializing_if = "Option::is_none")]
    alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    poster: Option<ArchivePath>,
    format: EmoteFormat,
    animated: bool,
    source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attribution: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EmoteEntryData {
    code: EmoteCode,
    path: ArchivePath,
    alt: Option<String>,
    poster: Option<ArchivePath>,
    format: EmoteFormat,
    animated: bool,
    source: String,
    license: Option<String>,
    attribution: Option<String>,
}

impl EmoteEntry {
    pub fn new(
        code: EmoteCode,
        path: ArchivePath,
        format: EmoteFormat,
        animated: bool,
        source: impl Into<String>,
    ) -> Result<Self, InvalidEmoteEntry> {
        if path.as_str() == MANIFEST_PATH {
            return Err(InvalidEmoteEntry(
                "emote path must not point to the manifest",
            ));
        }
        Ok(Self {
            code,
            path,
            alt: None,
            poster: None,
            format,
            animated,
            source: source.into(),
            license: None,
            attribution: None,
        })
    }

    pub fn with_alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    pub fn with_poster(mut self, poster: ArchivePath) -> Result<Self, InvalidEmoteEntry> {
        if poster.as_str() == MANIFEST_PATH {
            return Err(InvalidEmoteEntry(
                "poster path must not point to the manifest",
            ));
        }
        if poster == self.path {
            return Err(InvalidEmoteEntry(
                "poster path must differ from the emote path",
            ));
        }
        self.poster = Some(poster);
        Ok(self)
    }

    pub fn with_license(mut self, license: impl Into<String>) -> Self {
        self.license = Some(license.into());
        self
    }

    pub fn with_attribution(mut self, attribution: impl Into<String>) -> Self {
        self.attribution = Some(attribution.into());
        self
    }

    pub fn code(&self) -> &EmoteCode {
        &self.code
    }

    pub fn path(&self) -> &ArchivePath {
        &self.path
    }

    pub fn alt(&self) -> Option<&str> {
        self.alt.as_deref()
    }

    pub fn poster(&self) -> Option<&ArchivePath> {
        self.poster.as_ref()
    }

    pub fn format(&self) -> EmoteFormat {
        self.format
    }

    pub fn animated(&self) -> bool {
        self.animated
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn license(&self) -> Option<&str> {
        self.license.as_deref()
    }

    pub fn attribution(&self) -> Option<&str> {
        self.attribution.as_deref()
    }
}

impl<'de> Deserialize<'de> for EmoteEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let data = EmoteEntryData::deserialize(deserializer)?;
        let mut entry = Self::new(
            data.code,
            data.path,
            data.format,
            data.animated,
            data.source,
        )
        .map_err(DeError::custom)?;
        if let Some(poster) = data.poster {
            entry = entry.with_poster(poster).map_err(DeError::custom)?;
        }
        if let Some(alt) = data.alt {
            entry = entry.with_alt(alt);
        }
        if let Some(license) = data.license {
            entry = entry.with_license(license);
        }
        if let Some(attribution) = data.attribution {
            entry = entry.with_attribution(attribution);
        }
        Ok(entry)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    TooManyEmotes { count: usize, max: usize },
    DuplicateCode(String),
    DuplicatePath(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyEmotes { count, max } => {
                write!(f, "catalog manifest has {count} emotes, maximum is {max}")
            }
            Self::DuplicateCode(code) => write!(f, "duplicate emote code: {code}"),
            Self::DuplicatePath(path) => write!(f, "duplicate archive path: {path}"),
        }
    }
}

impl Error for ManifestError {}

/// Manifest stored at the root of the catalog archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EmoteCatalogManifest {
    emotes: Vec<EmoteEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestData {
    emotes: Vec<EmoteEntry>,
}

impl EmoteCatalogManifest {
    pub fn new(emotes: Vec<EmoteEntry>) -> Result<Self, ManifestError> {
        if emotes.len() > MAX_EMOTE_COUNT {
            return Err(ManifestError::TooManyEmotes {
                count: emotes.len(),
                max: MAX_EMOTE_COUNT,
            });
        }
        let mut codes = HashSet::new();
        let mut paths = HashSet::new();
        for emote in &emotes {
            let code = emote.code.as_str();
            if !codes.insert(code) {
                return Err(ManifestError::DuplicateCode(code.to_string()));
            }
            for path in
                iter::once(emote.path.as_str()).chain(emote.poster.iter().map(ArchivePath::as_str))
            {
                if !paths.insert(path) {
                    return Err(ManifestError::DuplicatePath(path.to_string()));
                }
            }
        }
        Ok(Self { emotes })
    }

    pub fn emotes(&self) -> &[EmoteEntry] {
        &self.emotes
    }
}

impl<'de> Deserialize<'de> for EmoteCatalogManifest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let data = ManifestData::deserialize(deserializer)?;
        Self::new(data.emotes).map_err(DeError::custom)
    }
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;
