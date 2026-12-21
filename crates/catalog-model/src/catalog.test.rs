use serde_json::json;

use super::*;

fn archive_path(value: &str) -> ArchivePath {
    ArchivePath::new(value).unwrap()
}

fn code(value: &str) -> EmoteCode {
    EmoteCode::new(value).unwrap()
}

fn entry(code_value: &str, path: &str) -> EmoteEntry {
    EmoteEntry::new(
        code(code_value),
        archive_path(path),
        EmoteFormat::Webp,
        false,
        "twitch",
    )
    .unwrap()
}

#[test]
fn catalog_serializes_with_lowercase_format_and_omits_empty_optionals() {
    let catalog = EmoteCatalogManifest::new(vec![entry("Kappa", "emotes/kappa.webp")]).unwrap();

    let value = serde_json::to_value(&catalog).unwrap();
    assert_eq!(
        value,
        json!({
            "emotes": [{
                "code": "Kappa",
                "path": "emotes/kappa.webp",
                "format": "webp",
                "animated": false,
                "source": "twitch"
            }]
        })
    );

    let back: EmoteCatalogManifest = serde_json::from_value(value).unwrap();
    assert_eq!(back, catalog);
}

#[test]
fn catalog_roundtrips_present_optional_fields() {
    let emote = entry("wave", "emotes/wave.gif")
        .with_poster(archive_path("emotes/wave.png"))
        .unwrap()
        .with_alt("Wave")
        .with_license("CC0")
        .with_attribution("sapa");
    let catalog = EmoteCatalogManifest::new(vec![emote]).unwrap();

    let value = serde_json::to_value(&catalog).unwrap();
    assert_eq!(value["emotes"][0]["path"], json!("emotes/wave.gif"));
    assert_eq!(value["emotes"][0]["poster"], json!("emotes/wave.png"));
    assert_eq!(value["emotes"][0]["format"], json!("webp"));
    assert_eq!(value["emotes"][0]["alt"], json!("Wave"));
    assert_eq!(value["emotes"][0]["attribution"], json!("sapa"));

    let back: EmoteCatalogManifest = serde_json::from_value(value).unwrap();
    assert_eq!(back, catalog);
}

#[test]
fn catalog_rejects_unknown_fields() {
    let error = serde_json::from_value::<EmoteCatalogManifest>(json!({
        "emotes": [],
        "version": "v3"
    }))
    .unwrap_err();
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn emote_code_rejects_blank_values() {
    for value in ["", " ", "\t\n"] {
        assert!(
            EmoteCode::new(value).is_err(),
            "expected invalid code: {value:?}"
        );
    }
    assert_eq!(code(" Kappa ").as_str(), " Kappa ");
}

#[test]
fn archive_path_accepts_nested_relative_paths() {
    for value in ["kappa.webp", "emotes/kappa.webp", "a/b/c.png"] {
        let path = ArchivePath::new(value).unwrap();
        assert_eq!(path.as_str(), value);
        assert_eq!(serde_json::to_value(&path).unwrap(), json!(value));
        assert_eq!(
            serde_json::from_value::<ArchivePath>(json!(value)).unwrap(),
            path
        );
    }
}

#[test]
fn archive_path_rejects_external_links_and_unsafe_paths() {
    for value in [
        "",
        "https://example.test/kappa.webp",
        "chrome-extension://abc/kappa.webp",
        "data:image/png;base64,AAAA",
        "/emotes/kappa.webp",
        "C:/emotes/kappa.webp",
        "emotes\\kappa.webp",
        "../kappa.webp",
        "emotes/../kappa.webp",
        "./kappa.webp",
        "emotes//kappa.webp",
        "emotes/kappa.webp/",
        "emotes/kappa.webp?x=1",
        "emotes/kappa.webp#poster",
        "emotes/\u{0000}kappa.webp",
        "emotes/kappa\n.webp",
    ] {
        assert!(
            ArchivePath::new(value).is_err(),
            "expected invalid archive path: {value:?}"
        );
    }
}

#[test]
fn manifest_rejects_external_url_paths_on_deserialization() {
    let error = serde_json::from_value::<EmoteCatalogManifest>(json!({
        "emotes": [{
            "code": "Kappa",
            "path": "https://example.test/kappa.webp",
            "format": "webp",
            "animated": false,
            "source": "twitch"
        }]
    }))
    .unwrap_err();

    assert!(error.to_string().contains("archive path"), "{error}");
}

#[test]
fn manifest_rejects_duplicate_codes_and_paths() {
    let duplicate_codes = vec![entry("Same", "a.svg"), entry("Same", "b.svg")];
    assert!(matches!(
        EmoteCatalogManifest::new(duplicate_codes).unwrap_err(),
        ManifestError::DuplicateCode(code) if code == "Same"
    ));

    let duplicate_paths = vec![entry("One", "a.svg"), entry("Two", "a.svg")];
    assert!(matches!(
        EmoteCatalogManifest::new(duplicate_paths).unwrap_err(),
        ManifestError::DuplicatePath(path) if path == "a.svg"
    ));

    let poster_collision = vec![
        entry("One", "a.svg"),
        entry("Two", "b.svg")
            .with_poster(archive_path("a.svg"))
            .unwrap(),
    ];
    assert!(matches!(
        EmoteCatalogManifest::new(poster_collision).unwrap_err(),
        ManifestError::DuplicatePath(path) if path == "a.svg"
    ));
}

#[test]
fn manifest_rejects_reserved_manifest_paths() {
    assert!(
        EmoteEntry::new(
            code("Manifest"),
            archive_path(MANIFEST_PATH),
            EmoteFormat::Svg,
            false,
            "test"
        )
        .is_err()
    );
    assert!(
        entry("Poster", "poster.svg")
            .with_poster(archive_path(MANIFEST_PATH))
            .is_err()
    );
    assert!(
        entry("Same", "same.svg")
            .with_poster(archive_path("same.svg"))
            .is_err()
    );
}

#[test]
fn manifest_rejects_too_many_emotes() {
    let entries = (0..=MAX_EMOTE_COUNT)
        .map(|index| entry(&format!("Code{index}"), &format!("emotes/{index}.webp")))
        .collect();
    assert!(matches!(
        EmoteCatalogManifest::new(entries).unwrap_err(),
        ManifestError::TooManyEmotes { count, max } if count == MAX_EMOTE_COUNT + 1 && max == MAX_EMOTE_COUNT
    ));
}

#[test]
fn manifest_matches_shared_conformance_cases() {
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../packages/catalog-contract/fixtures/manifest-conformance.json"
    ))
    .expect("conformance fixture must be valid JSON");
    for case in cases
        .as_array()
        .expect("conformance fixture must be an array")
    {
        let name = case["name"].as_str().unwrap_or("unnamed");
        let valid = case["valid"]
            .as_bool()
            .expect("case.valid must be a boolean");
        let parsed = serde_json::from_value::<EmoteCatalogManifest>(case["manifest"].clone());
        assert_eq!(parsed.is_ok(), valid, "case {name}: {parsed:?}");
    }
}
