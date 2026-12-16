//! Compact projections of contract types for a model's context window: the API
//! shapes carry cover URLs, localized titles, and raw file text that the native
//! clients need and a conversation does not.

use crate::calendar::ActivityItem;
use crate::contract::{
    EntityDetailResponse, EntityEpisodes, EntityListResponse, ExternalMatch, ListDetail,
};
use crate::types::EntitySummary;
use serde_json::{json, Map, Value};

/// Hub entities (a studio, a franchise) can have hundreds of inbound links.
const MAX_RELATIONS: usize = 100;
const MAX_DETAIL_CHARS: usize = 120;
const MAX_DETAIL_ITEMS: usize = 5;
const MAX_BRIEF_CHARS: usize = 300;

pub(super) fn summary(entity: &EntitySummary) -> Value {
    let mut view = Map::new();
    let mut put = |key: &str, value: Value| {
        view.insert(key.to_string(), value);
    };
    put("id", json!(entity.id));
    put("type", json!(entity.entity_type));
    put("title", json!(entity.title));
    if entity.titles.values().any(|title| title != &entity.title) {
        put("titles", json!(entity.titles));
    }
    // The basename is what relation fields and `[[wikilinks]]` refer to.
    if entity.basename != entity.title {
        put("basename", json!(entity.basename));
    }
    if !entity.aliases.is_empty() {
        put("aliases", json!(entity.aliases));
    }
    if let Some(status) = &entity.status {
        put("status", json!(status));
    }
    let ratings: Vec<_> = entity
        .ratings
        .iter()
        .filter(|rating| rating.value.is_some())
        .map(|rating| json!({ "field": rating.field, "value": rating.value, "max": rating.max }))
        .collect();
    if !ratings.is_empty() {
        put("ratings", json!(ratings));
    }
    if !entity.dates.is_empty() {
        let dates: Map<_, _> = entity
            .dates
            .iter()
            .map(|date| (date.field.clone(), json!(date.value)))
            .collect();
        put("dates", Value::Object(dates));
    }
    if !entity.tags.is_empty() {
        put("tags", json!(entity.tags));
    }
    if let Some(progress) = &entity.episode_progress {
        put("episodeProgress", json!(progress));
    }
    Value::Object(view)
}

pub(super) fn page(response: &EntityListResponse) -> Value {
    json!({
        "total": response.total,
        "page": response.page,
        "totalPages": response.total_pages,
        "items": response.items.iter().map(summary).collect::<Vec<_>>(),
    })
}

pub(super) fn detail(detail: &EntityDetailResponse) -> Value {
    let entity = &detail.entity;
    let relations: Vec<_> = detail
        .relations
        .iter()
        .take(MAX_RELATIONS)
        .map(|relation| {
            json!({
                "field": relation.field,
                "direction": relation.direction,
                "id": relation.target_id,
                "title": relation.target_title,
                "type": relation.target_type,
            })
        })
        .collect();
    let mut view = json!({
        "entity": summary(&entity.summary),
        "path": entity.summary.path,
        "revision": entity.revision,
        "frontmatter": entity.frontmatter,
        "body": entity.body,
        "relations": relations,
        "relationTotal": detail.relations.len(),
        "logKinds": detail.log_actions.kinds,
    });
    if let Some(episodes) = &detail.episodes {
        view["episodes"] = episode_overview(episodes);
    }
    view
}

/// Per-group progress only. The individual episodes are already in the body.
pub(super) fn episode_overview(episodes: &EntityEpisodes) -> Value {
    let groups: Vec<_> = episodes
        .groups
        .iter()
        .map(|group| {
            let next = group.items.iter().find(|item| !item.watched);
            json!({
                "group": group.label,
                "total": group.items.len(),
                "watched": group.items.iter().filter(|item| item.watched).count(),
                "nextUnwatched": next.map(|item| json!({ "key": item.key, "title": item.title })),
            })
        })
        .collect();
    json!({
        "tracking": episodes.tracking,
        "total": episodes.total,
        "watched": episodes.watched,
        "groups": groups,
    })
}

pub(super) fn activity(item: &ActivityItem) -> Value {
    let mut view = json!({
        "date": item.date,
        "id": item.entity.id,
        "type": item.entity.entity_type,
        "title": item.entity.title,
        "entries": item.entries,
    });
    if let Some(text) = &item.date_text {
        view["dateText"] = json!(text);
    }
    view
}

pub(super) fn list(list: &ListDetail) -> Value {
    let sections: Vec<_> = list
        .sections
        .iter()
        .map(|section| {
            let items: Vec<_> = section
                .items
                .iter()
                .map(|item| {
                    json!({
                        "text": item.text,
                        "checked": item.checked,
                        "entityId": item.entity.as_ref().map(|entity| &entity.id),
                    })
                })
                .collect();
            json!({ "heading": section.heading, "items": items })
        })
        .collect();
    json!({
        "id": list.id,
        "description": list.description,
        "sections": sections,
        "trailing": list.trailing,
    })
}

pub(super) fn external_match(item: &ExternalMatch) -> Value {
    let candidate = &item.candidate;
    let brief = candidate
        .brief
        .as_ref()
        .map(|brief| brief.chars().take(MAX_BRIEF_CHARS).collect::<String>());
    json!({
        "provider": candidate.provider,
        "sourceId": candidate.source_id,
        "title": candidate.title,
        "originalTitle": candidate.original_title,
        "brief": brief,
        "details": candidate_details(&candidate.metadata, &candidate.title),
        "url": candidate.url,
        "existing": item.existing,
    })
}

/// The short facts that tell same-titled works apart (author, year, platform).
/// Every provider names these differently, so this selects by the shape of the
/// value rather than by key: links, long prose, and nested data are left out.
fn candidate_details(metadata: &Map<String, Value>, title: &str) -> Map<String, Value> {
    let is_short = |value: &Value| match value {
        Value::String(text) => {
            !text.is_empty()
                && text != title
                && !text.contains("://")
                && text.chars().count() <= MAX_DETAIL_CHARS
        }
        Value::Number(_) | Value::Bool(_) => true,
        _ => false,
    };
    metadata
        .iter()
        .filter_map(|(key, value)| {
            let kept = match value {
                Value::Array(items) => {
                    let items: Vec<_> = items
                        .iter()
                        .filter(|item| is_short(item))
                        .take(MAX_DETAIL_ITEMS)
                        .cloned()
                        .collect();
                    (!items.is_empty()).then_some(Value::Array(items))?
                }
                value => is_short(value).then(|| value.clone())?,
            };
            Some((key.clone(), kept))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn candidate_details_keep_short_facts_only() {
        let metadata = json!({
            "title": "Frankenstein",
            "authors": ["Mary Shelley"],
            "first_published": "1818",
            "pages": 280,
            "cover_url": "https://covers.example/1.jpg",
            "synopsis": "x".repeat(500),
            "nested": { "a": 1 },
            "missing": null,
            "subjects": ["a", "b", "c", "d", "e", "f"],
        });
        assert_eq!(
            Value::Object(candidate_details(
                metadata.as_object().unwrap(),
                "Frankenstein"
            )),
            json!({
                "authors": ["Mary Shelley"],
                "first_published": "1818",
                "pages": 280,
                "subjects": ["a", "b", "c", "d", "e"],
            })
        );
    }
}
