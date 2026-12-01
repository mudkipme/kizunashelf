use crate::support::*;
use pretty_assertions::assert_eq;

fn aliases_vault(vault: &std::path::Path, aliases: Option<Value>) {
    let mut config = json!({
        "taxonomyRoot": "Taxonomy",
        "types": [{
            "id": "anime", "label": "Anime", "path": "Anime",
            "filename": { "titleLanguage": "zh" },
            "fields": [
                { "field": "title", "fieldType": "title", "displayName": "Title", "titleLanguage": "zh" },
                { "field": "aka", "fieldType": "relation", "displayName": "Aka", "relationType": "anime" }
            ]
        }]
    });
    if let Some(aliases) = aliases {
        config["aliases"] = aliases;
    }
    write_vault_config(vault, &config);
    // Alpha is known by two aliases (and carries a frontmatter key matching the
    // schema relation field `aka`). Gamma claims "Alpha" as an alias — but a
    // note named Alpha exists, so `[[Alpha]]` must keep resolving to that note.
    write_file(
        &vault.join("Taxonomy/Anime/Alpha.md"),
        "---\ntitle: Alpha\naka: [Delta Prime, AA]\n---\nBody\n",
    );
    write_file(
        &vault.join("Taxonomy/Anime/Beta.md"),
        "---\ntitle: Beta\n---\nSee [[AA]] and [[Alpha]].\n",
    );
    write_file(
        &vault.join("Taxonomy/Anime/Gamma.md"),
        "---\ntitle: Gamma\naka: Alpha\n---\nBody\n",
    );
}

async fn summaries(app: &axum::Router, query: &str) -> Vec<Value> {
    let (status, value) =
        request_json(app, Method::GET, &format!("/api/entities?{query}"), None).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    value["items"].as_array().unwrap().clone()
}

fn by_title<'a>(items: &'a [Value], title: &str) -> &'a Value {
    items.iter().find(|item| item["title"] == title).unwrap()
}

#[tokio::test]
async fn aliases_surface_on_summary_search_and_resolve_links() {
    let temp = TempDir::new().unwrap();
    let vault = temp.path().join("vault");
    // The aliases key is configurable, and it shares its name with a schema
    // relation field — the built-in wins, so `aka` builds no relations.
    aliases_vault(&vault, Some(json!({ "field": "aka" })));
    let app = inline_router(&vault, true, true);

    let config = request_json(&app, Method::GET, "/api/config", None).await;
    assert_eq!(config.1["aliasesField"], "aka");

    let items = summaries(&app, "type=anime").await;
    assert_eq!(
        by_title(&items, "Alpha")["aliases"],
        json!(["Delta Prime", "AA"])
    );
    // A bare scalar is a one-element list; absent → empty.
    assert_eq!(by_title(&items, "Gamma")["aliases"], json!(["Alpha"]));
    assert_eq!(by_title(&items, "Beta")["aliases"], json!([]));

    // Search matches aliases as a primary field.
    let found = summaries(&app, "q=delta").await;
    assert_eq!(
        found.iter().map(|e| e["title"].clone()).collect::<Vec<_>>(),
        [json!("Alpha")]
    );

    // Beta's `[[AA]]` resolves to Alpha through the alias, and `[[Alpha]]` to
    // the note named Alpha — not to Gamma, which only has it as an alias. Gamma
    // has no relations at all (its `aka` is not a relation source).
    assert_eq!(by_title(&items, "Alpha")["relationCount"], 1);
    assert_eq!(by_title(&items, "Beta")["relationCount"], 1);
    assert_eq!(by_title(&items, "Gamma")["relationCount"], 0);
    let linked = summaries(&app, "relation=AA").await;
    assert_eq!(by_title(&linked, "Beta")["title"], "Beta");

    // Renaming Alpha repoints the basename link but leaves the alias link as
    // written — it still resolves through the alias.
    let detail = request_json(
        &app,
        Method::GET,
        &format!("/api/entities/{}", urlencoding::encode("anime:Alpha")),
        None,
    )
    .await;
    let revision = detail.1["entity"]["revision"].as_str().unwrap().to_string();
    let renamed = request_json(
        &app,
        Method::POST,
        &format!("/api/entities/{}", urlencoding::encode("anime:Alpha")),
        Some(json!({ "revision": revision, "renameTo": "Alpha Renamed" })),
    )
    .await;
    assert_eq!(renamed.0, StatusCode::OK, "{}", renamed.1);
    assert_eq!(renamed.1["updatedLinks"]["links"], 1);
    let beta = fs::read_to_string(vault.join("Taxonomy/Anime/Beta.md")).unwrap();
    assert!(beta.contains("See [[AA]] and [[Alpha Renamed]]."), "{beta}");
}

#[tokio::test]
async fn aliases_are_disabled_without_a_configured_field() {
    let temp = TempDir::new().unwrap();
    let vault = temp.path().join("vault");
    aliases_vault(&vault, None);
    let app = inline_router(&vault, true, true);

    let config = request_json(&app, Method::GET, "/api/config", None).await;
    assert_eq!(config.1["aliasesField"], Value::Null);

    let items = summaries(&app, "type=anime").await;
    assert_eq!(by_title(&items, "Alpha")["aliases"], json!([]));
    // `aka` is an ordinary relation field again: Gamma → Alpha resolves.
    assert_eq!(by_title(&items, "Gamma")["relationCount"], 1);
    // No alias index: `[[AA]]` stays unresolved, and search ignores aliases.
    assert!(summaries(&app, "q=delta").await.is_empty());
}
