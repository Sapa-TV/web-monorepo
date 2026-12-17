use serde_json::json;

#[test]
fn contract_has_only_catalog_schemas() {
    let spec = serde_json::to_value(crate::openapi()).unwrap();

    assert_eq!(spec["openapi"], json!("3.1.0"));
    assert_eq!(spec["info"]["title"], json!("catalog-contract"));
    assert_eq!(spec["info"]["version"], json!("0.1.0"));
    assert_eq!(
        spec["info"]["description"],
        json!(
            "Manifest of the emote catalog archive. The manifest is stored at the archive root and all paths resolve from the archive root. The archive container format and HTTP transport are endpoint details."
        )
    );
    assert_eq!(spec["paths"], json!({}));

    let schemas = spec["components"]["schemas"].as_object().unwrap();
    let mut names: Vec<_> = schemas.keys().cloned().collect();
    names.sort();
    assert_eq!(
        names,
        [
            "ArchivePath",
            "EmoteCatalogManifest",
            "EmoteEntry",
            "EmoteFormat"
        ]
    );
}

#[test]
fn entry_paths_reference_archive_path_schema() {
    let spec = serde_json::to_value(crate::openapi()).unwrap();
    let entry = &spec["components"]["schemas"]["EmoteEntry"];
    let path = &entry["properties"]["path"];
    let poster = &entry["properties"]["poster"];

    assert!(entry["properties"].get("src").is_none());
    assert_eq!(path["$ref"], json!("#/components/schemas/ArchivePath"));
    assert_eq!(
        poster["oneOf"][1]["$ref"],
        json!("#/components/schemas/ArchivePath")
    );

    let archive_path = &spec["components"]["schemas"]["ArchivePath"];
    assert_eq!(archive_path["type"], json!("string"));
    assert!(archive_path["pattern"].is_string());
}
