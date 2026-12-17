use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use catalog_model::catalog::EmoteCatalogManifest;
use catalog_model::transport::MANIFEST_PATH;
use uuid::Uuid;

use super::*;

struct TempCatalog {
    dir: PathBuf,
}

impl TempCatalog {
    fn new() -> Self {
        let dir = env::temp_dir().join(format!("sapa-catalog-test-{}", Uuid::now_v7().simple()));
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.dir.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }
}

impl Drop for TempCatalog {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.dir));
    }
}

fn manifest(version: &str, emotes: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "version": version,
        "emotes": emotes,
    }))
    .unwrap()
}

fn fixture() -> TempCatalog {
    let catalog = TempCatalog::new();
    catalog.write(
        "manifest.json",
        &manifest(
            "2026-12-17",
            serde_json::json!([
                {
                    "code": "Kappa",
                    "path": "emotes/kappa.svg",
                    "format": "svg",
                    "animated": false,
                    "source": "test"
                },
                {
                    "code": "Party",
                    "path": "emotes/party.webp",
                    "format": "webp",
                    "animated": true,
                    "source": "test",
                    "poster": "posters/party.png"
                }
            ]),
        ),
    );
    catalog.write("emotes/kappa.svg", b"<svg id=\"kappa\"/>");
    catalog.write("emotes/party.webp", b"party-bytes");
    catalog.write("posters/party.png", b"poster-bytes");
    catalog
}

fn read_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        entries.push((file.name().to_string(), data));
    }
    entries
}

#[test]
fn builds_deterministic_archive_with_root_manifest() {
    let catalog = fixture();

    let first = CatalogArchive::load_from_dir(catalog.path()).unwrap();
    let second = CatalogArchive::load_from_dir(catalog.path()).unwrap();

    assert_eq!(first.etag(), second.etag());
    assert_eq!(first.bytes(), second.bytes());
    assert!(first.etag().starts_with('"'));
    assert!(first.etag().ends_with('"'));

    let entries = read_zip(first.bytes());
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            MANIFEST_PATH,
            "emotes/kappa.svg",
            "emotes/party.webp",
            "posters/party.png"
        ]
    );
    let manifest: EmoteCatalogManifest = serde_json::from_slice(&entries[0].1).unwrap();
    assert_eq!(manifest.version, "2026-12-17");
    assert_eq!(manifest.emotes.len(), 2);
    assert_eq!(entries[1].1, b"<svg id=\"kappa\"/>");
}

#[test]
fn rejects_duplicate_codes() {
    let catalog = TempCatalog::new();
    catalog.write(
        "manifest.json",
        &manifest(
            "v1",
            serde_json::json!([
                {"code": "Same", "path": "a.svg", "format": "svg", "animated": false, "source": "test"},
                {"code": "Same", "path": "b.svg", "format": "svg", "animated": false, "source": "test"}
            ]),
        ),
    );
    catalog.write("a.svg", b"a");
    catalog.write("b.svg", b"b");

    let error = CatalogArchive::load_from_dir(catalog.path()).unwrap_err();

    assert!(matches!(error, CatalogError::DuplicateCode(code) if code == "Same"));
}

#[test]
fn rejects_duplicate_paths() {
    let catalog = TempCatalog::new();
    catalog.write(
        "manifest.json",
        &manifest(
            "v1",
            serde_json::json!([
                {"code": "One", "path": "a.svg", "format": "svg", "animated": false, "source": "test"},
                {"code": "Two", "path": "a.svg", "format": "svg", "animated": false, "source": "test"}
            ]),
        ),
    );
    catalog.write("a.svg", b"a");

    let error = CatalogArchive::load_from_dir(catalog.path()).unwrap_err();

    assert!(matches!(error, CatalogError::DuplicatePath(path) if path == "a.svg"));
}

#[test]
fn rejects_missing_referenced_file() {
    let catalog = fixture();
    fs::remove_file(catalog.path().join("emotes/party.webp")).unwrap();

    let error = CatalogArchive::load_from_dir(catalog.path()).unwrap_err();

    assert!(matches!(error, CatalogError::Asset { asset, .. } if asset == "emotes/party.webp"));
}

#[test]
fn rejects_manifest_path_collision() {
    let catalog = TempCatalog::new();
    catalog.write(
        "manifest.json",
        &manifest(
            "v1",
            serde_json::json!([
                {"code": "Manifest", "path": "manifest.json", "format": "svg", "animated": false, "source": "test"}
            ]),
        ),
    );

    let error = CatalogArchive::load_from_dir(catalog.path()).unwrap_err();

    assert!(matches!(error, CatalogError::ReservedPath(path) if path == "manifest.json"));
}

#[test]
fn rejects_empty_code_and_invalid_manifest() {
    let catalog = TempCatalog::new();
    catalog.write(
        "manifest.json",
        &manifest(
            "v1",
            serde_json::json!([
                {"code": "", "path": "a.svg", "format": "svg", "animated": false, "source": "test"}
            ]),
        ),
    );
    catalog.write("a.svg", b"a");

    assert!(matches!(
        CatalogArchive::load_from_dir(catalog.path()).unwrap_err(),
        CatalogError::EmptyCode
    ));

    catalog.write("manifest.json", b"{not json");
    assert!(matches!(
        CatalogArchive::load_from_dir(catalog.path()).unwrap_err(),
        CatalogError::ManifestJson(_)
    ));
}

#[test]
fn conditional_etag_matches_strong_weak_and_list_forms() {
    let archive = CatalogArchive::load_from_dir(fixture().path()).unwrap();
    let etag = archive.etag();

    assert!(archive.is_not_modified(Some(etag)));
    assert!(archive.is_not_modified(Some(&format!("{etag}, \"other\""))));
    assert!(archive.is_not_modified(Some(&format!("W/{etag}"))));
    assert!(archive.is_not_modified(Some("*")));
    assert!(!archive.is_not_modified(Some("\"other\"")));
    assert!(!archive.is_not_modified(None));
}

#[test]
fn state_without_directory_is_unconfigured() {
    assert!(matches!(
        CatalogState::load(None).unwrap(),
        CatalogState::Unconfigured
    ));
    assert!(matches!(
        CatalogState::load(Some(fixture().path())).unwrap(),
        CatalogState::Ready(_)
    ));
}
