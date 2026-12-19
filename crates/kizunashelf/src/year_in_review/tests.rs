use super::*;
use crate::library::read_library;
use crate::types::{
    BodySection, BodySectionKind, DailyNotesConfig, EntityTypeConfig, EnumRole, FieldConfig,
    KizunaConfig, StatusValues, TagsConfig,
};
use crate::vfs::InMemoryVfs;
use std::sync::Arc;

const TODAY: &str = "2026-12-18";

fn field(name: &str, field_type: FieldType) -> FieldConfig {
    FieldConfig {
        field: name.to_string(),
        field_type,
        display_name: None,
        title_language: None,
        title_role: None,
        external_fields: Vec::new(),
        enum_options: Vec::new(),
        enum_role: None,
        status_values: None,
        date_role: None,
        season_language: None,
        external_ref: None,
        external_types: Vec::new(),
        relation_type: None,
        rating_max: None,
    }
}

fn date(name: &str, role: DateRole) -> FieldConfig {
    FieldConfig {
        date_role: Some(role),
        ..field(name, FieldType::Date)
    }
}

fn status() -> FieldConfig {
    FieldConfig {
        enum_role: Some(EnumRole::Status),
        status_values: Some(StatusValues {
            planning: vec!["Plan".to_string()],
            ongoing: vec!["Watching".to_string()],
            paused: Vec::new(),
            completed: vec!["Done".to_string()],
            dropped: vec!["Dropped".to_string()],
        }),
        ..field("state", FieldType::Enum)
    }
}

fn entity_type(id: &str, label: &str, fields: Vec<FieldConfig>) -> EntityTypeConfig {
    EntityTypeConfig {
        id: id.to_string(),
        label: label.to_string(),
        icon: None,
        path: label.to_string(),
        external_priority: Vec::new(),
        filename: None,
        body_sections: Vec::new(),
        log: None,
        fields,
    }
}

// Field names are deliberately unlike their roles (`kickoff`, `wrapped`,
// `premiere`, `stars`, `on`): the review must key off `dateRole`/`FieldType`,
// never off what a field is called.
fn config() -> KizunaConfig {
    let mut show = entity_type(
        "show",
        "Show",
        vec![
            field("name", FieldType::Title),
            status(),
            date("kickoff", DateRole::Started),
            date("wrapped", DateRole::Completed),
            date("premiere", DateRole::Planning),
            FieldConfig {
                rating_max: Some(10.0),
                ..field("stars", FieldType::Rating)
            },
        ],
    );
    show.body_sections = vec![BodySection {
        heading: "Episodes".to_string(),
        kind: BodySectionKind::Episodes,
        external_fields: Vec::new(),
        tracking: None,
    }];
    let concert = entity_type(
        "concert",
        "Concert",
        vec![
            field("name", FieldType::Title),
            status(),
            date("on", DateRole::Event),
        ],
    );
    KizunaConfig {
        vault_root: "/virtual-vault".to_string(),
        taxonomy_root: "Taxonomy".to_string(),
        asset_root: None,
        content_writable: None,
        daily_notes: Some(DailyNotesConfig {
            paths: vec!["Journal".to_string()],
            date_format: None,
            template: None,
            log: None,
        }),
        tags: Some(TagsConfig {
            field: Some("tags".to_string()),
        }),
        aliases: None,
        types: vec![show, concert],
    }
}

async fn library() -> Library {
    let vfs = Arc::new(InMemoryVfs::new());
    vfs.insert_dir("Taxonomy/Show");
    // Started last year, finished in February after a two-episode day.
    vfs.insert_file(
        "Taxonomy/Show/A.md",
        "---\nname: A\nstate: Done\nkickoff: 2025-11-20\nwrapped: 2026-02-10\npremiere: 1998-04-03\nstars: 9\ntags: [mecha, classic]\n---\n\n## Episodes\n\n- [x] 1 · One ✅ 2026-02-09\n- [x] 2 · Two ✅ 2026-02-09\n- [x] 3 · Three ✅ 2026-02-10\n",
    );
    // Started and finished on the same day; released this year.
    vfs.insert_file(
        "Taxonomy/Show/B.md",
        "---\nname: B\nstate: Done\nkickoff: 2026-03-01\nwrapped: 2026-03-01\npremiere: 2026-01-05\nstars: 7\ntags: [mecha]\n---\n",
    );
    // Started, still going.
    vfs.insert_file(
        "Taxonomy/Show/C.md",
        "---\nname: C\nstate: Watching\nkickoff: 2026-03-02\nstars: 5\ntags: [slice]\n---\n",
    );
    // Finished sometime in spring — counts for April, but on no particular day.
    vfs.insert_file(
        "Taxonomy/Show/D.md",
        "---\nname: D\nstate: Done\nwrapped: 2026 Spring\nstars: 8\n---\n",
    );
    // Both "finishes" are after today: time travel, not activity.
    vfs.insert_file(
        "Taxonomy/Show/Future.md",
        "---\nname: Future\nstate: Done\nwrapped: 2026-12-25\n---\n",
    );
    vfs.insert_file(
        "Taxonomy/Show/Later.md",
        "---\nname: Later\nstate: Done\nwrapped: 2027-01-01\n---\n",
    );
    // Last year's finish.
    vfs.insert_file(
        "Taxonomy/Show/Old.md",
        "---\nname: Old\nstate: Done\nwrapped: 2025-06-01\n---\n",
    );
    vfs.insert_dir("Taxonomy/Concert");
    vfs.insert_file(
        "Taxonomy/Concert/Live.md",
        "---\nname: Live\nstate: Done\non: 2026-03-02\n---\n",
    );
    // Still "planned" after the date passed: missed, not attended.
    vfs.insert_file(
        "Taxonomy/Concert/Missed.md",
        "---\nname: Missed\nstate: Plan\non: 2026-05-01\n---\n",
    );
    vfs.insert_dir("Journal");
    vfs.insert_file(
        "Journal/2026-03-02.md",
        "- [[C]] then [[Live]], and [[C]] again\n",
    );
    vfs.insert_file("Journal/2026-03-03.md", "- more [[C]]\n");
    vfs.insert_file("Journal/2025-12-31.md", "- remembering [[Old]]\n");
    read_library(config(), vfs).await.unwrap()
}

fn titles<'a>(items: impl IntoIterator<Item = &'a EntitySummary>) -> Vec<&'a str> {
    items.into_iter().map(|item| item.title.as_str()).collect()
}

#[tokio::test]
async fn totals_count_each_kind_from_schema_roles() {
    let review = build_year_in_review(&library().await, Some(2026), TODAY);

    assert_eq!(review.year, 2026);
    assert_eq!(review.through.as_deref(), Some(TODAY));
    // 1998/2027 are a release date and a future finish, neither is activity.
    assert_eq!(review.available_years, [2026, 2025]);
    assert_eq!(
        review.totals,
        YearInReviewTotals {
            touched: 5,      // A, B, C, D, Live
            completed: 3,    // A, B, D
            started: 2,      // B, C (A started last year)
            events: 1,       // Live (Missed was missed)
            episodes: 3,     // A's three ✅ dates
            journal_days: 2, // 03-02, 03-03
            active_days: 5,  // D's spring finish names no day
        }
    );
    assert_eq!(
        review.previous_totals,
        Some(YearInReviewTotals {
            touched: 2,
            completed: 1,
            started: 1,
            events: 0,
            episodes: 0,
            journal_days: 1,
            active_days: 3,
        })
    );
}

#[tokio::test]
async fn months_days_and_rhythm() {
    let review = build_year_in_review(&library().await, Some(2026), TODAY);

    assert_eq!(review.months.len(), 12);
    let feb = review.months[1];
    assert_eq!((feb.completed, feb.episodes), (1, 3));
    let mar = review.months[2];
    assert_eq!(
        (mar.completed, mar.started, mar.events, mar.journal),
        (1, 2, 1, 3)
    );
    assert_eq!(review.months[3].completed, 1); // D, "2026 Spring"

    let days: Vec<(&str, usize)> = review
        .days
        .iter()
        .map(|day| (day.date.as_str(), day.count))
        .collect();
    assert_eq!(
        days,
        [
            ("2026-02-09", 1),
            ("2026-02-10", 1),
            ("2026-03-01", 1),
            ("2026-03-02", 2), // C and Live, however many ways each was touched
            ("2026-03-03", 1),
        ]
    );
    // Mon 02-09 + Mon 03-02 (×2); Tue 02-10 + Tue 03-03; Sun 03-01.
    assert_eq!(review.weekdays, [3, 2, 0, 0, 0, 0, 1]);

    let streak = review.longest_streak.unwrap();
    assert_eq!(
        (streak.days, streak.start.as_str(), streak.end.as_str()),
        (3, "2026-03-01", "2026-03-03")
    );
    let busiest = review.busiest_day.unwrap();
    assert_eq!((busiest.date.as_str(), busiest.count), ("2026-03-02", 2));
    assert_eq!(titles(&busiest.entities), ["C", "Live"]);
}

#[tokio::test]
async fn completions_ratings_and_rankings() {
    let review = build_year_in_review(&library().await, Some(2026), TODAY);

    // Chronological, the month-only finish after the dated ones.
    assert_eq!(
        titles(review.completed.iter().map(|item| &item.entity)),
        ["A", "B", "Live", "D"]
    );
    assert_eq!(review.completed[0].date.as_deref(), Some("2026-02-10"));
    assert_eq!(review.completed[2].date.as_deref(), Some("2026-03-02"));
    assert_eq!(review.completed[3].date, None);
    assert_eq!(review.completed[3].month, Some(4));
    // Live was attended (Missed wasn't); the rest are finishes.
    assert_eq!(
        review
            .completed
            .iter()
            .map(|item| item.attended)
            .collect::<Vec<_>>(),
        [false, false, true, false]
    );
    assert_eq!(
        review.completed[0].rating.as_ref().unwrap().value,
        Some(9.0)
    );

    assert_eq!(
        titles(review.top_rated.iter().map(|item| &item.entity)),
        ["A", "D", "B", "C"]
    );
    let average = review.rating_average.unwrap();
    assert_eq!(
        (average.value, average.max, average.count),
        (7.25, Some(10.0), 4)
    );

    assert_eq!(
        review
            .most_mentioned
            .iter()
            .map(|item| (item.entity.title.as_str(), item.count))
            .collect::<Vec<_>>(),
        [("C", 2), ("Live", 1)]
    );
    assert_eq!(
        titles(review.most_episodes.iter().map(|item| &item.entity)),
        ["A"]
    );
    let binge = review.biggest_binge.unwrap();
    assert_eq!(
        (
            binge.entity.title.as_str(),
            binge.date.as_str(),
            binge.count
        ),
        ("A", "2026-02-09", 2)
    );
}

#[tokio::test]
async fn a_finish_outranks_the_event_date_of_the_same_entity() {
    let mut config = config();
    config.types[1]
        .fields
        .push(date("wrapped", DateRole::Completed));
    let vfs = Arc::new(InMemoryVfs::new());
    vfs.insert_dir("Taxonomy/Concert");
    vfs.insert_file(
        "Taxonomy/Concert/Tour.md",
        "---\nname: Tour\nstate: Done\nwrapped: 2026-03-01\non: 2026-06-01\n---\n",
    );
    let library = read_library(config, vfs).await.unwrap();
    let review = build_year_in_review(&library, Some(2026), TODAY);

    assert_eq!(review.completed.len(), 1);
    assert!(!review.completed[0].attended);
    assert_eq!(review.completed[0].date.as_deref(), Some("2026-03-01"));
}

#[tokio::test]
async fn journeys_outcomes_releases_and_tags() {
    let review = build_year_in_review(&library().await, Some(2026), TODAY);

    let longest = review.longest_journey.unwrap();
    assert_eq!(
        (
            longest.entity.title.as_str(),
            longest.started.as_str(),
            longest.days
        ),
        ("A", "2025-11-20", 82)
    );
    let quickest = review.quickest_finish.unwrap();
    assert_eq!((quickest.entity.title.as_str(), quickest.days), ("B", 0));

    assert_eq!(review.started_outcomes.completed, 1); // B
    assert_eq!(review.started_outcomes.ongoing, 1); // C

    let decades: Vec<(i32, usize)> = review
        .release_decades
        .iter()
        .map(|item| (item.decade, item.count))
        .collect();
    assert_eq!(decades, [(1990, 1), (2020, 1)]);
    assert_eq!(review.new_releases, 1);
    let oldest = review.oldest_release.unwrap();
    assert_eq!((oldest.entity.title.as_str(), oldest.year), ("A", 1998));

    let tags: Vec<(&str, usize)> = review
        .top_tags
        .iter()
        .map(|tag| (tag.name.as_str(), tag.count))
        .collect();
    assert_eq!(tags, [("mecha", 2), ("classic", 1), ("slice", 1)]);

    let types: Vec<(&str, usize, usize)> = review
        .by_type
        .iter()
        .map(|item| (item.id.as_str(), item.touched, item.completed))
        .collect();
    assert_eq!(types, [("show", 4, 3), ("concert", 1, 0)]);
}

#[tokio::test]
async fn an_empty_year_still_answers() {
    let review = build_year_in_review(&library().await, Some(2019), TODAY);
    assert_eq!(review.totals, YearInReviewTotals::default());
    assert_eq!(review.previous_totals, None);
    assert_eq!(review.through, None);
    assert!(review.days.is_empty() && review.completed.is_empty());
    assert!(review.longest_streak.is_none() && review.busiest_day.is_none());
    assert_eq!(review.available_years, [2026, 2025]);
}

#[test]
fn default_year_looks_back_only_early_in_the_year() {
    let available: BTreeSet<i32> = [2025, 2026].into();
    let day = |value: &str| parse_day(value).unwrap();
    assert_eq!(default_year(day("2026-01-15"), &available), 2025);
    assert_eq!(default_year(day("2026-02-28"), &available), 2025);
    assert_eq!(default_year(day("2026-03-01"), &available), 2026);
    assert_eq!(default_year(day("2026-12-18"), &available), 2026);
    // Nothing last year to look back on.
    assert_eq!(default_year(day("2026-01-15"), &[2026].into()), 2026);
}
