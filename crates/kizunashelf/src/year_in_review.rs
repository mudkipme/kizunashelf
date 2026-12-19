//! Year in Review: one calendar year of the library, retold — what was finished,
//! started, attended, watched and written about, plus the highlights hiding in
//! those dates. Pure domain computation over a [`Library`], no HTTP and no file
//! reads: every input is already resident (summaries, cached episode dates, and
//! the daily-note links in the relation graph), so the handler can memoize it.
//!
//! Everything is derived from the schema, never from field names:
//!
//! - a `completed`/`started` `dateRole` date is a finish/start on that date;
//! - an `event`-role date is an *attended* event once it has passed, unless the
//!   status says it never happened (`planning` or `dropped`);
//! - a `planning`-role date is the entity's release date — it never counts as
//!   activity, but dates the entity for the "release decades" view;
//! - an episode's completion (`✅`) date is one episode watched on that date;
//! - a daily note linking an entity is a journal mention on the note's date;
//! - ratings come from `rating` fields and are only compared on one shared scale.
//!
//! A date after `today` hasn't happened, so it is ignored everywhere. Values that
//! only name a month, season or year count toward that year's totals (and the
//! month when they name one) but never toward a specific day.

use crate::contract::{
    CanonicalStatusCounts, YearInReviewBinge, YearInReviewBusiestDay, YearInReviewCompletion,
    YearInReviewDay, YearInReviewDecade, YearInReviewEntityCount, YearInReviewJourney,
    YearInReviewMonth, YearInReviewRated, YearInReviewRatingAverage, YearInReviewRelease,
    YearInReviewResponse, YearInReviewStreak, YearInReviewTotals, YearInReviewTypeStat,
};
use crate::dates::{parse_entity_date, parse_exact_date, today_local_date, ParsedEntityDate};
use crate::library::{compare_string, parse_daily_note_source_id, DAILY_NOTE_RELATION_FIELD};
use crate::relations::Count;
use crate::types::{
    CanonicalStatus, DateRole, EntityRating, EntitySummary, EpisodeDateRole, FieldType, Library,
};
use chrono::{Datelike, NaiveDate};
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The most completions (and attended events) listed in one review. `totals.completed` stays exact.
pub const COMPLETED_LIMIT: usize = 1000;
/// Length of the ranked lists (top rated, most mentioned, most episodes).
const RANKED_LIMIT: usize = 10;
const BUSIEST_DAY_ENTITY_LIMIT: usize = 8;
const TAG_LIMIT: usize = 12;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Kind {
    Completed,
    Started,
    Event,
    Episode,
    Journal,
}

impl Kind {
    /// Whether this kind is *doing* something with the entity, as opposed to
    /// writing about it. Ratings, tags and release decades are judged over the
    /// entities you engaged with, so re-reading an old favourite's name in a
    /// journal doesn't make it part of this year's taste.
    fn is_engagement(self) -> bool {
        !matches!(self, Kind::Journal)
    }
}

/// One dated thing that happened to one entity.
#[derive(Clone, Debug)]
struct Activity {
    /// Index into `library.records`.
    record: usize,
    kind: Kind,
    year: i32,
    month: Option<u32>,
    /// Set only for day-precise values.
    date: Option<NaiveDate>,
}

/// Every activity across all years, plus each entity's earliest release year.
struct Collected {
    activities: Vec<Activity>,
    release_years: HashMap<usize, i32>,
}

/// Builds the review for `year`, or for [`default_year`] when `None`. `today` is
/// the client's local date (`YYYY-MM-DD`); an unparseable value falls back to
/// the host's.
pub fn build_year_in_review(
    library: &Library,
    year: Option<i32>,
    today: &str,
) -> YearInReviewResponse {
    let today = parse_day(today).unwrap_or_else(today_local_date);
    let collected = collect(library, today);
    let available: BTreeSet<i32> = collected.activities.iter().map(|a| a.year).collect();
    let year = year.unwrap_or_else(|| default_year(today, &available));

    let current: Vec<&Activity> = collected
        .activities
        .iter()
        .filter(|activity| activity.year == year)
        .collect();
    let previous: Vec<&Activity> = collected
        .activities
        .iter()
        .filter(|activity| activity.year == year - 1)
        .collect();

    let summary = |index: usize| library.records[index].summary.clone();
    let engaged: BTreeSet<usize> = current
        .iter()
        .filter(|activity| activity.kind.is_engagement())
        .map(|activity| activity.record)
        .collect();

    let days = active_days(&current);
    let (top_rated, rating_average) = rated(library, &engaged);
    let (longest_journey, quickest_finish) = journeys(library, &collected.activities, year);
    let (release_decades, new_releases, oldest_release) =
        releases(library, &engaged, &collected.release_years, year);

    YearInReviewResponse {
        generated_at: library.generated_at.clone(),
        year,
        available_years: available.into_iter().rev().collect(),
        through: (year == today.year()).then(|| format_day(today)),
        totals: totals(&current),
        previous_totals: (!previous.is_empty()).then(|| totals(&previous)),
        months: months(&current),
        weekdays: weekdays(&days),
        longest_streak: longest_streak(&days),
        busiest_day: busiest_day(library, &days),
        days: days
            .iter()
            .map(|(date, records)| YearInReviewDay {
                date: format_day(*date),
                count: records.len(),
            })
            .collect(),
        by_type: by_type(library, &current),
        completed: completions(library, &current),
        top_rated,
        rating_average,
        most_mentioned: ranked_counts(library, &current, Kind::Journal),
        most_episodes: ranked_counts(library, &current, Kind::Episode),
        biggest_binge: biggest_binge(&current).map(|(record, date, count)| YearInReviewBinge {
            entity: summary(record),
            date: format_day(date),
            count,
        }),
        longest_journey,
        quickest_finish,
        started_outcomes: started_outcomes(library, &current),
        release_decades,
        new_releases,
        oldest_release,
        top_tags: top_tags(library, &engaged),
    }
}

/// The year a review opens on when the client doesn't pick one. January and
/// February still belong to the year that just ended — that's when people look
/// back — so they show the previous year if it has anything in it; from March
/// on, the running year (as "so far") takes over.
pub fn default_year(today: NaiveDate, available: &BTreeSet<i32>) -> i32 {
    let current = today.year();
    if today.month() <= 2 && available.contains(&(current - 1)) {
        current - 1
    } else {
        current
    }
}

fn collect(library: &Library, today: NaiveDate) -> Collected {
    let mut activities = Vec::new();
    let mut release_years: HashMap<usize, i32> = HashMap::new();
    let mut index_by_id: HashMap<&str, usize> = HashMap::new();

    for (index, record) in library.records.iter().enumerate() {
        let entity = &record.summary;
        index_by_id.insert(entity.id.as_str(), index);
        let roles = date_roles(library, &entity.entity_type);
        let status = entity.status.as_ref().and_then(|status| status.canonical);
        // A type can declare several fields with the same role (a first and a
        // re-watch completion); one value per (kind, date) is enough.
        let mut seen = HashSet::new();
        for value in &entity.dates {
            let Some(role) = roles.get(value.field.as_str()).copied() else {
                continue;
            };
            let Some(parsed) = parse_entity_date(Some(&value.value)) else {
                continue;
            };
            if role == DateRole::Planning {
                release_years
                    .entry(index)
                    .and_modify(|year| *year = (*year).min(parsed.year))
                    .or_insert(parsed.year);
                continue;
            }
            let date = parse_exact_date(Some(&value.value)).and_then(|date| parse_day(&date));
            if !has_happened(&parsed, date, today) {
                continue;
            }
            let kind = match role {
                DateRole::Started => Kind::Started,
                DateRole::Completed => Kind::Completed,
                // A past event the status says you never went to (still planned,
                // or dropped) was missed, not attended.
                DateRole::Event
                    if matches!(
                        status,
                        Some(CanonicalStatus::Planning | CanonicalStatus::Dropped)
                    ) =>
                {
                    continue
                }
                DateRole::Event => Kind::Event,
                DateRole::Planning => continue,
            };
            let month = date.map(|date| date.month()).or(parsed.month);
            if !seen.insert((kind, parsed.year, month, date)) {
                continue;
            }
            activities.push(Activity {
                record: index,
                kind,
                year: parsed.year,
                month,
                date,
            });
        }
        for episode in &record.episode_dates {
            if episode.role != EpisodeDateRole::Completed {
                continue;
            }
            let Some(date) = parse_day(&episode.date).filter(|date| *date <= today) else {
                continue;
            };
            activities.push(day_activity(index, Kind::Episode, date));
        }
    }

    // Daily-note mentions are already resolved in the relation graph, labelled
    // with the note's date — no note needs to be read again. One mention per
    // entity per day, however many times the note links it.
    let mut mentioned = HashSet::new();
    for relation in &library.relations {
        if relation.field != DAILY_NOTE_RELATION_FIELD {
            continue;
        }
        let Some(record) = relation
            .target_id
            .as_deref()
            .and_then(|id| index_by_id.get(id).copied())
        else {
            continue;
        };
        let Some(date) = parse_daily_note_source_id(&relation.source_id)
            .and_then(|(label, _)| parse_day(label))
            .filter(|date| *date <= today)
        else {
            continue;
        };
        if mentioned.insert((record, date)) {
            activities.push(day_activity(record, Kind::Journal, date));
        }
    }

    Collected {
        activities,
        release_years,
    }
}

fn day_activity(record: usize, kind: Kind, date: NaiveDate) -> Activity {
    Activity {
        record,
        kind,
        year: date.year(),
        month: Some(date.month()),
        date: Some(date),
    }
}

/// The `dateRole` of each of a type's date/season fields.
fn date_roles<'a>(library: &'a Library, type_id: &str) -> HashMap<&'a str, DateRole> {
    library
        .config
        .type_config(type_id)
        .map(|type_config| {
            type_config
                .fields
                .iter()
                .filter(|field| matches!(field.field_type, FieldType::Date | FieldType::Season))
                .filter_map(|field| field.date_role.map(|role| (field.field.as_str(), role)))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a date is today or earlier. A partial value has happened once its
/// month (or, with no month, its year) has begun.
fn has_happened(parsed: &ParsedEntityDate, date: Option<NaiveDate>, today: NaiveDate) -> bool {
    if let Some(date) = date {
        return date <= today;
    }
    match parsed.year.cmp(&today.year()) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => parsed.month.is_none_or(|month| month <= today.month()),
    }
}

fn parse_day(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.get(..10)?, "%Y-%m-%d").ok()
}

fn format_day(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn distinct(activities: &[&Activity], kind: Kind) -> usize {
    activities
        .iter()
        .filter(|activity| activity.kind == kind)
        .map(|activity| activity.record)
        .collect::<HashSet<_>>()
        .len()
}

fn totals(activities: &[&Activity]) -> YearInReviewTotals {
    YearInReviewTotals {
        touched: activities
            .iter()
            .map(|activity| activity.record)
            .collect::<HashSet<_>>()
            .len(),
        completed: distinct(activities, Kind::Completed),
        started: distinct(activities, Kind::Started),
        events: distinct(activities, Kind::Event),
        episodes: activities
            .iter()
            .filter(|activity| activity.kind == Kind::Episode)
            .count(),
        journal_days: activities
            .iter()
            .filter(|activity| activity.kind == Kind::Journal)
            .filter_map(|activity| activity.date)
            .collect::<HashSet<_>>()
            .len(),
        active_days: activities
            .iter()
            .filter_map(|activity| activity.date)
            .collect::<HashSet<_>>()
            .len(),
    }
}

fn months(activities: &[&Activity]) -> Vec<YearInReviewMonth> {
    let mut rows = [YearInReviewMonth::default(); 12];
    // Finishes/starts/events count entities per month; episodes and journal
    // mentions count themselves (they're already one per episode / entity-day).
    let mut seen = HashSet::new();
    for activity in activities {
        let Some(index) = activity
            .month
            .filter(|month| (1..=12).contains(month))
            .map(|month| (month - 1) as usize)
        else {
            continue;
        };
        let row = &mut rows[index];
        match activity.kind {
            Kind::Episode => row.episodes += 1,
            Kind::Journal => row.journal += 1,
            kind => {
                if !seen.insert((kind, index, activity.record)) {
                    continue;
                }
                match kind {
                    Kind::Completed => row.completed += 1,
                    Kind::Started => row.started += 1,
                    _ => row.events += 1,
                }
            }
        }
    }
    rows.to_vec()
}

/// Day-precise activity: each active day and the distinct entities touched on it.
fn active_days(activities: &[&Activity]) -> BTreeMap<NaiveDate, BTreeSet<usize>> {
    let mut days: BTreeMap<NaiveDate, BTreeSet<usize>> = BTreeMap::new();
    for activity in activities {
        if let Some(date) = activity.date {
            days.entry(date).or_default().insert(activity.record);
        }
    }
    days
}

fn weekdays(days: &BTreeMap<NaiveDate, BTreeSet<usize>>) -> Vec<usize> {
    let mut counts = vec![0; 7];
    for (date, records) in days {
        counts[date.weekday().num_days_from_monday() as usize] += records.len();
    }
    counts
}

fn longest_streak(days: &BTreeMap<NaiveDate, BTreeSet<usize>>) -> Option<YearInReviewStreak> {
    let mut best: Option<(NaiveDate, NaiveDate)> = None;
    let mut run: Option<(NaiveDate, NaiveDate)> = None;
    for date in days.keys().copied() {
        run = match run {
            Some((start, end)) if end.succ_opt() == Some(date) => Some((start, date)),
            _ => Some((date, date)),
        };
        let (start, end) = run.expect("just set");
        // Strictly longer, so the earliest of equally long streaks wins.
        if best.is_none_or(|(best_start, best_end)| end - start > best_end - best_start) {
            best = Some((start, end));
        }
    }
    best.map(|(start, end)| YearInReviewStreak {
        days: ((end - start).num_days() + 1) as usize,
        start: format_day(start),
        end: format_day(end),
    })
}

fn busiest_day(
    library: &Library,
    days: &BTreeMap<NaiveDate, BTreeSet<usize>>,
) -> Option<YearInReviewBusiestDay> {
    // `max_by_key` keeps the last maximum; iterate newest-first so the earliest
    // of the busiest days is the one that wins.
    let (date, records) = days.iter().rev().max_by_key(|(_, records)| records.len())?;
    let mut entities: Vec<EntitySummary> = records
        .iter()
        .map(|index| library.records[*index].summary.clone())
        .collect();
    entities.sort_by(|a, b| compare_string(&a.title, &b.title));
    entities.truncate(BUSIEST_DAY_ENTITY_LIMIT);
    Some(YearInReviewBusiestDay {
        date: format_day(*date),
        count: records.len(),
        entities,
    })
}

fn by_type(library: &Library, activities: &[&Activity]) -> Vec<YearInReviewTypeStat> {
    library
        .config
        .types
        .iter()
        .filter_map(|type_config| {
            let scoped: Vec<&Activity> = activities
                .iter()
                .copied()
                .filter(|activity| {
                    library.records[activity.record].summary.entity_type == type_config.id
                })
                .collect();
            let totals = totals(&scoped);
            (totals.touched > 0).then(|| YearInReviewTypeStat {
                id: type_config.id.clone(),
                label: type_config.label.clone(),
                icon: type_config.icon.clone(),
                touched: totals.touched,
                completed: totals.completed,
                started: totals.started,
                events: totals.events,
                episodes: totals.episodes,
            })
        })
        .collect()
}

/// The entity's first rating that carries a value.
fn first_rating(entity: &EntitySummary) -> Option<&EntityRating> {
    entity.ratings.iter().find(|rating| rating.value.is_some())
}

/// Everything finished this year, plus the events attended: having been there is
/// how an event gets finished, and its type may have no `completed`-role date.
fn completions(library: &Library, activities: &[&Activity]) -> Vec<YearInReviewCompletion> {
    // An entity finished twice in a year is listed once, at its last finish; its
    // event date only stands in when it has no finish.
    let mut latest: HashMap<usize, &Activity> = HashMap::new();
    for activity in activities
        .iter()
        .filter(|activity| matches!(activity.kind, Kind::Completed | Kind::Event))
    {
        latest
            .entry(activity.record)
            .and_modify(|current| {
                if completion_key(activity) > completion_key(current) {
                    *current = activity;
                }
            })
            .or_insert(activity);
    }
    let mut rows: Vec<&Activity> = latest.into_values().collect();
    // Chronological; a value with no month sorts after the dated ones.
    rows.sort_by(|a, b| {
        let key = |activity: &Activity| (activity.month.unwrap_or(13), activity.date);
        key(a).cmp(&key(b)).then_with(|| {
            compare_string(
                &library.records[a.record].summary.title,
                &library.records[b.record].summary.title,
            )
        })
    });
    rows.into_iter()
        .take(COMPLETED_LIMIT)
        .map(|activity| {
            let entity = &library.records[activity.record].summary;
            YearInReviewCompletion {
                entity: entity.clone(),
                attended: activity.kind == Kind::Event,
                date: activity.date.map(format_day),
                month: activity.month,
                rating: first_rating(entity).cloned(),
            }
        })
        .collect()
}

fn completion_key(activity: &Activity) -> (bool, Option<u32>, Option<NaiveDate>) {
    (
        activity.kind == Kind::Completed,
        activity.month,
        activity.date,
    )
}

/// The top-rated engaged entities and their mean rating. Scores are never
/// rescaled or compared across scales (a missing `ratingMax` is never inferred
/// — see [`crate::ratings`]): the scale most of this year's ratings use is the
/// one that ranks, and ratings on any other scale sit this out.
fn rated(
    library: &Library,
    engaged: &BTreeSet<usize>,
) -> (Vec<YearInReviewRated>, Option<YearInReviewRatingAverage>) {
    let ratings: Vec<(usize, &EntityRating)> = engaged
        .iter()
        .filter_map(|index| first_rating(&library.records[*index].summary).map(|r| (*index, r)))
        .collect();
    let mut scales: HashMap<Option<u64>, usize> = HashMap::new();
    for (_, rating) in &ratings {
        *scales.entry(rating.max.map(f64::to_bits)).or_default() += 1;
    }
    // Most-used scale; on a tie, the finer (larger) one, so the choice is stable.
    let Some(scale) = scales
        .into_iter()
        .max_by(|(a_scale, a_count), (b_scale, b_count)| {
            a_count.cmp(b_count).then_with(|| {
                let max = |bits: &Option<u64>| bits.map(f64::from_bits).unwrap_or(f64::MIN);
                max(a_scale).total_cmp(&max(b_scale))
            })
        })
        .map(|(scale, _)| scale)
    else {
        return (Vec::new(), None);
    };
    let mut on_scale: Vec<(usize, &EntityRating, f64)> = ratings
        .into_iter()
        .filter(|(_, rating)| rating.max.map(f64::to_bits) == scale)
        .filter_map(|(index, rating)| rating.value.map(|value| (index, rating, value)))
        .collect();
    let count = on_scale.len();
    let average = (count > 0).then(|| YearInReviewRatingAverage {
        value: on_scale.iter().map(|(_, _, value)| value).sum::<f64>() / count as f64,
        max: scale.map(f64::from_bits),
        count,
    });
    on_scale.sort_by(|(a_index, _, a), (b_index, _, b)| {
        b.total_cmp(a).then_with(|| {
            compare_string(
                &library.records[*a_index].summary.title,
                &library.records[*b_index].summary.title,
            )
        })
    });
    let top = on_scale
        .into_iter()
        .take(RANKED_LIMIT)
        .map(|(index, rating, _)| YearInReviewRated {
            entity: library.records[index].summary.clone(),
            rating: rating.clone(),
        })
        .collect();
    (top, average)
}

/// Entities ranked by how many activities of `kind` they had this year.
fn ranked_counts(
    library: &Library,
    activities: &[&Activity],
    kind: Kind,
) -> Vec<YearInReviewEntityCount> {
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for activity in activities.iter().filter(|activity| activity.kind == kind) {
        *counts.entry(activity.record).or_default() += 1;
    }
    let mut rows: Vec<(usize, usize)> = counts.into_iter().collect();
    rows.sort_by(|(a_index, a), (b_index, b)| {
        b.cmp(a).then_with(|| {
            compare_string(
                &library.records[*a_index].summary.title,
                &library.records[*b_index].summary.title,
            )
        })
    });
    rows.into_iter()
        .take(RANKED_LIMIT)
        .map(|(index, count)| YearInReviewEntityCount {
            entity: library.records[index].summary.clone(),
            count,
        })
        .collect()
}

/// The most episodes of one entity finished on a single day — at least two, or
/// it isn't a binge. The earliest wins a tie.
fn biggest_binge(activities: &[&Activity]) -> Option<(usize, NaiveDate, usize)> {
    let mut counts: HashMap<(usize, NaiveDate), usize> = HashMap::new();
    for activity in activities
        .iter()
        .filter(|activity| activity.kind == Kind::Episode)
    {
        if let Some(date) = activity.date {
            *counts.entry((activity.record, date)).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .max_by_key(|((record, date), count)| (*count, Reverse(*date), Reverse(*record)))
        .map(|((record, date), count)| (record, date, count))
}

/// Start-to-finish spans for the entities finished in `year` on a known day
/// with a known start: the longest, and — when there are at least two — the
/// quickest. The start may lie in an earlier year; that's what makes a long
/// journey. Each span runs from the latest start on or before the finish.
fn journeys(
    library: &Library,
    activities: &[Activity],
    year: i32,
) -> (Option<YearInReviewJourney>, Option<YearInReviewJourney>) {
    let mut starts: HashMap<usize, Vec<NaiveDate>> = HashMap::new();
    let mut finishes: HashMap<usize, NaiveDate> = HashMap::new();
    for activity in activities {
        let Some(date) = activity.date else {
            continue;
        };
        match activity.kind {
            Kind::Started => starts.entry(activity.record).or_default().push(date),
            Kind::Completed if activity.year == year => {
                let finish = finishes.entry(activity.record).or_insert(date);
                *finish = (*finish).max(date);
            }
            _ => {}
        }
    }
    let mut spans: Vec<(usize, NaiveDate, NaiveDate)> = finishes
        .into_iter()
        .filter_map(|(record, finish)| {
            let start = starts
                .get(&record)?
                .iter()
                .copied()
                .filter(|start| *start <= finish)
                .max()?;
            Some((record, start, finish))
        })
        .collect();
    let title = |record: usize| library.records[record].summary.title.as_str();
    spans.sort_by(|(a, a_start, a_end), (b, b_start, b_end)| {
        (*b_end - *b_start)
            .cmp(&(*a_end - *a_start))
            .then_with(|| compare_string(title(*a), title(*b)))
    });
    let journey = |(record, start, finish): (usize, NaiveDate, NaiveDate)| YearInReviewJourney {
        entity: library.records[record].summary.clone(),
        started: format_day(start),
        completed: format_day(finish),
        days: (finish - start).num_days(),
    };
    let longest = spans.first().copied().map(journey);
    // The shortest span; on a tie, the alphabetically first title (the sort put
    // equal spans in title order, so that's the first of the trailing run).
    let quickest = (spans.len() >= 2)
        .then(|| {
            let (_, start, end) = *spans.last()?;
            spans
                .iter()
                .copied()
                .find(|(_, other_start, other_end)| *other_end - *other_start == end - start)
        })
        .flatten()
        .map(journey);
    (longest, quickest)
}

/// How the entities started this year stand today.
fn started_outcomes(library: &Library, activities: &[&Activity]) -> CanonicalStatusCounts {
    let started: HashSet<usize> = activities
        .iter()
        .filter(|activity| activity.kind == Kind::Started)
        .map(|activity| activity.record)
        .collect();
    let mut counts = CanonicalStatusCounts::default();
    for index in started {
        match library.records[index]
            .summary
            .status
            .as_ref()
            .and_then(|status| status.canonical)
        {
            Some(CanonicalStatus::Planning) => counts.planning += 1,
            Some(CanonicalStatus::Ongoing) => counts.ongoing += 1,
            Some(CanonicalStatus::Paused) => counts.paused += 1,
            Some(CanonicalStatus::Completed) => counts.completed += 1,
            Some(CanonicalStatus::Dropped) => counts.dropped += 1,
            None => {}
        }
    }
    counts
}

/// Engaged entities by release decade, how many were released this very year,
/// and the oldest one. A release date after the review year (a planned sequel,
/// a schedule) says nothing about what was released, so it's left out.
fn releases(
    library: &Library,
    engaged: &BTreeSet<usize>,
    release_years: &HashMap<usize, i32>,
    year: i32,
) -> (Vec<YearInReviewDecade>, usize, Option<YearInReviewRelease>) {
    let released: Vec<(usize, i32)> = engaged
        .iter()
        .filter_map(|index| release_years.get(index).map(|release| (*index, *release)))
        .filter(|(_, release)| *release <= year)
        .collect();
    let mut decades: BTreeMap<i32, usize> = BTreeMap::new();
    for (_, release) in &released {
        *decades.entry(release.div_euclid(10) * 10).or_default() += 1;
    }
    let new_releases = released
        .iter()
        .filter(|(_, release)| *release == year)
        .count();
    let oldest = released
        .iter()
        .min_by(|(a_index, a), (b_index, b)| {
            a.cmp(b).then_with(|| {
                compare_string(
                    &library.records[*a_index].summary.title,
                    &library.records[*b_index].summary.title,
                )
            })
        })
        .map(|(index, release)| YearInReviewRelease {
            entity: library.records[*index].summary.clone(),
            year: *release,
        });
    (
        decades
            .into_iter()
            .map(|(decade, count)| YearInReviewDecade { decade, count })
            .collect(),
        new_releases,
        oldest,
    )
}

fn top_tags(library: &Library, engaged: &BTreeSet<usize>) -> Vec<Count> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for index in engaged {
        let tags: HashSet<&str> = library.records[*index]
            .summary
            .tags
            .iter()
            .map(String::as_str)
            .collect();
        for tag in tags {
            *counts.entry(tag).or_default() += 1;
        }
    }
    let mut rows: Vec<Count> = counts
        .into_iter()
        .map(|(name, count)| Count {
            name: name.to_string(),
            count,
        })
        .collect();
    rows.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| compare_string(&a.name, &b.name))
    });
    rows.truncate(TAG_LIMIT);
    rows
}

#[cfg(test)]
mod tests;
