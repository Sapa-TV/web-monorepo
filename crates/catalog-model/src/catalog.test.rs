use serde_json::json;

use super::*;

#[test]
fn catalog_serializes_with_lowercase_format_and_omits_empty_optionals() {
    let catalog = EmoteCatalogResponse {
        version: "v1".to_string(),
        emotes: vec![EmoteEntry {
            code: "Kappa".to_string(),
            src: "https://example.test/kappa.webp".to_string(),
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
                "src": "https://example.test/kappa.webp",
                "format": "webp",
                "animated": false,
                "source": "twitch"
            }]
        })
    );

    let back: EmoteCatalogResponse = serde_json::from_value(value).unwrap();
    assert_eq!(back, catalog);
}

#[test]
fn catalog_roundtrips_present_optional_fields() {
    let catalog = EmoteCatalogResponse {
        version: "v2".to_string(),
        emotes: vec![EmoteEntry {
            code: "wave".to_string(),
            src: "assets/wave.gif".to_string(),
            alt: Some("Wave".to_string()),
            poster: Some("assets/wave.png".to_string()),
            format: EmoteFormat::Gif,
            animated: true,
            source: "local".to_string(),
            license: Some("CC0".to_string()),
            attribution: Some("sapa".to_string()),
        }],
    };

    let value = serde_json::to_value(&catalog).unwrap();
    assert_eq!(value["emotes"][0]["format"], json!("gif"));
    assert_eq!(value["emotes"][0]["alt"], json!("Wave"));
    assert_eq!(value["emotes"][0]["attribution"], json!("sapa"));

    let back: EmoteCatalogResponse = serde_json::from_value(value).unwrap();
    assert_eq!(back, catalog);
}

#[test]
fn catalog_ignores_unknown_fields() {
    let catalog: EmoteCatalogResponse = serde_json::from_value(json!({
        "version": "v3",
        "emotes": [],
        "nextCursor": null
    }))
    .unwrap();

    assert_eq!(catalog.version, "v3");
    assert!(catalog.emotes.is_empty());
}
