use super::*;
use crate::types::{
    CanonicalStatus, DateRole, EntityDateValue, EntityRecord, EntitySummary, EntityTypeConfig,
    EpisodeDate, EpisodeDateRole, FieldConfig, FieldType, KizunaConfig, Library, Relation,
    RelationDirection, ResolvedStatus,
};
use crate::vfs::InMemoryVfs;
use std::collections::BTreeMap;

#[test]
fn ambiguous_daily_note_wikilinks_do_not_prefer_franchise_type() {
    let anime = summary("anime", "Anime", "Shared");
    let franchise = summary("franchise", "Franchise", "Shared");
    let library = Library::new(
        KizunaConfig {
            vault_root: String::new(),
            taxonomy_root: "Taxonomy".to_string(),
            asset_root: None,
            content_writable: None,
            daily_notes: None,
            tags: None,
            aliases: None,
            types: vec![
                entity_type("anime", "Anime"),
                entity_type("franchise", "Franchise"),
            ],
        },
        vec![record(anime.clone()), record(franchise)],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let by_basename = entity_basename_index(&library);

    let resolved = find_entity_for_wikilink("Shared", &library, &by_basename).unwrap();

    assert_eq!(resolved.id, anime.id);
}

fn entity_type(id: &str, label: &str) -> EntityTypeConfig {
    EntityTypeConfig {
        id: id.to_string(),
        label: label.to_string(),
        icon: None,
        path: label.to_string(),
        external_priority: Vec::new(),
        filename: None,
        body_sections: Vec::new(),
        log: None,
        fields: Vec::new(),
    }
}

fn record(summary: EntitySummary) -> EntityRecord {
    EntityRecord {
        summary,
        revision: String::new(),
        frontmatter: serde_json::Map::new(),
        body_links: Vec::new(),
        file_modified_unix_nanos: 0,
        episode_dates: Vec::new(),
    }
}

fn summary(entity_type: &str, type_label: &str, basename: &str) -> EntitySummary {
    EntitySummary {
        id: format!("{entity_type}:{basename}"),
        entity_type: entity_type.to_string(),
        type_label: type_label.to_string(),
        title: basename.to_string(),
        titles: BTreeMap::new(),
        dates: Vec::new(),
        image: None,
        summary: None,
        path: format!("Taxonomy/{type_label}/{basename}.md"),
        basename: basename.to_string(),
        external_refs: BTreeMap::new(),
        tags: Vec::new(),
        aliases: Vec::new(),
        episode_progress: None,
        status: None,
        ratings: Vec::new(),
        relation_count: 0,
    }
}

// --- date bucketing -------------------------------------------------------

#[test]
fn calendar_days_length_matches_the_month() {
    assert_eq!(calendar_days(2023, 2, &[]).len(), 28); // non-leap February
    assert_eq!(calendar_days(2024, 2, &[]).len(), 29); // leap February
    assert_eq!(calendar_days(2024, 4, &[]).len(), 30); // April
    assert_eq!(calendar_days(2024, 12, &[]).len(), 31); // December
    assert!(calendar_days(2024, 13, &[]).is_empty()); // out-of-range month
}

/// One merged item per (date, entity), for exercising `calendar_days` directly.
fn item(date: &str, title: &str, sources: &[CalendarEntrySource]) -> ActivityItem {
    ActivityItem {
        date: date.to_string(),
        date_text: None,
        entity: summary("anime", "Anime", title),
        entries: sources
            .iter()
            .map(|&source| ActivityEntry {
                source,
                date_field: None,
                raw_date: None,
                role: None,
                note_path: None,
                snippets: None,
                episode_role: None,
                heading: None,
                episodes: None,
            })
            .collect(),
    }
}

#[test]
fn calendar_days_buckets_items_and_counts_by_source() {
    let items = vec![
        item("2024-02-10", "A", &[CalendarEntrySource::Taxonomy]),
        item("2024-02-10", "B", &[CalendarEntrySource::DailyNote]),
        item("2024-02-11", "C", &[CalendarEntrySource::Taxonomy]),
        item("2024-03-01", "D", &[CalendarEntrySource::Taxonomy]), // other month
    ];
    let days = calendar_days(2024, 2, &items);

    let tenth = days.iter().find(|day| day.date == "2024-02-10").unwrap();
    assert_eq!(tenth.counts.total, 2);
    assert_eq!(tenth.counts.taxonomy, 1);
    assert_eq!(tenth.counts.daily_notes, 1);

    let eleventh = days.iter().find(|day| day.date == "2024-02-11").unwrap();
    assert_eq!(eleventh.counts.total, 1);

    // The March item never lands in a February day.
    assert!(days
        .iter()
        .flat_map(|day| &day.items)
        .all(|item| item.date.starts_with("2024-02")));
}

#[test]
fn calendar_days_order_items_within_a_day_by_type_then_title() {
    let items = vec![
        item("2024-02-10", "Zebra", &[CalendarEntrySource::Taxonomy]),
        item("2024-02-10", "Apple", &[CalendarEntrySource::Taxonomy]),
    ];
    let days = calendar_days(2024, 2, &items);
    let tenth = days.iter().find(|day| day.date == "2024-02-10").unwrap();
    let titles: Vec<_> = tenth
        .items
        .iter()
        .map(|item| item.entity.title.as_str())
        .collect();
    assert_eq!(titles, vec!["Apple", "Zebra"]);
}

// --- metadata date entries (schema-driven) -------------------------------

fn date_field(name: &str, role: Option<DateRole>) -> FieldConfig {
    FieldConfig {
        field: name.to_string(),
        field_type: FieldType::Date,
        display_name: None,
        title_language: None,
        title_role: None,
        external_fields: Vec::new(),
        enum_options: Vec::new(),
        enum_role: None,
        status_values: None,
        date_role: role,
        season_language: None,
        external_ref: None,
        external_types: Vec::new(),
        relation_type: None,
        rating_max: None,
    }
}

fn date_value(field: &str, value: &str) -> EntityDateValue {
    EntityDateValue {
        field: field.to_string(),
        value: value.to_string(),
        parsed: None,
        sort_key: None,
    }
}

#[test]
fn metadata_date_entries_only_includes_schema_date_fields_with_a_role() {
    let mut entity = summary("anime", "Anime", "Alpha");
    entity.dates = vec![
        date_value("aired", "2023-05-01"),
        date_value("planned", "2024-01-01"),
        date_value("random", "2022-01-01"), // Date field but no date_role → excluded
        date_value("unknown", "2021-01-01"), // not a schema field → excluded
    ];
    let config = KizunaConfig {
        vault_root: String::new(),
        taxonomy_root: "Taxonomy".to_string(),
        asset_root: None,
        content_writable: None,
        daily_notes: None,
        tags: None,
        aliases: None,
        types: vec![EntityTypeConfig {
            id: "anime".to_string(),
            label: "Anime".to_string(),
            icon: None,
            path: "Anime".to_string(),
            external_priority: Vec::new(),
            filename: None,
            body_sections: Vec::new(),
            log: None,
            fields: vec![
                date_field("aired", Some(DateRole::Completed)),
                date_field("planned", Some(DateRole::Planning)),
                date_field("random", None),
            ],
        }],
    };
    let library = Library::new(
        config,
        vec![record(entity.clone())],
        Vec::new(),
        Vec::new(),
        String::new(),
    );

    let entries = metadata_date_entries(&library, &entity);
    // Only the two role-bearing date fields, sorted by date descending.
    let fields: Vec<_> = entries.iter().map(|entry| entry.field.as_str()).collect();
    assert_eq!(fields, ["planned", "aired"]);
}

#[test]
fn episode_calendar_entries_place_cached_dates_in_the_month() {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    let mut record = record(entity);
    record.episode_dates = vec![
        EpisodeDate {
            key: "1".to_string(),
            title: "Pilot".to_string(),
            date: "2024-02-10".to_string(),
            role: EpisodeDateRole::Scheduled,
            watched: false,
        },
        EpisodeDate {
            key: "1".to_string(),
            title: "Pilot".to_string(),
            date: "2024-02-12".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        },
        EpisodeDate {
            key: "2".to_string(),
            title: "Dawn".to_string(),
            date: "2024-03-01".to_string(), // other month — excluded
            role: EpisodeDateRole::Scheduled,
            watched: false,
        },
    ];
    let mut anime_type = entity_type("anime", "Anime");
    anime_type.body_sections = vec![crate::types::BodySection {
        heading: "Tracks".to_string(),
        kind: crate::types::BodySectionKind::Episodes,
        external_fields: Vec::new(),
        tracking: None,
    }];
    let library = Library::new(
        KizunaConfig {
            vault_root: String::new(),
            taxonomy_root: "Taxonomy".to_string(),
            asset_root: None,
            content_writable: None,
            daily_notes: None,
            tags: None,
            aliases: None,
            types: vec![anime_type],
        },
        vec![record],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let options = CalendarBuildOptions {
        year: 2024,
        month: 2,
        entity_type: None,
        include_daily_notes: true,
        season: None,
    };

    let entries = episode_calendar_entries(&library, &options);
    assert_eq!(entries.len(), 2); // March entry filtered out
    assert!(entries
        .iter()
        .all(|entry| entry.source == CalendarEntrySource::Episode));
    let completed = entries
        .iter()
        .find(|entry| entry.date == "2024-02-12")
        .unwrap();
    let episode = completed.episode.as_ref().unwrap();
    assert_eq!(episode.role, EpisodeDateRole::Completed);
    assert_eq!(episode.title, "Pilot");
    // The heading comes from the type's episodes section (schema-driven).
    assert_eq!(episode.heading, "Tracks");
}

// --- activity feed --------------------------------------------------------

fn activity_config(daily_paths: Option<Vec<String>>) -> KizunaConfig {
    let mut anime = entity_type("anime", "Anime");
    anime.fields = vec![
        date_field("aired", Some(DateRole::Completed)),
        date_field("planned", Some(DateRole::Planning)),
    ];
    anime.body_sections = vec![crate::types::BodySection {
        heading: "Episodes".to_string(),
        kind: crate::types::BodySectionKind::Episodes,
        external_fields: Vec::new(),
        tracking: None,
    }];
    KizunaConfig {
        vault_root: String::new(),
        taxonomy_root: "Taxonomy".to_string(),
        asset_root: None,
        content_writable: None,
        daily_notes: daily_paths.map(|paths| crate::types::DailyNotesConfig {
            paths,
            date_format: None,
            template: None,
            log: None,
        }),
        tags: None,
        aliases: None,
        types: vec![anime],
    }
}

fn activity_options(cursor: Option<&str>, months: u32) -> ActivityBuildOptions {
    activity_options_mode(cursor, months, ActivityMode::All, "2024-06-15")
}

fn activity_options_mode(
    cursor: Option<&str>,
    months: u32,
    mode: ActivityMode,
    today: &str,
) -> ActivityBuildOptions {
    ActivityBuildOptions {
        cursor: cursor.map(str::to_string),
        months,
        min_items: None,
        entity_type: None,
        include_daily_notes: true,
        mode,
        today: today.to_string(),
    }
}

/// Item-count paging (the feed): a page gathers whole months until it holds at
/// least `limit` items. `All` mode, so the fixture dates aren't date-filtered.
fn activity_options_items(cursor: Option<&str>, limit: u32) -> ActivityBuildOptions {
    ActivityBuildOptions {
        cursor: cursor.map(str::to_string),
        months: 1,
        min_items: Some(limit),
        entity_type: None,
        include_daily_notes: true,
        mode: ActivityMode::All,
        today: "2024-06-15".to_string(),
    }
}

/// An entity completed in the past (2024-05-10) and planned for the future
/// (2024-07-01), with one completed and one scheduled episode on those dates.
fn forward_and_back_record() -> EntityRecord {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    entity.dates = vec![
        date_value("aired", "2024-05-10"),
        date_value("planned", "2024-07-01"),
    ];
    let mut rec = record(entity);
    rec.episode_dates = vec![
        EpisodeDate {
            key: "1".to_string(),
            title: "Pilot".to_string(),
            date: "2024-05-10".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        },
        EpisodeDate {
            key: "2".to_string(),
            title: "Dawn".to_string(),
            date: "2024-07-01".to_string(),
            role: EpisodeDateRole::Scheduled,
            watched: false,
        },
    ];
    rec
}

#[tokio::test]
async fn build_calendar_merges_same_entity_same_day_into_one_item() {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    entity.dates = vec![date_value("aired", "2024-02-12")];
    let mut rec = record(entity);
    rec.episode_dates = vec![EpisodeDate {
        key: "1".to_string(),
        title: "Pilot".to_string(),
        date: "2024-02-12".to_string(),
        role: EpisodeDateRole::Completed,
        watched: true,
    }];
    let library = Library::new(
        activity_config(Some(vec!["Journal".to_string()])),
        vec![rec],
        Vec::new(),
        Vec::new(),
        String::new(),
    );

    let vfs = InMemoryVfs::new();
    vfs.insert_file(
        "Journal/2024-02-12.md",
        "- watched [[Steins;Gate 0 (Anime)]] 12 #Anime\n",
    );

    let response = build_calendar(
        &library,
        &vfs,
        CalendarBuildOptions {
            year: 2024,
            month: 2,
            entity_type: None,
            include_daily_notes: true,
            season: None,
        },
    )
    .await
    .unwrap();

    // The dated field, the completed episode, and the daily-note mention all share
    // (2024-02-12, anime:sv), so the day holds ONE item with three source entries
    // rather than three separate cards.
    let day = response
        .days
        .iter()
        .find(|day| day.date == "2024-02-12")
        .unwrap();
    assert_eq!(day.items.len(), 1);
    assert_eq!(day.counts.total, 1);
    let sources: Vec<_> = day.items[0]
        .entries
        .iter()
        .map(|entry| entry.source)
        .collect();
    assert!(sources.contains(&CalendarEntrySource::Taxonomy));
    assert!(sources.contains(&CalendarEntrySource::Episode));
    assert!(sources.contains(&CalendarEntrySource::DailyNote));
    // The day's counts hold the per-source facets across its merged cards.
    assert_eq!(day.counts.taxonomy, 1);
    assert_eq!(day.counts.episodes, 1);
    assert_eq!(day.counts.daily_notes, 1);
    assert_eq!(
        response
            .days
            .iter()
            .filter(|day| !day.items.is_empty())
            .count(),
        1
    );
}

#[tokio::test]
async fn build_activity_collapses_all_sources_for_one_date_and_entity() {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    entity.dates = vec![date_value("aired", "2024-02-12")];
    let mut rec = record(entity);
    rec.episode_dates = vec![EpisodeDate {
        key: "1".to_string(),
        title: "Pilot".to_string(),
        date: "2024-02-12".to_string(),
        role: EpisodeDateRole::Completed,
        watched: true,
    }];
    let library = Library::new(
        activity_config(Some(vec!["Journal".to_string()])),
        vec![rec],
        Vec::new(),
        Vec::new(),
        String::new(),
    );

    let vfs = InMemoryVfs::new();
    vfs.insert_file(
        "Journal/2024-02-12.md",
        "- watched [[Steins;Gate 0 (Anime)]] 12 #Anime\n",
    );

    let response = build_activity(&library, &vfs, activity_options(None, 12))
        .await
        .unwrap();

    // The daily-note line, the completed date stamp, and the episode completion
    // all share (2024-02-12, anime:sv) and collapse into one item.
    assert_eq!(response.items.len(), 1);
    let item = &response.items[0];
    assert_eq!(item.date, "2024-02-12");
    assert_eq!(item.entity.id, "anime:sv");
    assert_eq!(item.entries.len(), 3);
    let sources: Vec<_> = item.entries.iter().map(|entry| entry.source).collect();
    assert!(sources.contains(&CalendarEntrySource::Taxonomy));
    assert!(sources.contains(&CalendarEntrySource::Episode));
    assert!(sources.contains(&CalendarEntrySource::DailyNote));

    let date_field = item
        .entries
        .iter()
        .find(|entry| entry.source == CalendarEntrySource::Taxonomy)
        .unwrap();
    // The role is resolved from the schema, not guessed from the field name.
    assert_eq!(date_field.role, Some(DateRole::Completed));
    assert_eq!(date_field.date_field.as_deref(), Some("aired"));

    let note = item
        .entries
        .iter()
        .find(|entry| entry.source == CalendarEntrySource::DailyNote)
        .unwrap();
    assert!(note
        .snippets
        .as_ref()
        .unwrap()
        .iter()
        .any(|snippet| snippet.text.contains("12")));
}

#[tokio::test]
async fn build_activity_aggregates_an_episode_binge_into_one_entry() {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    let mut rec = record(entity);
    rec.episode_dates = (3..=6)
        .map(|number| EpisodeDate {
            key: number.to_string(),
            title: format!("Episode {number}"),
            date: "2024-05-01".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        })
        .collect();
    let library = Library::new(
        activity_config(None),
        vec![rec],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let response = build_activity(&library, &vfs, activity_options(None, 12))
        .await
        .unwrap();

    assert_eq!(response.items.len(), 1);
    let entries = &response.items[0].entries;
    assert_eq!(entries.len(), 1);
    let episode = &entries[0];
    assert_eq!(episode.source, CalendarEntrySource::Episode);
    assert_eq!(episode.episode_role, Some(EpisodeDateRole::Completed));
    let keys: Vec<_> = episode
        .episodes
        .as_ref()
        .unwrap()
        .iter()
        .map(|item| item.key.as_str())
        .collect();
    assert_eq!(keys, ["3", "4", "5", "6"]);
}

#[tokio::test]
async fn build_activity_pages_by_month_and_terminates() {
    let mut records = Vec::new();
    for (index, date) in ["2024-01-15", "2024-03-15", "2024-05-15"]
        .iter()
        .enumerate()
    {
        let mut entity = summary("anime", "Anime", &format!("Show {index}"));
        entity.id = format!("anime:{index}");
        entity.dates = vec![date_value("aired", date)];
        records.push(record(entity));
    }
    let library = Library::new(
        activity_config(None),
        records,
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let page1 = build_activity(&library, &vfs, activity_options(None, 1))
        .await
        .unwrap();
    assert_eq!(page1.items.len(), 1);
    assert_eq!(page1.items[0].date, "2024-05-15");
    assert_eq!(page1.cursor.as_deref(), Some("2024-05"));

    let page2 = build_activity(&library, &vfs, activity_options(page1.cursor.as_deref(), 1))
        .await
        .unwrap();
    assert_eq!(page2.items[0].date, "2024-03-15");
    assert_eq!(page2.cursor.as_deref(), Some("2024-03"));

    let page3 = build_activity(&library, &vfs, activity_options(page2.cursor.as_deref(), 1))
        .await
        .unwrap();
    assert_eq!(page3.items[0].date, "2024-01-15");
    assert_eq!(page3.cursor, None);
}

/// The feed pages by item count: sparse months collapse into one page instead of
/// one request each (the reported UX problem — one item in Dec/Sep/Jun/Mar should
/// arrive together).
#[tokio::test]
async fn build_activity_item_paging_collapses_sparse_months_into_one_page() {
    let mut records = Vec::new();
    for (index, date) in ["2024-12-10", "2024-09-10", "2024-06-10", "2024-03-10"]
        .iter()
        .enumerate()
    {
        let mut entity = summary("anime", "Anime", &format!("Show {index}"));
        entity.id = format!("anime:{index}");
        entity.dates = vec![date_value("aired", date)];
        records.push(record(entity));
    }
    let library = Library::new(
        activity_config(None),
        records,
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    // A single page (limit 20) gathers all four scattered months at once.
    let page = build_activity(&library, &vfs, activity_options_items(None, 20))
        .await
        .unwrap();
    let dates: Vec<_> = page.items.iter().map(|item| item.date.as_str()).collect();
    assert_eq!(
        dates,
        ["2024-12-10", "2024-09-10", "2024-06-10", "2024-03-10"]
    );
    assert_eq!(page.cursor, None); // nothing left to page
}

#[tokio::test]
async fn build_activity_item_paging_fills_target_then_pages_the_rest() {
    // One item per month across six months; a limit of 3 fills the first page with
    // the three most recent (whole months), and the cursor continues to the rest.
    let months = [
        "2024-12-10",
        "2024-11-10",
        "2024-10-10",
        "2024-09-10",
        "2024-08-10",
        "2024-07-10",
    ];
    let mut records = Vec::new();
    for (index, date) in months.iter().enumerate() {
        let mut entity = summary("anime", "Anime", &format!("Show {index}"));
        entity.id = format!("anime:{index}");
        entity.dates = vec![date_value("aired", date)];
        records.push(record(entity));
    }
    let library = Library::new(
        activity_config(None),
        records,
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let page1 = build_activity(&library, &vfs, activity_options_items(None, 3))
        .await
        .unwrap();
    let dates1: Vec<_> = page1.items.iter().map(|item| item.date.as_str()).collect();
    assert_eq!(dates1, ["2024-12-10", "2024-11-10", "2024-10-10"]);
    assert_eq!(page1.cursor.as_deref(), Some("2024-10"));

    let page2 = build_activity(
        &library,
        &vfs,
        activity_options_items(page1.cursor.as_deref(), 3),
    )
    .await
    .unwrap();
    let dates2: Vec<_> = page2.items.iter().map(|item| item.date.as_str()).collect();
    assert_eq!(dates2, ["2024-09-10", "2024-08-10", "2024-07-10"]);
    assert_eq!(page2.cursor, None);
}

#[tokio::test]
async fn build_activity_recent_hides_forward_looking() {
    let library = Library::new(
        activity_config(None),
        vec![forward_and_back_record()],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let response = build_activity(
        &library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::Recent, "2024-06-15"),
    )
    .await
    .unwrap();

    // Only the completed date + completed episode on 2024-05-10 survive; the
    // planning date and scheduled episode (both 2024-07-01) are hidden.
    assert_eq!(response.items.len(), 1);
    let item = &response.items[0];
    assert_eq!(item.date, "2024-05-10");
    assert!(item
        .entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Completed)));
    assert!(item
        .entries
        .iter()
        .any(|entry| entry.episode_role == Some(EpisodeDateRole::Completed)));
    assert!(response
        .items
        .iter()
        .flat_map(|item| &item.entries)
        .all(|entry| entry.role != Some(DateRole::Planning)
            && entry.episode_role != Some(EpisodeDateRole::Scheduled)));
}

#[tokio::test]
async fn build_activity_up_next_shows_only_future_ascending() {
    let library = Library::new(
        activity_config(None),
        vec![forward_and_back_record()],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let response = build_activity(
        &library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::UpNext, "2024-06-15"),
    )
    .await
    .unwrap();

    // Only the future month: the planning date + scheduled episode on 2024-07-01.
    assert_eq!(response.items.len(), 1);
    let item = &response.items[0];
    assert_eq!(item.date, "2024-07-01");
    assert!(item
        .entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Planning)));
    assert!(item
        .entries
        .iter()
        .any(|entry| entry.episode_role == Some(EpisodeDateRole::Scheduled)));
    assert!(response
        .items
        .iter()
        .flat_map(|item| &item.entries)
        .all(|entry| entry.role != Some(DateRole::Completed)
            && entry.episode_role != Some(EpisodeDateRole::Completed)));
}

#[tokio::test]
async fn build_activity_up_next_hides_today_items_already_done() {
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    entity.dates = vec![
        date_value("planned", "2024-06-15"),
        date_value("aired", "2024-06-15"),
    ];
    let mut rec = record(entity);
    rec.episode_dates = vec![
        EpisodeDate {
            key: "5".to_string(),
            title: "Five".to_string(),
            date: "2024-06-15".to_string(),
            role: EpisodeDateRole::Scheduled,
            watched: false,
        },
        EpisodeDate {
            key: "5".to_string(),
            title: "Five".to_string(),
            date: "2024-06-15".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        },
    ];
    let library = Library::new(
        activity_config(None),
        vec![rec],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let response = build_activity(
        &library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::UpNext, "2024-06-15"),
    )
    .await
    .unwrap();

    // Planning-today is hidden (the entity is completed today) and scheduled
    // episode 5 is hidden (episode 5 is completed today) → nothing remains.
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn build_activity_up_next_hides_episode_completed_on_a_different_day() {
    // Episode 5 airs 2024-07-01 (future) but was watched early on 2024-06-10. The
    // completion lives in a *different* (date, entity) group, so only a global
    // reconciliation — reading the entity's full episode-date set — hides the future
    // air date from "up next".
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    let mut rec = record(entity);
    rec.episode_dates = vec![
        EpisodeDate {
            key: "5".to_string(),
            title: "Five".to_string(),
            date: "2024-07-01".to_string(),
            role: EpisodeDateRole::Scheduled,
            watched: false,
        },
        EpisodeDate {
            key: "5".to_string(),
            title: "Five".to_string(),
            date: "2024-06-10".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        },
    ];
    let library = Library::new(
        activity_config(None),
        vec![rec],
        Vec::new(),
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();

    let response = build_activity(
        &library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::UpNext, "2024-06-15"),
    )
    .await
    .unwrap();

    // The early watch (2024-06-10) is past, and the future air date (2024-07-01) is
    // suppressed because episode 5 is already completed — so nothing is up next.
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn build_activity_discovers_daily_note_only_months_from_relations() {
    // No dates and no episodes — August's only signal is a daily-note mention, so
    // the month must be discovered from the resident (index-cached) relation graph
    // rather than a VFS walk. This pins the cache-driven discovery.
    let mut entity = summary("anime", "Anime", "Steins;Gate 0 (Anime)");
    entity.id = "anime:sv".to_string();
    let relation = Relation {
        source_id: "daily-note:2024-08-20:Journal/2024-08-20.md".to_string(),
        target_id: Some(entity.id.clone()),
        target_title: "Steins;Gate 0".to_string(),
        target_type: Some("anime".to_string()),
        field: "daily-note".to_string(),
        direction: RelationDirection::Out,
    };
    let library = Library::new(
        activity_config(Some(vec!["Journal".to_string()])),
        vec![record(entity)],
        vec![relation],
        Vec::new(),
        String::new(),
    );

    let vfs = InMemoryVfs::new();
    vfs.insert_file(
        "Journal/2024-08-20.md",
        "- watched [[Steins;Gate 0 (Anime)]] 1 #Anime\n",
    );

    let response = build_activity(&library, &vfs, activity_options(None, 12))
        .await
        .unwrap();

    assert_eq!(response.items.len(), 1);
    let item = &response.items[0];
    assert_eq!(item.date, "2024-08-20");
    assert_eq!(item.entity.id, "anime:sv");
    assert!(item
        .entries
        .iter()
        .any(|entry| entry.source == CalendarEntrySource::DailyNote));
}

// --- status-driven feed accuracy (Phase 2) --------------------------------

fn with_status(mut summary: EntitySummary, canonical: CanonicalStatus) -> EntitySummary {
    summary.status = Some(ResolvedStatus {
        field: "status".to_string(),
        value: format!("{canonical:?}"),
        canonical: Some(canonical),
    });
    summary
}

/// An entity with a single planning date, at `date`, plus a canonical status.
fn planning_record(date: &str, status: CanonicalStatus) -> EntityRecord {
    let mut entity = with_status(summary("anime", "Anime", "Steins;Gate 0 (Anime)"), status);
    entity.id = "anime:sv".to_string();
    entity.dates = vec![date_value("planned", date)];
    record(entity)
}

async fn up_next(library: &Library, today: &str) -> ActivityResponse {
    let vfs = InMemoryVfs::new();
    build_activity(
        library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::UpNext, today),
    )
    .await
    .unwrap()
}

async fn recent(library: &Library, today: &str) -> ActivityResponse {
    let vfs = InMemoryVfs::new();
    build_activity(
        library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::Recent, today),
    )
    .await
    .unwrap()
}

async fn catch_up(library: &Library, today: &str) -> ActivityResponse {
    let vfs = InMemoryVfs::new();
    build_activity(
        library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::CatchUp, today),
    )
    .await
    .unwrap()
}

fn library_of(record: EntityRecord) -> Library {
    Library::new(
        activity_config(None),
        vec![record],
        Vec::new(),
        Vec::new(),
        String::new(),
    )
}

fn library_of_records(records: Vec<EntityRecord>) -> Library {
    Library::new(
        activity_config(None),
        records,
        Vec::new(),
        Vec::new(),
        String::new(),
    )
}

#[tokio::test]
async fn up_next_hides_a_completed_entitys_future_plans_and_episodes() {
    // forward_and_back has a future planning date + scheduled episode; once the
    // entity is completed, neither is "up next" (the intention is fulfilled).
    let mut rec = forward_and_back_record();
    rec.summary = with_status(rec.summary, CanonicalStatus::Completed);
    let response = up_next(&library_of(rec), "2024-06-15").await;
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn up_next_hides_a_dropped_entitys_future_episodes() {
    let mut rec = forward_and_back_record();
    rec.summary = with_status(rec.summary, CanonicalStatus::Dropped);
    let response = up_next(&library_of(rec), "2024-06-15").await;
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn up_next_hides_a_paused_entitys_future_plans_and_episodes() {
    // A paused entity is deliberately deferred — its future planning date and
    // scheduled episode must not nag in up next.
    let mut rec = forward_and_back_record();
    rec.summary = with_status(rec.summary, CanonicalStatus::Paused);
    let response = up_next(&library_of(rec), "2024-06-15").await;
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn recent_keeps_daily_note_mentions_of_a_dropped_entity() {
    // A daily-note mention is a factual diary record — dropping the entity must not
    // remove it from the "recent" feed.
    let mut entity = with_status(
        summary("anime", "Anime", "Steins;Gate 0 (Anime)"),
        CanonicalStatus::Dropped,
    );
    entity.id = "anime:sv".to_string();
    let relation = Relation {
        source_id: "daily-note:2024-05-20:Journal/2024-05-20.md".to_string(),
        target_id: Some(entity.id.clone()),
        target_title: "Steins;Gate 0".to_string(),
        target_type: Some("anime".to_string()),
        field: "daily-note".to_string(),
        direction: RelationDirection::Out,
    };
    let library = Library::new(
        activity_config(Some(vec!["Journal".to_string()])),
        vec![record(entity)],
        vec![relation],
        Vec::new(),
        String::new(),
    );
    let vfs = InMemoryVfs::new();
    vfs.insert_file(
        "Journal/2024-05-20.md",
        "- rewatched [[Steins;Gate 0 (Anime)]] 3\n",
    );

    let response = build_activity(
        &library,
        &vfs,
        activity_options_mode(None, 12, ActivityMode::Recent, "2024-06-15"),
    )
    .await
    .unwrap();
    assert_eq!(response.items.len(), 1);
    assert!(response.items[0]
        .entries
        .iter()
        .any(|entry| entry.source == CalendarEntrySource::DailyNote));
}

#[tokio::test]
async fn recent_keeps_completed_episodes_of_dropped_and_paused_entities() {
    // Dropping or pausing an entity removes it from "up next" but must NOT erase
    // its history: a completed episode still belongs in the diary.
    for status in [CanonicalStatus::Dropped, CanonicalStatus::Paused] {
        let mut entity = with_status(summary("anime", "Anime", "Steins;Gate 0 (Anime)"), status);
        entity.id = "anime:sv".to_string();
        let mut rec = record(entity);
        rec.episode_dates = vec![EpisodeDate {
            key: "3".to_string(),
            title: "Three".to_string(),
            date: "2024-05-10".to_string(),
            role: EpisodeDateRole::Completed,
            watched: true,
        }];
        let response = recent(&library_of(rec), "2024-06-15").await;
        assert_eq!(response.items.len(), 1, "status {status:?}");
        assert!(response.items[0]
            .entries
            .iter()
            .any(|entry| entry.episode_role == Some(EpisodeDateRole::Completed)));
    }
}

#[tokio::test]
async fn up_next_excludes_a_past_planning_date_even_while_planning() {
    // Forward-only: a planning date in the past (2024-05-01) is never "up next",
    // even when the entity is still `planning`. A released/aired thing you haven't
    // gotten to is not something to act on *now* — it belongs to "recent", and
    // surfacing every past release date would flood the feed.
    let response = up_next(
        &library_of(planning_record("2024-05-01", CanonicalStatus::Planning)),
        "2024-06-15",
    )
    .await;
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn up_next_includes_a_today_planning_date() {
    // Forward-only still includes *today* — a plan dated today is up next.
    let response = up_next(
        &library_of(planning_record("2024-06-15", CanonicalStatus::Planning)),
        "2024-06-15",
    )
    .await;
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].date, "2024-06-15");
    assert!(response.items[0]
        .entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Planning)));
}

#[tokio::test]
async fn up_next_hides_a_spent_future_intention_once_ongoing() {
    // A future planning date on an entity that's already ongoing is spent.
    let response = up_next(
        &library_of(planning_record("2024-07-01", CanonicalStatus::Ongoing)),
        "2024-06-15",
    )
    .await;
    assert!(response.items.is_empty());
}

// --- catch up (past planning, still planning) ------------------------------

/// A planning record with a specific id, so several can coexist in one library.
fn planning_record_id(id: &str, date: &str, status: CanonicalStatus) -> EntityRecord {
    let mut entity = with_status(summary("anime", "Anime", id), status);
    entity.id = format!("anime:{id}");
    entity.dates = vec![date_value("planned", date)];
    record(entity)
}

#[tokio::test]
async fn catch_up_lists_a_past_planning_date_while_still_planning() {
    let response = catch_up(
        &library_of(planning_record("2024-05-01", CanonicalStatus::Planning)),
        "2024-06-15",
    )
    .await;
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].date, "2024-05-01");
    assert!(response.items[0]
        .entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Planning)));
}

#[tokio::test]
async fn catch_up_excludes_today_and_future_planning() {
    // Today and later belong to "up next", not "catch up".
    for date in ["2024-06-15", "2024-07-01"] {
        let response = catch_up(
            &library_of(planning_record(date, CanonicalStatus::Planning)),
            "2024-06-15",
        )
        .await;
        assert!(response.items.is_empty(), "date {date}");
    }
}

#[tokio::test]
async fn catch_up_excludes_past_planning_that_is_no_longer_planning() {
    // Once you've started/finished/paused/dropped it, it's not something to catch
    // up on — only a *still-planning* past date qualifies.
    for status in [
        CanonicalStatus::Ongoing,
        CanonicalStatus::Paused,
        CanonicalStatus::Completed,
        CanonicalStatus::Dropped,
    ] {
        let response = catch_up(
            &library_of(planning_record("2024-05-01", status)),
            "2024-06-15",
        )
        .await;
        assert!(response.items.is_empty(), "status {status:?}");
    }
}

#[tokio::test]
async fn catch_up_is_reverse_chronological() {
    let records = vec![
        planning_record_id("a", "2024-01-15", CanonicalStatus::Planning),
        planning_record_id("b", "2024-05-01", CanonicalStatus::Planning),
        planning_record_id("c", "2024-03-10", CanonicalStatus::Planning),
    ];
    let response = catch_up(&library_of_records(records), "2024-06-15").await;
    let dates: Vec<_> = response
        .items
        .iter()
        .map(|item| item.date.as_str())
        .collect();
    assert_eq!(dates, ["2024-05-01", "2024-03-10", "2024-01-15"]);
}

#[tokio::test]
async fn catch_up_excludes_episodes_and_daily_notes() {
    // A still-planning entity with a past planning date AND a past completed episode:
    // catch up surfaces the entity once via its planning date; episode history never
    // rides along (the episode nag below is for *ongoing* entities' unwatched air
    // dates only).
    let mut entity = with_status(
        summary("anime", "Anime", "Steins;Gate 0 (Anime)"),
        CanonicalStatus::Planning,
    );
    entity.id = "anime:sv".to_string();
    entity.dates = vec![date_value("planned", "2024-05-01")];
    let mut rec = record(entity);
    rec.episode_dates = vec![EpisodeDate {
        key: "1".to_string(),
        title: "Pilot".to_string(),
        date: "2024-05-02".to_string(),
        role: EpisodeDateRole::Completed,
        watched: true,
    }];
    let response = catch_up(&library_of(rec), "2024-06-15").await;
    let entries: Vec<_> = response
        .items
        .iter()
        .flat_map(|item| &item.entries)
        .collect();
    assert!(entries
        .iter()
        .all(|entry| entry.source == CalendarEntrySource::Taxonomy));
    assert!(entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Planning)));
}

// --- catch up (ongoing, aired-but-unwatched episodes) -----------------------

fn episode_date(key: &str, date: &str, role: EpisodeDateRole) -> EpisodeDate {
    EpisodeDate {
        key: key.to_string(),
        title: format!("Episode {key}"),
        date: date.to_string(),
        role,
        watched: role == EpisodeDateRole::Completed,
    }
}

/// An entity with the given status and episode dates (no taxonomy dates).
fn episode_record(status: CanonicalStatus, episode_dates: Vec<EpisodeDate>) -> EntityRecord {
    let mut entity = with_status(summary("anime", "Anime", "Steins;Gate 0 (Anime)"), status);
    entity.id = "anime:sv".to_string();
    let mut rec = record(entity);
    rec.episode_dates = episode_dates;
    rec
}

#[tokio::test]
async fn catch_up_lists_unwatched_aired_episodes_one_item_per_air_date() {
    // Episode 1 aired and was watched; 2 aired in April, 3 and 4 aired together in
    // June — all three unwatched. Like up next mirrored backward: one item per
    // missed air date (reverse-chronological, across month pages), and only
    // same-day episodes merge into one entry.
    let response = catch_up(
        &library_of(episode_record(
            CanonicalStatus::Ongoing,
            vec![
                episode_date("1", "2024-04-01", EpisodeDateRole::Scheduled),
                episode_date("1", "2024-04-02", EpisodeDateRole::Completed),
                episode_date("2", "2024-04-20", EpisodeDateRole::Scheduled),
                episode_date("3", "2024-06-08", EpisodeDateRole::Scheduled),
                episode_date("4", "2024-06-08", EpisodeDateRole::Scheduled),
            ],
        )),
        "2024-06-15",
    )
    .await;
    let items: Vec<(&str, Vec<&str>)> = response
        .items
        .iter()
        .map(|item| {
            assert_eq!(item.entries.len(), 1, "date {}", item.date);
            let entry = &item.entries[0];
            assert_eq!(entry.episode_role, Some(EpisodeDateRole::Scheduled));
            (
                item.date.as_str(),
                entry
                    .episodes
                    .as_ref()
                    .unwrap()
                    .iter()
                    .map(|episode| episode.key.as_str())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [("2024-06-08", vec!["3", "4"]), ("2024-04-20", vec!["2"])]
    );
}

#[tokio::test]
async fn catch_up_excludes_watched_and_not_yet_aired_episodes() {
    // Fully caught up (every aired episode watched, next air date today or later):
    // nothing to catch up on — today's air date belongs to "up next".
    let response = catch_up(
        &library_of(episode_record(
            CanonicalStatus::Ongoing,
            vec![
                episode_date("1", "2024-06-01", EpisodeDateRole::Scheduled),
                episode_date("1", "2024-06-10", EpisodeDateRole::Completed),
                episode_date("2", "2024-06-15", EpisodeDateRole::Scheduled),
                episode_date("3", "2024-06-22", EpisodeDateRole::Scheduled),
            ],
        )),
        "2024-06-15",
    )
    .await;
    assert!(response.items.is_empty());
}

#[tokio::test]
async fn catch_up_excludes_a_checked_episode_without_a_completion_date() {
    // A hand-edited `- [x]` with no `✅` stamp yields a scheduled entry marked
    // watched and no completed entry — still consumed, so it must not nag. Only
    // the unchecked episode 2's air date surfaces.
    let mut checked = episode_date("1", "2024-06-08", EpisodeDateRole::Scheduled);
    checked.watched = true;
    let response = catch_up(
        &library_of(episode_record(
            CanonicalStatus::Ongoing,
            vec![
                checked,
                episode_date("2", "2024-06-01", EpisodeDateRole::Scheduled),
            ],
        )),
        "2024-06-15",
    )
    .await;
    assert_eq!(response.items.len(), 1);
    let item = &response.items[0];
    assert_eq!(item.date, "2024-06-01");
    let keys: Vec<_> = item.entries[0]
        .episodes
        .as_ref()
        .unwrap()
        .iter()
        .map(|episode| episode.key.as_str())
        .collect();
    assert_eq!(keys, ["2"]);
}

#[tokio::test]
async fn catch_up_episode_nag_is_for_ongoing_entities_only() {
    // The unwatched-air-date nag is about something you're actively watching.
    // Planning hasn't started (its planning date nags instead), and
    // paused/completed/dropped are deferred or done.
    for status in [
        CanonicalStatus::Planning,
        CanonicalStatus::Paused,
        CanonicalStatus::Completed,
        CanonicalStatus::Dropped,
    ] {
        let response = catch_up(
            &library_of(episode_record(
                status,
                vec![episode_date("1", "2024-06-01", EpisodeDateRole::Scheduled)],
            )),
            "2024-06-15",
        )
        .await;
        assert!(response.items.is_empty(), "status {status:?}");
    }
}

#[tokio::test]
async fn recent_shows_a_completed_plans_date_as_a_proxy_record() {
    // A completed entity whose only date is its (past) planning date: the planning
    // date stands in as the completion record, so it appears in "recent".
    let response = recent(
        &library_of(planning_record("2024-05-01", CanonicalStatus::Completed)),
        "2024-06-15",
    )
    .await;
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].date, "2024-05-01");
    assert!(response.items[0]
        .entries
        .iter()
        .any(|entry| entry.role == Some(DateRole::Planning)));
}

#[tokio::test]
async fn recent_does_not_proxy_when_a_completed_stamp_exists() {
    // With an explicit completed stamp, the completed date is the record; the
    // planning date is not also surfaced as a proxy.
    let mut entity = with_status(
        summary("anime", "Anime", "Steins;Gate 0 (Anime)"),
        CanonicalStatus::Completed,
    );
    entity.id = "anime:sv".to_string();
    entity.dates = vec![
        date_value("planned", "2024-05-01"),
        date_value("aired", "2024-05-10"),
    ];
    let response = recent(&library_of(record(entity)), "2024-06-15").await;
    let planning_dates: Vec<_> = response
        .items
        .iter()
        .flat_map(|item| &item.entries)
        .filter(|entry| entry.role == Some(DateRole::Planning))
        .collect();
    assert!(planning_dates.is_empty(), "planning date should not proxy");
    assert!(response.items.iter().any(|item| item.date == "2024-05-10"));
}

// --- event date role (Phase 4) --------------------------------------------

fn event_config() -> KizunaConfig {
    let mut concert = entity_type("concert", "Concert");
    concert.fields = vec![date_field("happens_on", Some(DateRole::Event))];
    KizunaConfig {
        vault_root: String::new(),
        taxonomy_root: "Taxonomy".to_string(),
        asset_root: None,
        content_writable: None,
        daily_notes: None,
        tags: None,
        aliases: None,
        types: vec![concert],
    }
}

fn event_record(date: &str, status: CanonicalStatus) -> EntityRecord {
    let mut entity = with_status(summary("concert", "Concert", "Aurora Live"), status);
    entity.id = "concert:aurora".to_string();
    entity.dates = vec![date_value("happens_on", date)];
    record(entity)
}

fn event_library(record: EntityRecord) -> Library {
    Library::new(
        event_config(),
        vec![record],
        Vec::new(),
        Vec::new(),
        String::new(),
    )
}

async fn event_modes(date: &str, status: CanonicalStatus) -> (bool, bool) {
    let today = "2024-06-15";
    let up = up_next(&event_library(event_record(date, status)), today).await;
    let rec = recent(&event_library(event_record(date, status)), today).await;
    let has = |response: &ActivityResponse| {
        response
            .items
            .iter()
            .flat_map(|item| &item.entries)
            .any(|entry| entry.role == Some(DateRole::Event))
    };
    (has(&up), has(&rec))
}

#[tokio::test]
async fn event_future_planning_is_upcoming_only() {
    // future + planning → up next yes, recent no.
    assert_eq!(
        event_modes("2024-07-01", CanonicalStatus::Planning).await,
        (true, false)
    );
}

#[tokio::test]
async fn event_past_planning_is_missed_recent_only() {
    // past + planning → up next no (not upcoming), recent yes (missed nudge).
    assert_eq!(
        event_modes("2024-05-01", CanonicalStatus::Planning).await,
        (false, true)
    );
}

#[tokio::test]
async fn event_today_planning_shows_in_both() {
    // today + planning → both (maybe hours away, maybe already attended).
    assert_eq!(
        event_modes("2024-06-15", CanonicalStatus::Planning).await,
        (true, true)
    );
}

#[tokio::test]
async fn event_past_completed_is_attended_recent_only() {
    // past + completed → recent yes (attended), never up next.
    assert_eq!(
        event_modes("2024-05-01", CanonicalStatus::Completed).await,
        (false, true)
    );
}

#[tokio::test]
async fn event_today_completed_is_recent_only() {
    // today + completed → recent only (already attended).
    assert_eq!(
        event_modes("2024-06-15", CanonicalStatus::Completed).await,
        (false, true)
    );
}

#[tokio::test]
async fn event_future_completed_is_time_travel_and_hidden() {
    // future + completed → contradictory: shown in neither feed.
    assert_eq!(
        event_modes("2024-07-01", CanonicalStatus::Completed).await,
        (false, false)
    );
}

#[tokio::test]
async fn recent_excludes_a_future_completed_stamp_time_travel() {
    // A completed date in the future is contradictory — it must not show as a
    // "recent" record (a cleanup queue surfaces it instead; Phase 4).
    let mut entity = with_status(
        summary("anime", "Anime", "Steins;Gate 0 (Anime)"),
        CanonicalStatus::Completed,
    );
    entity.id = "anime:sv".to_string();
    entity.dates = vec![date_value("aired", "2024-07-01")];
    let response = recent(&library_of(record(entity)), "2024-06-15").await;
    assert!(response.items.is_empty());
}

// --- season planning fields ------------------------------------------------
//
// A season names a stretch of time, so it can't be stamped on a day the way a
// date is. The forward-looking feeds anchor it instead: up next reads it as
// "starts on", catch up as "runs until", and the season already underway
// answers both. Today is 2024-06-15 throughout, i.e. inside 2024 Spring
// (April–June).

fn season_field(name: &str, role: Option<DateRole>) -> FieldConfig {
    FieldConfig {
        field_type: FieldType::Season,
        ..date_field(name, role)
    }
}

fn season_library(role: DateRole, records: Vec<EntityRecord>) -> Library {
    let mut config = activity_config(None);
    config.types[0]
        .fields
        .push(season_field("season", Some(role)));
    Library::new(config, records, Vec::new(), Vec::new(), String::new())
}

fn season_record(basename: &str, value: &str, status: CanonicalStatus) -> EntityRecord {
    let mut entity = with_status(summary("anime", "Anime", basename), status);
    entity.dates = vec![date_value("season", value)];
    record(entity)
}

#[tokio::test]
async fn the_running_season_is_both_up_next_and_catch_up() {
    // It has started (so it's available to catch up on) and hasn't ended (so
    // it's still ahead) — both readings are true at once, and both anchor to
    // today rather than to a day outside the feed's window.
    let library = season_library(
        DateRole::Planning,
        vec![season_record(
            "Spring Show",
            "2024 Spring",
            CanonicalStatus::Planning,
        )],
    );

    let up = up_next(&library, "2024-06-15").await;
    let catch = catch_up(&library, "2024-06-15").await;

    assert_eq!(up.items.len(), 1);
    assert_eq!(up.items[0].date, "2024-06-15");
    assert_eq!(up.items[0].date_text.as_deref(), Some("2024 Spring"));
    assert_eq!(
        up.items[0].entries[0].role,
        Some(DateRole::Planning),
        "a season keeps the role its schema gives it"
    );
    assert_eq!(catch.items.len(), 1);
    assert_eq!(catch.items[0].date, "2024-06-15");
    assert_eq!(catch.items[0].date_text.as_deref(), Some("2024 Spring"));
}

#[tokio::test]
async fn future_seasons_are_up_next_only_ordered_by_their_first_day() {
    let library = season_library(
        DateRole::Planning,
        vec![
            season_record("Winter Show", "2025 Winter", CanonicalStatus::Planning),
            season_record("Autumn Show", "2024 Autumn", CanonicalStatus::Planning),
        ],
    );

    let up = up_next(&library, "2024-06-15").await;
    let catch = catch_up(&library, "2024-06-15").await;

    let dates: Vec<&str> = up.items.iter().map(|item| item.date.as_str()).collect();
    assert_eq!(dates, ["2024-10-01", "2025-01-01"]);
    assert!(catch.items.is_empty(), "nothing to catch up on yet");
}

#[tokio::test]
async fn past_seasons_are_catch_up_only_ordered_by_their_last_day() {
    let library = season_library(
        DateRole::Planning,
        vec![
            season_record("Autumn Show", "2023 Autumn", CanonicalStatus::Planning),
            season_record("Winter Show", "2024年冬", CanonicalStatus::Planning),
        ],
    );

    let up = up_next(&library, "2024-06-15").await;
    let catch = catch_up(&library, "2024-06-15").await;

    // Newest first, and the Japanese-written value anchors like any other.
    let dates: Vec<&str> = catch.items.iter().map(|item| item.date.as_str()).collect();
    assert_eq!(dates, ["2024-03-31", "2023-12-31"]);
    assert_eq!(catch.items[0].date_text.as_deref(), Some("2024年冬"));
    assert!(up.items.is_empty(), "a finished season is not ahead of you");
}

#[tokio::test]
async fn a_season_answers_the_status_question_exactly_as_a_date_does() {
    let running = "2024 Spring";
    for status in [
        CanonicalStatus::Completed,
        CanonicalStatus::Dropped,
        CanonicalStatus::Paused,
    ] {
        let library = season_library(
            DateRole::Planning,
            vec![season_record("Show", running, status)],
        );
        assert!(
            up_next(&library, "2024-06-15").await.items.is_empty(),
            "{status:?} is fulfilled, abandoned or deferred — never up next"
        );
        assert!(
            catch_up(&library, "2024-06-15").await.items.is_empty(),
            "{status:?} is not still on your list"
        );
    }

    // Ongoing: the plan is spent, but you haven't finished — so neither feed
    // nags, matching a planning *date* on the same entity.
    let library = season_library(
        DateRole::Planning,
        vec![season_record("Show", running, CanonicalStatus::Ongoing)],
    );
    assert!(up_next(&library, "2024-06-15").await.items.is_empty());
    assert!(catch_up(&library, "2024-06-15").await.items.is_empty());
}

#[tokio::test]
async fn seasons_stay_out_of_recent_and_off_the_calendar() {
    // Recent is a record of what happened and a season is a plan; the calendar
    // places days, and a season isn't one. Both are unchanged by this feature.
    let library = season_library(
        DateRole::Planning,
        vec![season_record(
            "Spring Show",
            "2024 Spring",
            CanonicalStatus::Planning,
        )],
    );

    assert!(recent(&library, "2024-06-15").await.items.is_empty());

    let vfs = InMemoryVfs::new();
    let calendar = build_calendar(
        &library,
        &vfs,
        CalendarBuildOptions {
            year: 2024,
            month: 4,
            entity_type: None,
            include_daily_notes: true,
            season: None,
        },
    )
    .await
    .unwrap();
    assert!(
        calendar.days.iter().all(|day| day.items.is_empty()),
        "no square holds a season"
    );
}

#[tokio::test]
async fn only_planning_seasons_anchor() {
    // `started`/`completed` seasons have no settled meaning for these feeds yet,
    // so they keep the exact-date behaviour: out of both.
    for role in [DateRole::Started, DateRole::Completed, DateRole::Event] {
        let library = season_library(
            role,
            vec![season_record(
                "Show",
                "2024 Autumn",
                CanonicalStatus::Planning,
            )],
        );
        assert!(
            up_next(&library, "2024-06-15").await.items.is_empty(),
            "{role:?}"
        );
        assert!(
            catch_up(&library, "2024-06-15").await.items.is_empty(),
            "{role:?}"
        );
    }
}

#[tokio::test]
async fn an_item_that_also_carries_a_real_date_keeps_showing_its_day() {
    // The season anchors to 2024-10-01, where this entity's planning date
    // already sits — so the day is a fact about the item, not an invention, and
    // the item shows it.
    let mut rec = season_record("Autumn Show", "2024 Autumn", CanonicalStatus::Planning);
    rec.summary.dates.push(date_value("planned", "2024-10-01"));
    let library = season_library(DateRole::Planning, vec![rec]);

    let up = up_next(&library, "2024-06-15").await;

    assert_eq!(up.items.len(), 1);
    assert_eq!(up.items[0].date, "2024-10-01");
    assert_eq!(up.items[0].entries.len(), 2);
    assert_eq!(up.items[0].date_text, None);
}

#[tokio::test]
async fn a_season_field_holding_an_exact_date_still_reads_as_its_season() {
    // The schema says this field is a season, so that's what it means — the same
    // reading the smart-list filters give it.
    let library = season_library(
        DateRole::Planning,
        vec![season_record(
            "Show",
            "2024-11-20",
            CanonicalStatus::Planning,
        )],
    );

    let up = up_next(&library, "2024-06-15").await;

    assert_eq!(up.items.len(), 1);
    assert_eq!(
        up.items[0].date, "2024-10-01",
        "autumn's first day, not the 20th"
    );
    assert_eq!(up.items[0].date_text.as_deref(), Some("2024-11-20"));
}
