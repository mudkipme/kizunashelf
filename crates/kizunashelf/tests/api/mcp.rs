//! The `/mcp` endpoint, driven as JSON-RPC over HTTP like a real client.

use crate::support::*;
use kizunashelf::api::{protect_web_router, WebAuth};
use kizunashelf::mcp::{mcp_router, serve_stream, McpToken};
use pretty_assertions::assert_eq;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const ANIME: &str = "Taxonomy/Anime/Steins;Gate 0 (Anime).md";

fn endpoint(server: &TestServer, writable: bool) -> Router {
    mcp_router(server.app.clone(), McpToken::new(TOKEN).unwrap(), writable)
}

async fn post(app: &Router, token: Option<&str>, message: &Value) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri("/mcp")
        .header(header::HOST, "library.example.com")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(body::Body::from(message.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn rpc(app: &Router, method: &str, params: Value) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let (status, response) = post(app, Some(TOKEN), &message).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    response
}

async fn tool_names(app: &Router) -> HashSet<String> {
    rpc(app, "tools/list", json!({})).await["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect()
}

/// Calls a tool, returning its parsed JSON or its error text.
async fn call(app: &Router, name: &str, arguments: Value) -> Result<Value, String> {
    let params = json!({ "name": name, "arguments": arguments });
    let response = rpc(app, "tools/call", params).await;
    let result = &response["result"];
    let Some(text) = result["content"][0]["text"].as_str() else {
        return Err(response["error"]["message"].to_string());
    };
    if result["isError"] == true {
        return Err(text.to_string());
    }
    Ok(serde_json::from_str(text).unwrap())
}

async fn find_id(app: &Router, query: &str) -> String {
    let found = call(app, "search_entities", json!({ "query": query }))
        .await
        .unwrap();
    found["items"][0]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn requires_its_own_token_and_not_the_web_login() {
    assert!(McpToken::new("short").is_err());
    let server = TestServer::new();
    let hash = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$dGhpcyBpcyBub3QgYSByZWFsIGhhc2ggdmFsdWUhISE";
    let app = protect_web_router(server.app.clone(), WebAuth::new(hash.to_string()).unwrap())
        .merge(endpoint(&server, false));
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });

    for token in [None, Some("wrong"), Some(&TOKEN[1..])] {
        let (status, _) = post(&app, token, &list).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // A public Host header (as a reverse proxy forwards it) is accepted.
    let (status, _) = post(&app, Some(TOKEN), &list).await;
    assert_eq!(status, StatusCode::OK);

    // The token opens `/mcp` only: the API still wants the web session.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/entities")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .body(body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn read_only_endpoint_has_no_write_tools() {
    let server = TestServer::new();
    let app = endpoint(&server, false);
    let names = tool_names(&app).await;
    assert!(names.contains("search_entities") && names.contains("search_external"));
    for write in [
        "create_entity",
        "update_entity",
        "delete_entity",
        "set_rating",
        "set_episodes_watched",
        "log_activity",
        "add_from_external",
        "create_list",
        "add_to_list",
        "remove_from_list",
    ] {
        assert!(!names.contains(write), "{write} must not be offered");
    }
    let arguments = json!({ "type": "anime", "basename": "Sneaky" });
    call(&app, "create_entity", arguments).await.unwrap_err();
    assert!(!server.vault.join("Taxonomy/Anime/Sneaky.md").exists());

    // The router's own gate holds even if the endpoint is told to allow writes.
    let server = TestServer::read_only();
    let app = endpoint(&server, true);
    let arguments = json!({ "type": "anime", "basename": "Sneaky" });
    let error = call(&app, "create_entity", arguments).await.unwrap_err();
    assert_eq!(error, "Content writes are disabled");
}

#[tokio::test]
async fn reads_the_library() {
    let server = TestServer::new();
    let app = endpoint(&server, false);

    let overview = call(&app, "get_schema", json!({})).await.unwrap();
    assert!(overview["types"]
        .as_array()
        .unwrap()
        .contains(&json!({ "id": "anime", "label": "Anime", "entities": 1 })));
    let anime = call(&app, "get_schema", json!({ "type": "anime" }))
        .await
        .unwrap();
    assert_eq!(anime["fields"][5]["enumRole"], "status");

    let arguments = json!({ "status": "ongoing" });
    let ongoing = call(&app, "search_entities", arguments).await.unwrap();
    assert_eq!(ongoing["total"], 1);
    let id = ongoing["items"][0]["id"].as_str().unwrap();
    let detail = call(
        &app,
        "get_entity",
        json!({ "id": id, "includeHistory": true }),
    )
    .await
    .unwrap();
    assert_eq!(detail["frontmatter"]["status"], "Watching");
    assert!(detail["body"].as_str().unwrap().contains("## Summary"));
    assert_eq!(detail["history"]["dailyNotes"][0]["date"], "2025-04-21");
    assert!(detail["relations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|relation| relation["field"] == "franchise" && relation["title"] == "Steins;Gate"));

    let month = call(&app, "get_calendar", json!({ "year": 2025, "month": 4 }))
        .await
        .unwrap();
    assert!(has_entity_title(&month["items"], "Robotics;Notes"));
    for (tool, arguments) in [
        ("get_activity", json!({ "mode": "recent" })),
        ("get_statistics", json!({ "type": "anime" })),
        ("get_cleanup_queues", json!({})),
        (
            "get_cleanup_queues",
            json!({ "queue": "unresolved-relations" }),
        ),
        ("list_lists", json!({})),
    ] {
        call(&app, tool, arguments).await.unwrap();
    }

    let error = call(&app, "search_entities", json!({ "type": "movie" }))
        .await
        .unwrap_err();
    assert!(error.contains("Types: anime"), "{error}");
}

#[tokio::test]
async fn update_touches_only_the_named_fields() {
    let server = TestServer::new();
    let app = endpoint(&server, true);
    let path = server.vault.join(ANIME);
    // Keys the schema doesn't know, and a float a lossy copy could disturb.
    let original = fs::read_to_string(&path)
        .unwrap()
        .replace("favorite: true", "favorite: true\nmine: 0.1\nempty: null");
    fs::write(&path, &original).unwrap();
    let id = find_id(&app, "Steins;Gate 0").await;
    let detail = call(&app, "get_entity", json!({ "id": id })).await.unwrap();
    let revision = &detail["revision"];

    for fields in [json!({ "staus": "Completed" }), json!({ "status": "Done" })] {
        let arguments = json!({ "id": id, "revision": revision, "fields": fields });
        call(&app, "update_entity", arguments).await.unwrap_err();
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let arguments = json!({
        "id": id,
        "revision": revision,
        "fields": { "status": "Completed", "studio": "Orbit Dev", "complete_date": null },
    });
    let updated = call(&app, "update_entity", arguments.clone())
        .await
        .unwrap();
    assert_eq!(updated["frontmatter"]["studio"], "[[Orbit Dev]]");
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("status: Completed"));
    assert!(!saved.contains("complete_date"));
    assert!(saved.contains("mine: 0.1"));
    assert!(saved.contains("empty: null"));
    assert!(saved.contains("## Summary"));

    let error = call(&app, "update_entity", arguments).await.unwrap_err();
    assert!(error.contains("conflict"), "{error}");
}

#[tokio::test]
async fn creates_logs_lists_and_trashes() {
    let server = TestServer::new();
    let app = endpoint(&server, true);
    let arguments = json!({
        "type": "anime",
        "basename": "New Show",
        "fields": { "title": "New Show", "franchise": "Steins;Gate" },
        "body": "Recommended by a friend.\n",
    });
    let created = call(&app, "create_entity", arguments).await.unwrap();
    let id = created["entity"]["id"].as_str().unwrap();
    assert_eq!(created["frontmatter"]["franchise"], "[[Steins;Gate]]");

    let arguments =
        json!({ "id": id, "date": "2025-05-01", "kind": "completed", "note": "in one day" });
    let logged = call(&app, "log_activity", arguments).await.unwrap();
    assert_eq!(logged["statusChange"]["value"], "Completed");
    let note = fs::read_to_string(server.vault.join("Daily Notes/2025-05-01.md")).unwrap();
    assert!(note.contains("- [[New Show]] in one day #Anime"), "{note}");

    call(&app, "create_list", json!({ "name": "Favorites" }))
        .await
        .unwrap();
    let item = json!({ "listId": "Favorites", "entityId": id });
    let list = call(&app, "add_to_list", item.clone()).await.unwrap();
    assert_eq!(list["sections"][0]["items"][0]["entityId"], id);
    let arguments = json!({ "id": "Favorites", "kind": "static" });
    assert_eq!(call(&app, "get_list", arguments).await.unwrap(), list);
    call(&app, "remove_from_list", item).await.unwrap();

    let arguments = json!({ "id": id, "revision": logged["revision"] });
    let deleted = call(&app, "delete_entity", arguments).await.unwrap();
    assert!(!server.vault.join("Taxonomy/Anime/New Show.md").exists());
    let backup = deleted["backupPath"].as_str().unwrap();
    assert!(server.vault.join(backup).exists());
}

#[tokio::test]
async fn ratings_and_episodes_resolve_their_targets() {
    let server = TestServer::new();
    let config = server.vault.join("KizunaShelf/config.yaml");
    write_file(
        &config,
        r#"taxonomyRoot: Taxonomy
types:
  - id: show
    label: Show
    path: Shows
    fields:
      - { field: title, fieldType: title }
      - { field: score, fieldType: rating, ratingMax: 5 }
    bodySections:
      - { heading: Episodes, kind: episodes }
"#,
    );
    let path = server.vault.join("Taxonomy/Shows/Two Seasons.md");
    write_file(
        &path,
        "---\ntitle: Two Seasons\n---\n## Episodes\n\n### Season 1\n\n- [ ] 1. Start\n- [ ] 2. Middle\n\n### Season 2\n\n- [ ] 1. Return\n",
    );
    let app = endpoint(&server, true);
    let id = find_id(&app, "Two Seasons").await;

    call(&app, "set_rating", json!({ "id": id }))
        .await
        .unwrap_err();
    call(&app, "set_rating", json!({ "id": id, "value": 9 }))
        .await
        .unwrap_err();
    let rated = call(&app, "set_rating", json!({ "id": id, "value": 4.5 }))
        .await
        .unwrap();
    assert_eq!(rated["entity"]["ratings"][0]["value"], 4.5);

    let before = fs::read_to_string(&path).unwrap();
    // "1" exists in both seasons, and "9" nowhere: neither may write anything.
    for episodes in [json!(["2", "1"]), json!(["2", "9"])] {
        let arguments = json!({ "id": id, "episodes": episodes, "date": "2025-05-01" });
        call(&app, "set_episodes_watched", arguments)
            .await
            .unwrap_err();
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), before);

    let arguments = json!({
        "id": id, "episodes": ["1", "2"], "group": "Season 1", "date": "2025-05-01",
    });
    let marked = call(&app, "set_episodes_watched", arguments).await.unwrap();
    assert_eq!(marked["episodes"]["watched"], 2);
    assert_eq!(
        marked["episodes"]["groups"][0]["nextUnwatched"],
        Value::Null
    );
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("- [ ] 1 · Return"), "{saved}");
    assert_eq!(saved.matches("✅ 2025-05-01").count(), 2);
}

#[tokio::test]
async fn external_results_must_come_from_a_search() {
    let server = TestServer::new();
    let app = endpoint(&server, true);
    let arguments = json!({ "type": "anime", "provider": "bangumi", "sourceId": "1" });
    let error = call(&app, "add_from_external", arguments)
        .await
        .unwrap_err();
    assert!(error.contains("search_external"), "{error}");
}

/// Writes the messages as a stdio client would, closes the input, and returns
/// every line the server wrote.
async fn stdio_session(server: &TestServer, writable: bool, messages: &[Value]) -> Vec<Value> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (mut client_out, server_in) = tokio::io::duplex(64 * 1024);
    let (server_out, client_in) = tokio::io::duplex(64 * 1024);
    let serving = tokio::spawn(serve_stream(
        server.app.clone(),
        writable,
        server_in,
        server_out,
    ));
    let mut lines = BufReader::new(client_in).lines();
    let mut replies = Vec::new();
    for message in messages {
        client_out
            .write_all(format!("{message}\n").as_bytes())
            .await
            .unwrap();
        if message.get("id").is_some() {
            let line = lines.next_line().await.unwrap().unwrap();
            replies.push(serde_json::from_str(&line).unwrap());
        }
    }
    drop(client_out);
    serving.await.unwrap().unwrap();
    assert_eq!(lines.next_line().await.unwrap(), None);
    replies
}

#[tokio::test]
async fn stdio_serves_the_same_tools_and_ends_with_its_input() {
    let server = TestServer::new();
    let session = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" },
        } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "search_entities", "arguments": { "query": "Steins" },
        } }),
    ];
    for writable in [false, true] {
        let replies = stdio_session(&server, writable, &session).await;
        assert_eq!(replies[0]["result"]["serverInfo"]["name"], "kizunashelf");
        let names: HashSet<String> = replies[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, tool_names(&endpoint(&server, writable)).await);
        assert_eq!(names.contains("create_entity"), writable);
        let found = replies[2]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(found.contains("Steins;Gate 0"), "{found}");
    }
}
