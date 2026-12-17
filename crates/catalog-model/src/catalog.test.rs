use serde_json::json;

use super::*;

fn archive_path(value: &str) -> ArchivePath {
    ArchivePath::new(value).unwrap()
}

#[test]
fn catalog_serializes_with_lowercase_format_and_omits_empty_optionals() {
    let catalog = EmoteCatalogManifest {
        version: "v1".to_string(),
        emotes: vec![EmoteEntry {
            code: "Kappa".to_string(),
            path: archive_path("emotes/kappa.webp"),
            alt: None,
            poster: None,
            format: EmoteFormat::Webp,
            animated: false,
            source: "twitch".to_string(),
            license: None,
            attribution: None,
        }],
    };

    let value = serde_json::to_value(&catalog).unwrap();
    assert_eq!(
        value,
        json!({
            "version": "v1",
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
    let catalog = EmoteCatalogManifest {
        version: "v2".to_string(),
        emotes: vec![EmoteEntry {
            code: "wave".to_string(),
            path: archive_path("emotes/wave.gif"),
            alt: Some("Wave".to_string()),
            poster: Some(archive_path("emotes/wave.png")),
            format: EmoteFormat::Gif,
            animated: true,
            source: "local".to_string(),
            license: Some("CC0".to_string()),
            attribution: Some("sapa".to_string()),
        }],
    };

    let value = serde_json::to_value(&catalog).unwrap();
    assert_eq!(value["emotes"][0]["path"], json!("emotes/wave.gif"));
    assert_eq!(value["emotes"][0]["poster"], json!("emotes/wave.png"));
    assert_eq!(value["emotes"][0]["format"], json!("gif"));
    assert_eq!(value["emotes"][0]["alt"], json!("Wave"));
    assert_eq!(value["emotes"][0]["attribution"], json!("sapa"));

    let back: EmoteCatalogManifest = serde_json::from_value(value).unwrap();
    assert_eq!(back, catalog);
}

#[test]
fn catalog_ignores_unknown_fields() {
    let catalog: EmoteCatalogManifest = serde_json::from_value(json!({
        "version": "v3",
        "emotes": [],
        "nextCursor": null
    }))
    .unwrap();

    assert_eq!(catalog.version, "v3");
    assert!(catalog.emotes.is_empty());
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
        "version": "v1",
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
