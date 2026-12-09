use super::{
    external_client, field_option, provider_error, send_limited, type_option, CredentialSpec,
    ExternalProvider, ProviderResponseExt, ProviderSearchConfig, USER_AGENT,
};
use crate::api::state::AppState;
use crate::api::ApiError;
use crate::contract::{ExternalCandidate, ExternalProviderFieldOption, ExternalProviderTypeOption};
use crate::secrets::SECRET_BGG_API_TOKEN;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub(super) struct BoardGameGeekProvider;

impl ExternalProvider for BoardGameGeekProvider {
    const ID: &'static str = "bgg";
    const LABEL: &'static str = "BoardGameGeek";

    fn recognizes_url(q: &str) -> bool {
        q.contains("boardgamegeek.com/")
    }

    fn configured_and_supported(provider_config: &ProviderSearchConfig) -> bool {
        bgg_supported(provider_config)
    }

    /// BGG restricted the XML API to registered applications (401 otherwise —
    /// <https://boardgamegeek.com/using_the_xml_api>): register the app once,
    /// get an application token, send it as a Bearer header. An app identity,
    /// not a user account — clients may bundle it.
    fn credentials() -> &'static [CredentialSpec] {
        &[CredentialSpec {
            key: SECRET_BGG_API_TOKEN,
            label: "BGG XML API Token",
            secret: true,
            required: true,
        }]
    }

    fn unavailable_reason(state: &AppState) -> Option<String> {
        bgg_token(state).is_none().then(|| {
            "Set a BGG XML API token (register at boardgamegeek.com/using_the_xml_api)".to_string()
        })
    }

    fn available(state: &AppState) -> bool {
        bgg_token(state).is_some()
    }

    fn field_options() -> Vec<ExternalProviderFieldOption> {
        field_options()
    }

    fn type_options() -> Vec<ExternalProviderTypeOption> {
        type_options()
    }

    async fn search(
        state: &super::AppState,
        q: &str,
        page: usize,
        page_size: usize,
        provider_config: &ProviderSearchConfig,
    ) -> Result<Vec<ExternalCandidate>, ApiError> {
        search_bgg(state, q, page, page_size, provider_config).await
    }
}

fn bgg_token(state: &AppState) -> Option<String> {
    state
        .secret_store()
        .get(SECRET_BGG_API_TOKEN)
        .filter(|value| !value.is_empty())
}

const BGG_TYPES: &str = "boardgame,boardgameexpansion";

pub(super) fn bgg_supported(provider_config: &ProviderSearchConfig) -> bool {
    match provider_config.external_types() {
        None => true,
        Some(types) => types.iter().any(|external_type| {
            matches!(
                external_type.trim().to_ascii_lowercase().as_str(),
                "boardgame" | "boardgameexpansion"
            )
        }),
    }
}

pub(super) fn field_options() -> Vec<ExternalProviderFieldOption> {
    vec![
        field_option("name", "Name"),
        field_option("cover_url", "Cover URL"),
        field_option("year", "Year published"),
        field_option("platform", "Platform"),
        field_option("players", "Players"),
        field_option("playtime", "Playing time"),
        field_option("min_age", "Minimum age"),
        field_option("score", "Score"),
        field_option("score_count", "Score count"),
        field_option("rank", "Rank"),
        field_option("description", "Description"),
        // Lists — map these to list-type fields (enum list / text list / relation).
        field_option("designers", "Designers"),
        field_option("artists", "Artists"),
        field_option("publishers", "Publishers"),
        field_option("developers", "Developers"),
        field_option("categories", "Categories"),
    ]
}

pub(super) fn type_options() -> Vec<ExternalProviderTypeOption> {
    vec![
        type_option("boardgame", "Board game"),
        type_option("boardgameexpansion", "Expansion"),
    ]
}

async fn search_bgg(
    state: &AppState,
    q: &str,
    page: usize,
    page_size: usize,
    provider_config: &ProviderSearchConfig,
) -> Result<Vec<ExternalCandidate>, ApiError> {
    if !bgg_supported(provider_config) {
        return Ok(Vec::new());
    }
    let Some(token) = bgg_token(state) else {
        return Ok(Vec::new());
    };
    let client = external_client();
    // A pasted BGG URL or bare numeric id resolves to a single game.
    if let Some(id) = bgg_id(q) {
        let items = bgg_thing(client, &token, &id).await?;
        return Ok(items.iter().filter_map(bgg_candidate).collect());
    }
    // Search returns ids + names with no pagination; resolve the requested page's
    // ids via one `thing` call so each candidate carries full metadata.
    let xml = send_limited(
        client
            .get("https://boardgamegeek.com/xmlapi2/search")
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .bearer_auth(&token)
            .query(&[("query", q), ("type", BGG_TYPES)]),
    )
    .await
    .map_err(provider_error)?
    .error_for_status_body()
    .await?
    .text()
    .await
    .map_err(provider_error)?;
    let mut ids: Vec<String> = parse_bgg_items(&xml)
        .into_iter()
        .filter_map(|item| item.id)
        .collect();
    ids.dedup();
    let page_ids: Vec<String> = ids
        .into_iter()
        .skip(page.saturating_sub(1).saturating_mul(page_size))
        .take(page_size)
        .collect();
    if page_ids.is_empty() {
        return Ok(Vec::new());
    }
    let items = bgg_thing(client, &token, &page_ids.join(",")).await?;
    Ok(items.iter().filter_map(bgg_candidate).collect())
}

async fn bgg_thing(
    client: &reqwest::Client,
    token: &str,
    ids: &str,
) -> Result<Vec<BggItem>, ApiError> {
    let xml = send_limited(
        client
            .get("https://boardgamegeek.com/xmlapi2/thing")
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .bearer_auth(token)
            // `stats=1` includes the ratings/rank block (average, usersrated, rank).
            .query(&[("type", BGG_TYPES), ("stats", "1"), ("id", ids)]),
    )
    .await
    .map_err(provider_error)?
    .error_for_status_body()
    .await?
    .text()
    .await
    .map_err(provider_error)?;
    Ok(parse_bgg_items(&xml))
}

/// Extracts a BGG game id from a `boardgamegeek.com/boardgame[expansion]/<id>`
/// URL or a bare numeric id.
fn bgg_id(q: &str) -> Option<String> {
    let trimmed = q.trim().trim_end_matches('/');
    if !trimmed.is_empty() && trimmed.chars().all(|character| character.is_ascii_digit()) {
        return Some(trimmed.to_string());
    }
    let (_, rest) = trimmed
        .split_once("/boardgameexpansion/")
        .or_else(|| trimmed.split_once("/boardgame/"))?;
    let id = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    (!id.is_empty() && id.chars().all(|character| character.is_ascii_digit()))
        .then(|| id.to_string())
}

#[derive(Default, Deserialize)]
struct BggItems {
    #[serde(default, rename = "item")]
    items: Vec<BggItem>,
}

#[derive(Default, Deserialize)]
struct BggAttrValue {
    #[serde(rename = "@value")]
    value: Option<String>,
}

#[derive(Default, Deserialize)]
struct BggTypedValue {
    #[serde(default, rename = "@type")]
    kind: String,
    #[serde(default, rename = "@value")]
    value: String,
}

#[derive(Default, Deserialize)]
struct BggRank {
    #[serde(default, rename = "@name")]
    name: String,
    #[serde(default, rename = "@value")]
    value: String,
}

#[derive(Default, Deserialize)]
struct BggRanks {
    #[serde(default, rename = "rank")]
    ranks: Vec<BggRank>,
}

#[derive(Default, Deserialize)]
struct BggRatings {
    average: Option<BggAttrValue>,
    usersrated: Option<BggAttrValue>,
    ranks: Option<BggRanks>,
}

#[derive(Default, Deserialize)]
struct BggStatistics {
    ratings: Option<BggRatings>,
}

#[derive(Default, Deserialize)]
struct BggItem {
    #[serde(rename = "@id")]
    id: Option<String>,
    #[serde(rename = "@type")]
    item_type: Option<String>,
    #[serde(default, rename = "name")]
    names: Vec<BggTypedValue>,
    yearpublished: Option<BggAttrValue>,
    image: Option<String>,
    thumbnail: Option<String>,
    description: Option<String>,
    #[serde(default, rename = "link")]
    links: Vec<BggTypedValue>,
    minplayers: Option<BggAttrValue>,
    maxplayers: Option<BggAttrValue>,
    playingtime: Option<BggAttrValue>,
    minage: Option<BggAttrValue>,
    statistics: Option<BggStatistics>,
}

fn parse_bgg_items(xml: &str) -> Vec<BggItem> {
    quick_xml::de::from_str::<BggItems>(xml)
        .map(|doc| doc.items)
        .unwrap_or_default()
}

fn attr_val(field: &Option<BggAttrValue>) -> Option<&str> {
    field.as_ref().and_then(|v| v.value.as_deref())
}

fn bgg_candidate(item: &BggItem) -> Option<ExternalCandidate> {
    let id = item.id.clone()?;
    // Prefer the `primary` name; fall back to the first available.
    let title = item
        .names
        .iter()
        .find(|n| n.kind == "primary")
        .or_else(|| item.names.first())
        .map(|n| n.value.clone())
        .filter(|value| !value.is_empty())?;
    let path = if item.item_type.as_deref() == Some("boardgameexpansion") {
        "boardgameexpansion"
    } else {
        "boardgame"
    };
    let url = format!("https://boardgamegeek.com/{path}/{id}");

    let mut metadata = Map::new();
    metadata.insert("name".to_string(), Value::String(title.clone()));
    metadata.insert(
        "platform".to_string(),
        Value::Array(vec![Value::String("Boardgame".to_string())]),
    );
    if let Some(year) = attr_val(&item.yearpublished).filter(|y| !y.is_empty() && *y != "0") {
        metadata.insert("year".to_string(), Value::String(year.to_string()));
    }
    if let Some(players) = bgg_players(item) {
        metadata.insert("players".to_string(), Value::String(players));
    }
    if let Some(playtime) = attr_val(&item.playingtime).filter(|v| !v.is_empty() && *v != "0") {
        metadata.insert(
            "playtime".to_string(),
            Value::String(format!("{playtime} min")),
        );
    }
    if let Some(min_age) = attr_val(&item.minage).filter(|v| !v.is_empty() && *v != "0") {
        metadata.insert("min_age".to_string(), Value::String(format!("{min_age}+")));
    }
    let ratings = item.statistics.as_ref().and_then(|s| s.ratings.as_ref());
    if let Some(score) = ratings
        .and_then(|r| attr_val(&r.average))
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|score| *score > 0.0)
    {
        metadata.insert(
            "score".to_string(),
            serde_json::json!((score * 10.0).round() / 10.0),
        );
    }
    if let Some(count) = ratings
        .and_then(|r| attr_val(&r.usersrated))
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|count| *count > 0)
    {
        metadata.insert("score_count".to_string(), Value::Number(count.into()));
    }
    if let Some(rank) = ratings
        .and_then(|r| r.ranks.as_ref())
        .and_then(|r| r.ranks.iter().find(|rank| rank.name == "boardgame"))
        .map(|rank| rank.value.as_str())
        .filter(|value| !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()))
    {
        metadata.insert("rank".to_string(), Value::String(rank.to_string()));
    }
    let description = item
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(description) = description {
        metadata.insert(
            "description".to_string(),
            Value::String(description.to_string()),
        );
    }
    // Prefer the full image; fall back to the thumbnail when absent.
    let cover_url = item
        .image
        .as_deref()
        .or(item.thumbnail.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    for (field, link_type) in [
        ("designers", "boardgamedesigner"),
        ("artists", "boardgameartist"),
        ("publishers", "boardgamepublisher"),
        ("developers", "boardgamedeveloper"),
        ("categories", "boardgamecategory"),
    ] {
        let values: Vec<Value> = item
            .links
            .iter()
            .filter(|l| l.kind == link_type && !l.value.is_empty())
            .map(|l| Value::String(l.value.clone()))
            .collect();
        if !values.is_empty() {
            metadata.insert(field.to_string(), Value::Array(values));
        }
    }
    if let Some(cover_url) = cover_url {
        metadata.insert(
            "cover_url".to_string(),
            Value::String(cover_url.to_string()),
        );
    }
    Some(ExternalCandidate {
        needs_detail: false,
        provider: BoardGameGeekProvider::ID.to_string(),
        source_id: id,
        url,
        original_title: Some(title.clone()),
        title,
        brief: description.map(str::to_string),
        cover_url: cover_url.map(str::to_string),
        titles: BTreeMap::new(),
        metadata,
    })
}

/// Formats the player count: "N players" or "N-M players" (omitting zeros).
fn bgg_players(item: &BggItem) -> Option<String> {
    let parse = |value: &Option<BggAttrValue>| {
        attr_val(value)
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|count| *count > 0)
    };
    let min = parse(&item.minplayers);
    let max = parse(&item.maxplayers);
    match (min, max) {
        (Some(min), Some(max)) if min != max => Some(format!("{min}-{max} players")),
        (Some(count), _) | (_, Some(count)) => Some(format!("{count} players")),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{bgg_candidate, bgg_id, parse_bgg_items};

    const THING_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<items>
  <item type="boardgame" id="13">
    <thumbnail>https://example.com/thumb.jpg</thumbnail>
    <image>https://example.com/catan.jpg</image>
    <name type="primary" sortindex="1" value="CATAN" />
    <name type="alternate" sortindex="1" value="Die Siedler von Catan" />
    <description>Trade, build &amp; settle.</description>
    <yearpublished value="1995" />
    <minplayers value="3" />
    <maxplayers value="4" />
    <playingtime value="120" />
    <minage value="10" />
    <link type="boardgamecategory" id="1015" value="Civilization" />
    <link type="boardgamedesigner" id="11" value="Klaus Teuber" />
    <link type="boardgamepublisher" id="93" value="Kosmos" />
    <statistics>
      <ratings>
        <average value="7.1" />
        <usersrated value="100000" />
        <ranks>
          <rank type="subtype" id="1" name="boardgame" value="450" />
          <rank type="family" id="5497" name="strategygames" value="200" />
        </ranks>
      </ratings>
    </statistics>
  </item>
</items>"#;

    #[test]
    fn parses_thing_into_candidate() {
        let items = parse_bgg_items(THING_XML);
        assert_eq!(items.len(), 1);
        let candidate = bgg_candidate(&items[0]).unwrap();

        assert_eq!(candidate.source_id, "13");
        assert_eq!(candidate.title, "CATAN");
        assert_eq!(
            candidate.cover_url.as_deref(),
            Some("https://example.com/catan.jpg")
        );
        let metadata = &candidate.metadata;
        assert_eq!(metadata.get("year"), Some(&serde_json::json!("1995")));
        assert_eq!(
            metadata.get("designers"),
            Some(&serde_json::json!(["Klaus Teuber"]))
        );
        assert_eq!(
            metadata.get("categories"),
            Some(&serde_json::json!(["Civilization"]))
        );
        assert_eq!(
            metadata.get("platform"),
            Some(&serde_json::json!(["Boardgame"]))
        );
        assert_eq!(
            metadata.get("description"),
            Some(&serde_json::json!("Trade, build & settle."))
        );
        assert_eq!(
            metadata.get("players"),
            Some(&serde_json::json!("3-4 players"))
        );
        assert_eq!(
            metadata.get("playtime"),
            Some(&serde_json::json!("120 min"))
        );
        assert_eq!(metadata.get("min_age"), Some(&serde_json::json!("10+")));
        assert_eq!(metadata.get("score"), Some(&serde_json::json!(7.1)));
        assert_eq!(
            metadata.get("score_count"),
            Some(&serde_json::json!(100000))
        );
        // Only the overall "boardgame" rank is captured, not the family rank.
        assert_eq!(metadata.get("rank"), Some(&serde_json::json!("450")));
    }

    #[test]
    fn id_parses_url_and_bare_id() {
        assert_eq!(
            bgg_id("https://boardgamegeek.com/boardgame/13/catan"),
            Some("13".to_string())
        );
        assert_eq!(
            bgg_id("https://boardgamegeek.com/boardgameexpansion/926/catan-seafarers"),
            Some("926".to_string())
        );
        assert_eq!(bgg_id("13"), Some("13".to_string()));
        assert_eq!(bgg_id("catan"), None);
    }
}
