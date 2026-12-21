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
            "EmoteCode",
            "EmoteEntry",
            "EmoteFormat"
        ]
    );
}

#[test]
fn schema_carries_runtime_constraints() {
    let spec = serde_json::to_value(crate::openapi()).unwrap();
    let schemas = &spec["components"]["schemas"];
    let manifest = &schemas["EmoteCatalogManifest"];
    let entry = &schemas["EmoteEntry"];
    let code = &schemas["EmoteCode"];
    let archive_path = &schemas["ArchivePath"];

    assert!(manifest.get("version").is_none());
    assert_eq!(manifest["additionalProperties"], json!(false));
    assert_eq!(manifest["properties"]["emotes"]["maxItems"], json!(512));
    assert_eq!(entry["additionalProperties"], json!(false));
    assert_eq!(
        entry["properties"]["code"]["$ref"],
        json!("#/components/schemas/EmoteCode")
    );
    assert_eq!(
        entry["properties"]["path"]["$ref"],
        json!("#/components/schemas/ArchivePath")
    );
    assert_eq!(
        entry["properties"]["poster"]["oneOf"][1]["$ref"],
        json!("#/components/schemas/ArchivePath")
    );
    assert_eq!(code["type"], json!("string"));
    assert!(code.get("minLength").is_none());
    assert_eq!(code["pattern"], json!("\\S"));
    assert_eq!(archive_path["type"], json!("string"));
    assert!(archive_path["pattern"].is_string());
}
