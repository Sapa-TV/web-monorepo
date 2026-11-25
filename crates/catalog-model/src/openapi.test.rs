use serde_json::json;

#[test]
fn contract_has_only_catalog_schemas() {
    let spec = serde_json::to_value(crate::openapi()).unwrap();

    assert_eq!(spec["openapi"], json!("3.1.0"));
    assert_eq!(spec["info"]["title"], json!("catalog-contract"));
    assert_eq!(spec["info"]["version"], json!("0.1.0"));
    assert_eq!(spec["paths"], json!({}));

    let schemas = spec["components"]["schemas"].as_object().unwrap();
    let mut names: Vec<_> = schemas.keys().cloned().collect();
    names.sort();
    assert_eq!(names, ["EmoteCatalogResponse", "EmoteEntry", "EmoteFormat"]);
}
