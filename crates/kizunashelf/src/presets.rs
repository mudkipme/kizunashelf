//! Built-in **type presets** — the "add a built-in type" registry that powers
//! onboarding and the vault-settings type picker.
//!
//! This replaces the old whole-vault starter templates entirely. A preset is one
//! fully-wired
//! [`EntityTypeConfig`] — external refs, field/body mappings, status roles,
//! progress — plus a little picker metadata. The registry here is the single
//! source of truth for every frontend (web onboarding, the web/desktop/iOS type
//! picker); each reaches it through `GET /api/type-presets` and
//! `POST /api/type-presets/resolve`.
//!
//! Two things are deliberately *not* baked into a preset's config, because they
//! depend on the user's choices at add-time and are applied by
//! [`resolve_presets`]:
//!
//! - **Language.** Presets are language-neutral, and the request's single
//!   `language` choice drives two derivations at resolve time. Its bare primary
//!   subtag is stamped onto title fields and `seasonLanguage`. And
//!   it picks the language of all seeded *text* — type labels, folder names,
//!   field display names, status values, shelf titles, descriptions — which
//!   ships in the registry in every language the presets are written in
//!   ([`L`]). A language the presets aren't written in still stamps its titles
//!   but gets English text (`ko`: Korean titles, English labels). Presets are
//!   the deliberate exception to "server strings are English": they seed user
//!   data a user will read in their vault forever, so the text must arrive in
//!   their language. Stored language *keys* are unaffected — a `zh-Hant`
//!   choice stamps bare `zh` and picks Traditional glyphs for the text.
//! - **Relations.** A preset carries its relation fields, but a relation only
//!   *binds* when its target type is present (existing or co-selected).
//!   Otherwise a provider-wired relation falls back to a plain text-list field
//!   with the same wiring — the provider names are still captured, just as text
//!   instead of links — and an unwired relation is dropped.
//!
//! External-field wiring is **literal**: each preset spells out its
//! `(provider, provider field)` pairs at the declaration — there is no shared
//! role table to cross-reference, and deliberately no cleverness; what you read
//! is what gets seeded. A registry-integrity test validates every referenced
//! provider id *and* mapped field id against the provider catalog that backs
//! `/api/external/providers`, so a preset can never silently drift from the
//! providers it references.

use crate::contract::{
    ExternalProviderCatalogItem, ResolveTypePresetsRequest, ResolveTypePresetsResponse,
    SmartCompareOp, SmartDurationUnit, SmartFilterConjunction, SmartFilterGroup, SmartFilterRule,
    SmartFilterRuleKind, SmartFilterSubgroup, SmartRelativeDate, TypePresetBackfill,
    TypePresetCategory, TypePresetCategoryInfo, TypePresetCollision, TypePresetProvider,
    TypePresetSummary, TypePresetsResponse,
};
use crate::languages::primary_language;
use crate::types::{
    BodySection, BodySectionKind, CanonicalStatus, DateRole, EntityTypeConfig, EnumRole,
    EpisodeTracking, ExternalFieldMapping, FieldConfig, FieldType, SeasonLanguage, SortDirection,
    StatusValues, TitleRole, TypeLogConfig,
};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

// --- Public API ----------------------------------------------------------------

/// The full preset catalog for the picker: per-preset metadata plus the category
/// list in display order, with all display text in the language `language`
/// prefers (English fallback). The concrete configs are produced by
/// [`resolve_presets`].
///
/// `catalog` is the external-provider catalog (the API layer passes
/// `provider_catalog_items()`); presets use it for provider labels and to drop
/// wiring for providers that don't exist.
pub fn type_presets_response(
    language: Option<&str>,
    catalog: &[ExternalProviderCatalogItem],
) -> TypePresetsResponse {
    let ctx = BuildCtx::new(language, catalog);
    let presets = built_presets(&ctx);
    TypePresetsResponse {
        presets: presets.iter().map(|preset| preset.summary(&ctx)).collect(),
        categories: category_infos(ctx.locale),
    }
}

/// Materialize the selected presets into concrete types, merged against the
/// caller's current schema. Pure and stateless — onboarding passes an empty
/// `current_types`, the settings editor passes its in-progress types, and both
/// get the same relation wiring, back-fill proposals, and collision handling.
pub fn resolve_presets(
    request: &ResolveTypePresetsRequest,
    catalog: &[ExternalProviderCatalogItem],
) -> ResolveTypePresetsResponse {
    let ctx = BuildCtx::new(request.language.as_deref(), catalog);
    let all = built_presets(&ctx);

    // The presets the user picked, in request order, de-duplicated, unknown ids
    // ignored. Keep the original preset id alongside the built config.
    let mut seen_ids = HashSet::new();
    let selected: Vec<&Preset> = request
        .preset_ids
        .iter()
        .filter(|id| seen_ids.insert(id.as_str()))
        .filter_map(|id| all.iter().find(|preset| preset.config.id == *id))
        .collect();

    // Names already taken by the current schema (case-insensitive for paths).
    let mut taken_ids: HashSet<String> =
        request.current_types.iter().map(|t| t.id.clone()).collect();
    let mut taken_paths: HashSet<String> = request
        .current_types
        .iter()
        .map(|t| t.path.to_lowercase())
        .collect();

    // 1. Assign a (possibly suffixed) id/path to each selected preset, recording
    //    the original→assigned id map so co-selected relations can be repointed.
    let mut collisions = Vec::new();
    let mut assigned_id_of: Vec<(String, String)> = Vec::new(); // (original id, assigned id)
    let mut plan: Vec<(&Preset, String, String)> = Vec::new(); // (preset, id, path)
    for preset in &selected {
        let original_id = preset.config.id.clone();
        let original_path = preset.config.path.clone();
        let id = unique_key(&original_id, &taken_ids, |base, n| format!("{base}-{n}"));
        let path = unique_key(&original_path, &taken_paths, |base, n| {
            format!("{base} {n}")
        });
        taken_ids.insert(id.clone());
        taken_paths.insert(path.to_lowercase());
        if id != original_id || path != original_path {
            collisions.push(TypePresetCollision {
                preset_id: original_id.clone(),
                requested_id: original_id.clone(),
                assigned_id: id.clone(),
                requested_path: original_path.clone(),
                assigned_path: path.clone(),
            });
        }
        assigned_id_of.push((original_id, id.clone()));
        plan.push((preset, id, path));
    }
    let assigned = |original: &str| -> Option<&str> {
        assigned_id_of
            .iter()
            .find(|(orig, _)| orig == original)
            .map(|(_, id)| id.as_str())
    };
    // A relation target resolves if it points at an existing type, or at a preset
    // being added in this same batch (then repoint to that preset's assigned id).
    let existing_ids: HashSet<&str> = request
        .current_types
        .iter()
        .map(|t| t.id.as_str())
        .collect();

    // 2. Build the new types: set the assigned id/path, stamp language, and keep
    //    only relation fields whose target is present (existing or co-selected).
    let mut types = Vec::new();
    for (preset, id, path) in &plan {
        let mut config = preset.config.clone();
        config.id = id.clone();
        config.path = path.clone();
        config.fields.retain_mut(|field| {
            if field.field_type != FieldType::Relation {
                return true;
            }
            let Some(target) = field.relation_type.as_deref() else {
                return true;
            };
            if existing_ids.contains(target) {
                // Tie-break: an *existing* type with the target id wins over a
                // co-selected preset (which would be suffixed past it) — linking
                // into what the vault already has is what "add anime to a vault
                // with franchises" means. The co-selected copy is still added,
                // under its suffixed id, just not linked from here.
                return true;
            }
            if let Some(assigned_id) = assigned(target) {
                field.relation_type = Some(assigned_id.to_string()); // co-selected
                return true;
            }
            // Target absent. A provider-wired relation falls back to a plain
            // text list — the providers still supply names worth capturing
            // (album artists, podcast hosts), just as text instead of links.
            // An unwired relation is dropped: nothing would ever fill it.
            if field.external_fields.is_empty() {
                return false;
            }
            field.field_type = FieldType::TextList;
            field.relation_type = None;
            true
        });
        types.push(config);
    }

    // 3. Back-fills: an *existing* type whose id matches a preset gains a link to a
    //    newly added type when its origin preset declares that relation and the
    //    live copy is missing the field. Recompute from the registry each time, so
    //    no provenance needs to be stored. Two accepted trade-offs of that: a type
    //    that was *suffixed* at add time (`anime-2`) no longer matches its origin
    //    preset and never receives proposals, and "already has the field" is
    //    checked by field name alone.
    let mut backfills = Vec::new();
    for current in &request.current_types {
        let Some(origin) = all.iter().find(|preset| preset.config.id == current.id) else {
            continue;
        };
        for field in &origin.config.fields {
            if field.field_type != FieldType::Relation {
                continue;
            }
            let Some(target) = field.relation_type.as_deref() else {
                continue;
            };
            // Only targets added in *this* batch, repointed to their assigned id.
            let Some(assigned_id) = assigned(target) else {
                continue;
            };
            if current.fields.iter().any(|f| f.field == field.field) {
                continue; // the live type already has this relation field
            }
            let mut backfill_field = field.clone();
            backfill_field.relation_type = Some(assigned_id.to_string());
            let target_preset = all.iter().find(|preset| preset.config.id == target);
            backfills.push(TypePresetBackfill {
                type_id: current.id.clone(),
                type_label: current.label.clone(),
                preset_id: target.to_string(),
                preset_label: target_preset
                    .map(|preset| preset.config.label.clone())
                    .unwrap_or_else(|| target.to_string()),
                field: backfill_field,
            });
        }
    }

    ResolveTypePresetsResponse {
        types,
        backfills,
        collisions,
    }
}

/// Copy a configured type, including all metadata wiring and body sections.
/// Only its identity changes. Self-relations follow the new identity; relations
/// to other types retain their targets. Existing types and files are untouched.
pub fn duplicate_entity_type(
    request: &crate::contract::DuplicateEntityTypeRequest,
) -> Result<EntityTypeConfig, String> {
    let mut sources = request
        .current_types
        .iter()
        .filter(|config| config.id == request.source_type_id);
    let source = sources
        .next()
        .ok_or("The source entity type no longer exists.")?;
    if sources.next().is_some() {
        return Err("The source entity type ID is ambiguous.".to_string());
    }
    if source.id.trim().is_empty() {
        return Err("The source entity type must have an ID.".to_string());
    }
    let path = duplicate_type_path(&source.path)?;
    let ids = request.current_types.iter().map(|t| t.id.clone()).collect();
    let labels = request
        .current_types
        .iter()
        .map(|t| t.label.clone())
        .collect();
    let paths = request
        .current_types
        .iter()
        .map(|t| duplicate_type_path(&t.path))
        .collect::<Result<Vec<_>, _>>()?;
    let mut copy = source.clone();
    copy.id = match &request.new_id {
        Some(id) => id.trim().to_string(),
        None => unique_key(&source.id, &ids, |base, n| format!("{base}-{n}")),
    };
    if copy.id.is_empty() || copy.id.contains(['/', '\\']) {
        return Err("The new type ID must be non-empty and cannot contain a slash.".to_string());
    }
    if request
        .current_types
        .iter()
        .any(|t| t.id.to_lowercase() == copy.id.to_lowercase())
    {
        return Err("An entity type with this ID already exists.".to_string());
    }
    copy.label = match &request.new_label {
        Some(label) => label.trim().to_string(),
        None => unique_key(&source.label, &labels, |base, n| format!("{base} {n}")),
    };
    if copy.label.is_empty() {
        return Err("The new type must have a label.".to_string());
    }
    let paths: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
    if let Some(new_path) = &request.new_path {
        copy.path = duplicate_type_path(new_path)?;
    } else {
        let mut n = 2;
        loop {
            let candidate = format!("{path} {n}");
            if paths
                .iter()
                .all(|taken| !paths_overlap(taken, &candidate.to_lowercase()))
            {
                copy.path = candidate;
                break;
            }
            // An ancestor of the source also contains every suffixed sibling.
            if paths
                .iter()
                .any(|taken| path.to_lowercase().starts_with(&format!("{taken}/")))
            {
                return Err("The source folder is inside another entity type's folder. Choose separate folders before duplicating.".to_string());
            }
            n += 1;
        }
    }
    let lower = copy.path.to_lowercase();
    if paths.iter().any(|taken| paths_overlap(taken, &lower)) {
        return Err(
            "Choose a separate folder that does not overlap an existing entity type.".to_string(),
        );
    }
    for field in &mut copy.fields {
        if field.field_type == FieldType::Relation
            && field.relation_type.as_deref() == Some(source.id.as_str())
        {
            field.relation_type = Some(copy.id.clone());
        }
    }
    Ok(copy)
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a == b || b.starts_with(&format!("{a}/")) || a.starts_with(&format!("{b}/"))
}

fn duplicate_type_path(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.starts_with(['/', '\\']) {
        return Err("The type folder must be relative to the taxonomy root.".to_string());
    }
    let path = crate::vfs::normalize_relative(path)
        .map_err(|error| format!("Invalid entity type folder: {error}"))?;
    if path.is_empty() {
        return Err("The type must have a folder.".to_string());
    }
    Ok(path)
}

/// A proposed ordinary smart list, derived from the live schema's roles.
#[derive(Clone, Debug)]
pub struct SuggestedList {
    pub id: String,
    pub title: String,
    pub entity_type: String,
    pub criteria: Option<SmartFilterGroup>,
    pub sort: crate::contract::SmartSortSpec,
}

pub fn suggested_lists(
    types: &[EntityTypeConfig],
    language: Option<&str>,
    catalog: &[ExternalProviderCatalogItem],
) -> Vec<SuggestedList> {
    let ctx = BuildCtx::new(language, catalog);
    let presets = built_presets(&ctx);
    let fallback = l(
        "In progress: {label}",
        "進行中：{label}",
        "进行中：{label}",
        "進行中：{label}",
    );
    types
        .iter()
        .filter_map(|config| {
            let template = presets
                .iter()
                .find(|preset| preset.config.id == config.id)
                .and_then(|preset| preset.ongoing_shelf.as_deref())
                .unwrap_or(fallback.get(ctx.locale));
            upcoming_event_list_for(config, ctx.locale)
                .or_else(|| ongoing_list_for(config, Some(template)))
                .or_else(|| recent_list_for(config, ctx.locale))
        })
        .collect()
}

fn suggested_sort(field: Option<&str>, direction: SortDirection) -> crate::contract::SmartSortSpec {
    let property = field
        .map(|field| crate::smart_lists::SortProperty::Note(field.to_string()))
        .unwrap_or(crate::smart_lists::SortProperty::FileMtime);
    crate::contract::SmartSortSpec {
        property: crate::smart_lists::print_sort_property(&property),
        direction,
    }
}

// --- Seed text localization ------------------------------------------------------
//
// Presets seed *user data* — labels, folder names, status values a user reads in
// their vault forever — so unlike ordinary server strings the text must arrive in
// the user's language. The registry carries every string inline in the four
// languages the app ships (`en`/`ja`/`zh-Hans`/`zh-Hant`); translations live at
// each declaration, never in an id-keyed side table that could drift.

/// The languages the seed text is written in. Note this is about *text*, not
/// language keys: picking [`SeedLocale::ZhHant`] chooses Traditional glyphs for
/// labels while `titleLanguage` and every stored key stay bare `zh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeedLocale {
    En,
    Ja,
    ZhHans,
    ZhHant,
}

impl SeedLocale {
    /// From the user's raw language preference (`ja`, `zh-Hant`, `en-US`).
    /// Unlike title languages the script subtag matters here — it picks the
    /// glyph set of the seeded text — so this must see the raw preference, not
    /// the bare primary subtag. Preferences the seeds aren't written in fall
    /// back to English; absent means English (old clients that don't send a
    /// preference keep their previous behavior).
    fn from_preference(code: Option<&str>) -> Self {
        let Some(code) = code else {
            return SeedLocale::En;
        };
        match primary_language(code).as_str() {
            "ja" => SeedLocale::Ja,
            "zh" => {
                let lower = code.to_ascii_lowercase();
                let traditional = lower
                    .split(['-', '_'])
                    .any(|part| matches!(part, "hant" | "tw" | "hk" | "mo"));
                if traditional {
                    SeedLocale::ZhHant
                } else {
                    SeedLocale::ZhHans
                }
            }
            _ => SeedLocale::En,
        }
    }
}

/// One piece of seed text in every supported language.
#[derive(Clone, Copy)]
struct L {
    en: &'static str,
    ja: &'static str,
    hans: &'static str,
    hant: &'static str,
}

/// Shorthand constructor so registry entries read as one line per string:
/// `l("Anime", "アニメ", "动画", "動畫")`.
const fn l(en: &'static str, ja: &'static str, hans: &'static str, hant: &'static str) -> L {
    L { en, ja, hans, hant }
}

impl L {
    fn get(self, locale: SeedLocale) -> &'static str {
        match locale {
            SeedLocale::En => self.en,
            SeedLocale::Ja => self.ja,
            SeedLocale::ZhHans => self.hans,
            SeedLocale::ZhHant => self.hant,
        }
    }
}

// --- The registry --------------------------------------------------------------

struct Preset {
    category: TypePresetCategory,
    description: String,
    ongoing_shelf: Option<String>,
    config: EntityTypeConfig,
}

impl Preset {
    fn summary(&self, ctx: &BuildCtx<'_>) -> TypePresetSummary {
        // Picker chips come straight from the config's provider priority — the
        // single list that wires the type — so the chips can't disagree with it.
        let providers = self
            .config
            .external_priority
            .iter()
            .filter_map(|id| {
                ctx.catalog
                    .iter()
                    .find(|item| item.id == *id)
                    .map(|item| TypePresetProvider {
                        id: item.id.clone(),
                        label: item.label.clone(),
                    })
            })
            .collect();
        let mut relation_targets = Vec::new();
        for field in &self.config.fields {
            if field.field_type == FieldType::Relation {
                if let Some(target) = &field.relation_type {
                    if !relation_targets.contains(target) {
                        relation_targets.push(target.clone());
                    }
                }
            }
        }
        TypePresetSummary {
            id: self.config.id.clone(),
            category: self.category,
            icon: self.config.icon.clone().unwrap_or_default(),
            label: self.config.label.clone(),
            description: self.description.clone(),
            providers,
            relation_targets,
        }
    }
}

fn category_infos(locale: SeedLocale) -> Vec<TypePresetCategoryInfo> {
    use TypePresetCategory::*;
    [
        (Watch, l("Watch", "観る", "看", "看")),
        (Play, l("Play", "遊ぶ", "玩", "玩")),
        (Read, l("Read", "読む", "读", "讀")),
        (Listen, l("Listen", "聴く", "听", "聽")),
        (
            People,
            l(
                "People & connections",
                "人・つながり",
                "人物与关联",
                "人物與關聯",
            ),
        ),
        (Life, l("Life", "ライフ", "生活", "生活")),
    ]
    .into_iter()
    .map(|(id, label)| TypePresetCategoryInfo {
        id,
        label: label.get(locale).to_string(),
    })
    .collect()
}

// --- Embedded preset catalog ---------------------------------------------------

#[derive(Deserialize)]
struct PresetCatalog {
    statuses: BTreeMap<String, StatusVocabSpec>,
    lists: BTreeMap<String, ListSpec>,
    presets: Vec<TypeSpec>,
}

#[derive(Deserialize)]
struct LocalizedText([String; 4]);

impl LocalizedText {
    fn get(&self, locale: SeedLocale) -> &str {
        match locale {
            SeedLocale::En => &self.0[0],
            SeedLocale::Ja => &self.0[1],
            SeedLocale::ZhHans => &self.0[2],
            SeedLocale::ZhHant => &self.0[3],
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ByLang<T> {
    Same(T),
    Split {
        #[serde(default)]
        zh: Option<T>,
        #[serde(default)]
        ja: Option<T>,
        other: T,
    },
}

impl<T: Default> Default for ByLang<T> {
    fn default() -> Self {
        Self::Same(T::default())
    }
}

impl<T> ByLang<T> {
    fn pick(&self, lang: &str) -> &T {
        match self {
            Self::Same(v) => v,
            Self::Split { zh, ja, other } => match lang {
                "zh" => zh.as_ref().unwrap_or(other),
                "ja" => ja.as_ref().unwrap_or(other),
                _ => other,
            },
        }
    }

    fn canonical(&self) -> &T {
        match self {
            Self::Same(v) => v,
            Self::Split { zh, other, .. } => zh.as_ref().unwrap_or(other),
        }
    }
}

#[derive(Deserialize)]
struct StatusVocabSpec {
    options: Vec<(CanonicalStatus, LocalizedText)>,
    #[serde(default)]
    ongoing_shelf: Option<LocalizedText>,
}

#[derive(Deserialize)]
struct ListSpec {
    heading: LocalizedText,
    tracking: EpisodeTracking,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PrimaryDate {
    #[default]
    None,
    Season,
    ReleaseDate,
    EventDate,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExtraKind {
    Text,
    TextList,
    Date,
    Number,
}

impl ExtraKind {
    fn field_type(self) -> FieldType {
        match self {
            Self::Text => FieldType::Text,
            Self::TextList => FieldType::TextList,
            Self::Date => FieldType::Date,
            Self::Number => FieldType::Number,
        }
    }
}

#[derive(Deserialize)]
struct ExtraSpec {
    kind: ExtraKind,
    field: String,
    label: LocalizedText,
    #[serde(default)]
    sources: Vec<String>,
}

#[derive(Deserialize)]
struct RelationSpec {
    field: String,
    label: LocalizedText,
    target: String,
    #[serde(default)]
    sources: ByLang<Vec<String>>,
}

#[derive(Deserialize)]
struct TypeSpec {
    id: String,
    category: TypePresetCategory,
    label: LocalizedText,
    icon: String,
    path: LocalizedText,
    description: LocalizedText,
    #[serde(default)]
    providers: ByLang<Vec<String>>,
    #[serde(default)]
    external_types: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    title_sources: ByLang<Vec<String>>,
    #[serde(default)]
    original_title: ByLang<Vec<String>>,
    #[serde(default)]
    summary_sources: ByLang<Vec<String>>,
    #[serde(default)]
    date_sources: ByLang<Vec<String>>,
    #[serde(default)]
    statuses: Option<String>,
    #[serde(default)]
    name_based: bool,
    #[serde(default)]
    primary_date: PrimaryDate,
    #[serde(default)]
    started_date: bool,
    #[serde(default)]
    completed_date: bool,
    #[serde(default)]
    list: Option<String>,
    #[serde(default)]
    extras: Vec<ExtraSpec>,
    #[serde(default)]
    relations: Vec<RelationSpec>,
    #[serde(default)]
    log_hashtag: Option<LocalizedText>,
}

fn preset_catalog() -> &'static PresetCatalog {
    static CATALOG: OnceLock<PresetCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_yaml::from_str(include_str!("presets.yaml")).expect("valid embedded presets.yaml")
    })
}

const RECENT_SHELF: L = l(
    "Recent {label}",
    "最近の{label}",
    "最近的{label}",
    "最近的{label}",
);
const UPCOMING_SHELF: L = l(
    "Upcoming {label}",
    "今後の{label}",
    "即将到来的{label}",
    "即將到來的{label}",
);

fn built_presets(ctx: &BuildCtx<'_>) -> Vec<Preset> {
    let catalog = preset_catalog();
    catalog
        .presets
        .iter()
        .map(|spec| {
            let vocab = spec.statuses.as_deref().map(|key| &catalog.statuses[key]);
            Preset {
                category: spec.category,
                description: spec.description.get(ctx.locale).to_string(),
                ongoing_shelf: vocab
                    .and_then(|v| v.ongoing_shelf.as_ref())
                    .map(|t| t.get(ctx.locale).to_string()),
                config: build_type(ctx, catalog, spec, vocab),
            }
        })
        .collect()
}

// --- The builder ---------------------------------------------------------------

struct BuildCtx<'a> {
    catalog: &'a [ExternalProviderCatalogItem],
    lang: String,
    locale: SeedLocale,
}

impl<'a> BuildCtx<'a> {
    fn new(language: Option<&str>, catalog: &'a [ExternalProviderCatalogItem]) -> Self {
        let lang = language
            .map(primary_language)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "en".to_string());
        Self {
            catalog,
            lang,
            locale: SeedLocale::from_preference(language),
        }
    }

    fn season_language(&self) -> SeasonLanguage {
        match self.lang.as_str() {
            "zh" => SeasonLanguage::Zh,
            "ja" => SeasonLanguage::Ja,
            _ => SeasonLanguage::En,
        }
    }

    fn text(&self, value: L) -> &'static str {
        value.get(self.locale)
    }
}

fn build_type(
    ctx: &BuildCtx<'_>,
    catalog: &PresetCatalog,
    spec: &TypeSpec,
    vocab: Option<&StatusVocabSpec>,
) -> EntityTypeConfig {
    let providers = spec.providers.pick(&ctx.lang);
    let mut fields = vec![field("id", FieldType::Id, "ID")];

    let mut title = field(
        "title",
        FieldType::Title,
        ctx.text(l("Title", "タイトル", "标题", "標題")),
    );
    if !spec.name_based {
        title.title_language = Some(ctx.lang.clone());
    } else {
        title.title_role = Some(TitleRole::Original);
    }
    title.external_fields = source_mappings(spec.title_sources.pick(&ctx.lang));
    fields.push(title);

    let orig_sources = spec.original_title.pick(&ctx.lang);
    if !orig_sources.is_empty() {
        let mut original = field(
            "title_original",
            FieldType::Title,
            ctx.text(l("Title (original)", "原題", "原名", "原名")),
        );
        original.title_role = Some(TitleRole::Original);
        original.external_fields = source_mappings(orig_sources);
        fields.push(original);
    }

    let mut cover = field(
        "cover_url",
        FieldType::Image,
        ctx.text(l("Cover", "カバー", "封面", "封面")),
    );
    cover.external_fields = spec
        .providers
        .canonical()
        .iter()
        .filter(|p| providers.contains(p))
        .map(|p| ExternalFieldMapping {
            source: p.clone(),
            field: "cover_url".to_string(),
        })
        .collect();
    fields.push(cover);

    if let Some(vocab) = vocab {
        fields.push(status_field(vocab, ctx.locale));
    }

    if !spec.name_based {
        fields.push(field(
            "rating",
            FieldType::Rating,
            ctx.text(l("Rating", "評価", "评分", "評分")),
        ));
    }

    for extra in &spec.extras {
        let mut f = field(
            &extra.field,
            extra.kind.field_type(),
            extra.label.get(ctx.locale),
        );
        f.external_fields = source_mappings(&extra.sources);
        fields.push(f);
    }

    let date_sources = spec.date_sources.pick(&ctx.lang);
    match spec.primary_date {
        PrimaryDate::None => {}
        PrimaryDate::Season => {
            let mut season = field(
                "season",
                FieldType::Season,
                ctx.text(l("Season", "放送時期", "季度", "季度")),
            );
            season.date_role = Some(DateRole::Planning);
            season.season_language = Some(ctx.season_language());
            season.external_fields = source_mappings(date_sources);
            fields.push(season);
        }
        PrimaryDate::ReleaseDate => {
            let mut release = field(
                "release_date",
                FieldType::Date,
                ctx.text(l("Release date", "リリース日", "发行日期", "發行日期")),
            );
            release.date_role = Some(DateRole::Planning);
            release.external_fields = source_mappings(date_sources);
            fields.push(release);
        }
        PrimaryDate::EventDate => {
            let mut date = field(
                "date",
                FieldType::Date,
                ctx.text(l("Date", "開催日", "日期", "日期")),
            );
            date.date_role = Some(DateRole::Event);
            date.external_fields = source_mappings(date_sources);
            fields.push(date);
        }
    }

    if spec.started_date {
        let mut started = field(
            "started_date",
            FieldType::Date,
            ctx.text(l("Started date", "開始日", "开始日期", "開始日期")),
        );
        started.date_role = Some(DateRole::Started);
        fields.push(started);
    }

    if spec.completed_date {
        let mut completed = field(
            "complete_date",
            FieldType::Date,
            ctx.text(l("Completed date", "完了日", "完成日期", "完成日期")),
        );
        completed.date_role = Some(DateRole::Completed);
        fields.push(completed);
    }

    for provider in providers {
        if let Some(item) = ctx.catalog.iter().find(|item| item.id == *provider) {
            let mut external = field(
                &format!("{provider}_url"),
                FieldType::ExternalRef,
                &item.label,
            );
            external.external_ref = Some(provider.clone());
            external.external_types = spec
                .external_types
                .get(provider)
                .cloned()
                .unwrap_or_else(|| item.default_external_types.clone());
            fields.push(external);
        }
    }

    for relation_spec in &spec.relations {
        let mut relation = field(
            &relation_spec.field,
            FieldType::Relation,
            relation_spec.label.get(ctx.locale),
        );
        relation.relation_type = Some(relation_spec.target.clone());
        relation.external_fields = source_mappings(relation_spec.sources.pick(&ctx.lang));
        fields.push(relation);
    }

    let mut body_sections = Vec::new();
    let summary_sources = spec.summary_sources.pick(&ctx.lang);
    if !summary_sources.is_empty() {
        body_sections.push(BodySection {
            heading: ctx.text(l("Summary", "概要", "简介", "簡介")).to_string(),
            kind: BodySectionKind::External,
            external_fields: source_mappings(summary_sources),
            tracking: None,
        });
    }
    if let Some(list_key) = spec.list.as_deref() {
        let list = &catalog.lists[list_key];
        body_sections.push(BodySection {
            heading: list.heading.get(ctx.locale).to_string(),
            kind: BodySectionKind::Episodes,
            external_fields: Vec::new(),
            tracking: Some(list.tracking),
        });
    }

    EntityTypeConfig {
        id: spec.id.clone(),
        label: spec.label.get(ctx.locale).to_string(),
        icon: Some(spec.icon.clone()),
        path: spec.path.get(ctx.locale).to_string(),
        external_priority: providers.clone(),
        filename: None,
        body_sections,
        log: spec.log_hashtag.as_ref().map(|tag| TypeLogConfig {
            section: None,
            line_format: Some(format!("- {{title}} {{note}} #{}", tag.get(ctx.locale))),
        }),
        fields,
    }
}

fn status_field(vocab: &StatusVocabSpec, locale: SeedLocale) -> FieldConfig {
    let mut f = field(
        "status",
        FieldType::Enum,
        l("Status", "ステータス", "状态", "狀態").get(locale),
    );
    f.enum_options = vocab
        .options
        .iter()
        .map(|(_, label)| label.get(locale).to_string())
        .collect();
    f.enum_role = Some(EnumRole::Status);
    let mut values = StatusValues::default();
    for (canonical, label) in &vocab.options {
        let bucket = match canonical {
            CanonicalStatus::Planning => &mut values.planning,
            CanonicalStatus::Ongoing => &mut values.ongoing,
            CanonicalStatus::Paused => &mut values.paused,
            CanonicalStatus::Completed => &mut values.completed,
            CanonicalStatus::Dropped => &mut values.dropped,
        };
        bucket.push(label.get(locale).to_string());
    }
    f.status_values = Some(values);
    f
}

/// The default upcoming shelf for a type with an event date and a status role
/// that maps at least one planning value. Events are sorted soonest-first and
/// exclude past dates, so the initial Home highlights what is actually ahead.
fn upcoming_event_list_for(config: &EntityTypeConfig, locale: SeedLocale) -> Option<SuggestedList> {
    let event = config
        .fields
        .iter()
        .find(|field| field.date_role == Some(DateRole::Event))?;
    let status = config
        .fields
        .iter()
        .find(|field| field.enum_role == Some(EnumRole::Status))?;
    let planning = status
        .status_values
        .as_ref()
        .map(|values| values.planning.as_slice())
        .unwrap_or_default();
    planning.first()?;

    let date_rule = SmartFilterRule {
        kind: SmartFilterRuleKind::Compare,
        field: Some(event.field.clone()),
        op: Some(SmartCompareOp::Gte),
        relative: Some(SmartRelativeDate {
            amount: 0,
            unit: SmartDurationUnit::Days,
            future: false,
        }),
        ..Default::default()
    };
    let criteria = status_criteria(&status.field, planning, vec![date_rule]);
    Some(SuggestedList {
        id: format!("upcoming-{}", config.id),
        title: UPCOMING_SHELF.get(locale).replace("{label}", &config.label),
        entity_type: config.id.clone(),
        criteria: Some(criteria),
        sort: suggested_sort(Some(&event.field), SortDirection::Asc),
    })
}

/// The default "in progress" suggested smart list ("Watching Anime", "Playing Games")
/// for a type whose status **role** maps at least one ongoing value. The
/// *criteria* — field name and matched values — derive entirely from the role's
/// `statusValues` mapping, never from field or option names. Only the shelf
/// *title* comes from `shelf_template` (the status vocabulary's per-language
/// pattern), because natural titles can't be composed from a label across
/// languages. Types with no ongoing status (events: planned/attended) get no
/// such shelf.
fn ongoing_list_for(
    config: &EntityTypeConfig,
    shelf_template: Option<&str>,
) -> Option<SuggestedList> {
    let template = shelf_template?;
    let status = config
        .fields
        .iter()
        .find(|field| field.enum_role == Some(EnumRole::Status))?;
    let ongoing = status
        .status_values
        .as_ref()
        .map(|values| values.ongoing.as_slice())
        .unwrap_or_default();
    ongoing.first()?;
    let criteria = status_criteria(&status.field, ongoing, Vec::new());
    // Newest release first when the type has a planning date (season, release
    // date); otherwise the most recently touched file leads.
    let sort = config
        .fields
        .iter()
        .find(|field| field.date_role == Some(DateRole::Planning))
        .map(|field| field.field.as_str());
    Some(SuggestedList {
        id: format!("ongoing-{}", config.id),
        title: template.replace("{label}", &config.label),
        entity_type: config.id.clone(),
        criteria: Some(criteria),
        sort: suggested_sort(sort, SortDirection::Desc),
    })
}

/// Criteria matching `values` on a status field, in the canonical shapes the
/// settings editor produces: one equality rule (followed by `extra_rules`) when
/// a single value maps to the bucket, or an "any of" subgroup alongside
/// `extra_rules` when several do.
fn status_criteria(
    status_field: &str,
    values: &[String],
    extra_rules: Vec<SmartFilterRule>,
) -> SmartFilterGroup {
    let rule = |value: &String| SmartFilterRule {
        kind: SmartFilterRuleKind::Compare,
        field: Some(status_field.to_string()),
        op: Some(SmartCompareOp::Eq),
        value: Some(value.clone()),
        ..Default::default()
    };
    if let [value] = values {
        let mut rules = vec![rule(value)];
        rules.extend(extra_rules);
        SmartFilterGroup {
            conjunction: SmartFilterConjunction::All,
            rules,
            groups: Vec::new(),
        }
    } else {
        SmartFilterGroup {
            conjunction: SmartFilterConjunction::All,
            rules: extra_rules,
            groups: vec![SmartFilterSubgroup {
                conjunction: SmartFilterConjunction::Any,
                rules: values.iter().map(rule).collect(),
            }],
        }
    }
}

/// A default "Recent {label}" suggested smart list for a type — but **only** when the type
/// has a release/completion date to sort by. A chronological shelf is meaningless
/// for types with no such date (people, franchises) or whose only date is an
/// attendance date (events have their dedicated upcoming shelf), so those do not
/// fall back to a title-sorted "recent" shelf that isn't really recent.
fn recent_list_for(config: &EntityTypeConfig, locale: SeedLocale) -> Option<SuggestedList> {
    let date_field = config
        .fields
        .iter()
        .find(|field| field.date_role == Some(DateRole::Planning))
        .or_else(|| {
            config
                .fields
                .iter()
                .find(|field| field.date_role == Some(DateRole::Completed))
        })?;
    Some(SuggestedList {
        id: format!("recent-{}", config.id),
        title: RECENT_SHELF.get(locale).replace("{label}", &config.label),
        entity_type: config.id.clone(),
        criteria: None,
        sort: suggested_sort(Some(&date_field.field), SortDirection::Desc),
    })
}

// --- Field construction --------------------------------------------------------

fn field(name: &str, field_type: FieldType, display_name: &str) -> FieldConfig {
    FieldConfig {
        field: name.to_string(),
        field_type,
        display_name: Some(display_name.to_string()),
        rating_max: (field_type == FieldType::Rating).then_some(10.0),
        ..Default::default()
    }
}

fn unique_key(base: &str, taken: &HashSet<String>, suffix: impl Fn(&str, u32) -> String) -> String {
    let taken_lower: HashSet<String> = taken.iter().map(|k| k.to_lowercase()).collect();
    if !taken_lower.contains(&base.to_lowercase()) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = suffix(base, n);
        if !taken_lower.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

fn source_mappings(sources: &[String]) -> Vec<ExternalFieldMapping> {
    sources
        .iter()
        .map(|pair| {
            let (source, field) = pair
                .split_once(':')
                .expect("preset source mapping must be `provider:field`");
            ExternalFieldMapping {
                source: source.to_string(),
                field: field.to_string(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Presets are validated against the real provider registry, so the tests
    // (only) reach into the API layer for it. Local wrappers shadow the
    // glob-imported entry points so each test reads as before.
    fn catalog() -> Vec<ExternalProviderCatalogItem> {
        crate::api::provider_catalog_items()
    }

    fn type_presets_response(language: Option<&str>) -> TypePresetsResponse {
        super::type_presets_response(language, &catalog())
    }

    fn resolve_presets(request: &ResolveTypePresetsRequest) -> ResolveTypePresetsResponse {
        super::resolve_presets(request, &catalog())
    }

    fn suggested_lists(types: &[EntityTypeConfig], language: Option<&str>) -> Vec<SuggestedList> {
        super::suggested_lists(types, language, &catalog())
    }

    fn resolve(
        current: Vec<EntityTypeConfig>,
        ids: &[&str],
        language: Option<&str>,
    ) -> ResolveTypePresetsResponse {
        resolve_presets(&ResolveTypePresetsRequest {
            current_types: current,
            preset_ids: ids.iter().map(|s| s.to_string()).collect(),
            language: language.map(str::to_string),
        })
    }

    #[test]
    fn duplicate_preserves_custom_schema_and_repoints_only_self_relations() {
        let mut types = resolve(vec![], &["anime", "franchise"], Some("zh-Hant")).types;
        let source = &mut types[0];
        source.label = "Child’s collection".into();
        source.fields[0].display_name = Some("Custom name".into());
        let mut self_relation = source
            .fields
            .iter()
            .find(|f| f.field_type == FieldType::Relation)
            .unwrap()
            .clone();
        self_relation.field = "related_items".into();
        self_relation.relation_type = Some(source.id.clone());
        source.fields.push(self_relation);
        let before = serde_json::to_value(&types).unwrap();
        let copy = duplicate_entity_type(&crate::contract::DuplicateEntityTypeRequest {
            current_types: types.clone(),
            source_type_id: "anime".into(),
            new_id: None,
            new_label: None,
            new_path: None,
        })
        .unwrap();
        assert_eq!(copy.id, "anime-2");
        assert_eq!(copy.label, "Child’s collection 2");
        assert_eq!(copy.path, format!("{} 2", types[0].path));
        let mut expected = types[0].clone();
        expected.id = copy.id.clone();
        expected.label = copy.label.clone();
        expected.path = copy.path.clone();
        expected.fields.last_mut().unwrap().relation_type = Some(copy.id.clone());
        assert_eq!(
            serde_json::to_value(&copy).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        assert_eq!(serde_json::to_value(&types).unwrap(), before);
        assert_eq!(
            copy.fields
                .iter()
                .find(|f| f.field == "franchise")
                .unwrap()
                .relation_type
                .as_deref(),
            Some("franchise")
        );
    }

    #[test]
    fn duplicate_avoids_case_and_normalized_or_nested_folder_collisions() {
        let mut types = resolve(vec![], &["anime"], None).types;
        let mut occupied = types[0].clone();
        occupied.id = "ANIME-2".into();
        occupied.label = "Anime 2".into();
        occupied.path = "./ANIME 2/Child".into();
        types.push(occupied);
        let copy = duplicate_entity_type(&crate::contract::DuplicateEntityTypeRequest {
            current_types: types,
            source_type_id: "anime".into(),
            new_id: None,
            new_label: None,
            new_path: None,
        })
        .unwrap();
        assert_eq!(copy.id, "anime-3");
        assert_eq!(copy.label, "Anime 3");
        assert_eq!(copy.path, "Anime 3");
    }

    #[test]
    fn duplicate_validates_the_chosen_identity_and_repoints_self_relations() {
        let mut types = resolve(vec![], &["anime", "franchise"], None).types;
        let mut field = types[0]
            .fields
            .iter()
            .find(|f| f.field_type == FieldType::Relation)
            .unwrap()
            .clone();
        field.relation_type = Some("anime".into());
        types[0].fields.push(field);
        let mut request = crate::contract::DuplicateEntityTypeRequest {
            current_types: types,
            source_type_id: "anime".into(),
            new_id: Some("children_tv".into()),
            new_label: Some("Children’s TV".into()),
            new_path: Some("Children/TV".into()),
        };
        let copy = duplicate_entity_type(&request).unwrap();
        assert_eq!(copy.id, "children_tv");
        assert_eq!(copy.label, "Children’s TV");
        assert_eq!(copy.path, "Children/TV");
        assert_eq!(
            copy.fields.last().unwrap().relation_type.as_deref(),
            Some("children_tv")
        );
        request.new_id = Some("ANIME".into());
        assert!(duplicate_entity_type(&request)
            .unwrap_err()
            .contains("already exists"));
        request.new_id = Some("children_tv".into());
        for path in ["Anime", "Anime/Children", ".", "/absolute", "../outside"] {
            request.new_path = Some(path.into());
            assert!(duplicate_entity_type(&request).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn duplicate_rejects_missing_ambiguous_or_invalid_source() {
        let types = resolve(vec![], &["anime"], None).types;
        let mut request = crate::contract::DuplicateEntityTypeRequest {
            current_types: types.clone(),
            source_type_id: "missing".into(),
            new_id: None,
            new_label: None,
            new_path: None,
        };
        assert!(duplicate_entity_type(&request)
            .unwrap_err()
            .contains("no longer exists"));
        request.source_type_id = "anime".into();
        request.current_types.push(types[0].clone());
        assert!(duplicate_entity_type(&request)
            .unwrap_err()
            .contains("ambiguous"));
        request.current_types.pop();
        request.current_types[0].path = "../outside".into();
        assert!(duplicate_entity_type(&request).is_err());
        request.current_types[0].path = "Parent/Anime".into();
        let mut parent = types[0].clone();
        parent.id = "parent".into();
        parent.path = "Parent".into();
        request.current_types.push(parent);
        assert!(duplicate_entity_type(&request)
            .unwrap_err()
            .contains("inside another"));
    }

    fn find_field<'a>(type_config: &'a EntityTypeConfig, name: &str) -> Option<&'a FieldConfig> {
        type_config.fields.iter().find(|f| f.field == name)
    }

    fn find_type<'a>(result: &'a ResolveTypePresetsResponse, id: &str) -> &'a EntityTypeConfig {
        result
            .types
            .iter()
            .find(|type_config| type_config.id == id)
            .unwrap_or_else(|| panic!("missing resolved type {id}"))
    }

    fn assert_mapping(field: &FieldConfig, source: &str, source_field: &str) {
        assert!(
            field
                .external_fields
                .iter()
                .any(|mapping| mapping.source == source && mapping.field == source_field),
            "{}.{} should map from {source}.{source_field}",
            field.field,
            field
                .display_name
                .as_deref()
                .unwrap_or("unnamed preset field")
        );
    }

    fn mapping_pairs(field: &FieldConfig) -> Vec<(&str, &str)> {
        field
            .external_fields
            .iter()
            .map(|mapping| (mapping.source.as_str(), mapping.field.as_str()))
            .collect()
    }

    fn assert_external_types(config: &EntityTypeConfig, provider: &str, expected: &[&str]) {
        let field = find_field(config, &format!("{provider}_url"))
            .unwrap_or_else(|| panic!("{}.{} external ref missing", config.id, provider));
        assert_eq!(
            field.external_types,
            expected
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_preset_appears_in_the_catalog() {
        let response = type_presets_response(None);
        let ids: Vec<_> = response.presets.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"anime"));
        assert!(ids.contains(&"franchise"));
        assert_eq!(response.presets.len(), 13);
        // Every preset's category is one the response advertises.
        let categories: HashSet<_> = response.categories.iter().map(|c| c.id).collect();
        for preset in &response.presets {
            assert!(categories.contains(&preset.category));
        }
    }

    #[test]
    fn every_referenced_provider_is_in_the_catalog() {
        // The registry must not drift from the provider catalog: every provider a
        // preset wires (priority list, field mappings, external refs) resolves,
        // and the wiring actually produced a title and a cover mapping. Nothing
        // is silently filtered, so a typo'd or removed provider fails here.
        // Wiring varies per language, so every branch is validated.
        for language in [None, Some("zh"), Some("ja")] {
            validate_registry_against_catalog(language);
        }
    }

    fn validate_registry_against_catalog(language: Option<&str>) {
        let catalog = catalog();
        let ctx = BuildCtx::new(language, &catalog);
        let catalog_ids: HashSet<&str> = ctx.catalog.iter().map(|item| item.id.as_str()).collect();
        for preset in built_presets(&ctx) {
            let config = &preset.config;
            for provider in &config.external_priority {
                assert!(
                    catalog_ids.contains(provider.as_str()),
                    "{}: externalPriority provider {provider} not in the catalog",
                    config.id
                );
            }
            for field in &config.fields {
                for mapping in &field.external_fields {
                    // The mappings are literal per preset, so validate both
                    // halves of each pair: the provider exists, and the mapped
                    // field is one the provider actually declares mappable — a
                    // typo'd field id would otherwise seed a dead mapping.
                    let provider = ctx
                        .catalog
                        .iter()
                        .find(|item| item.id == mapping.source)
                        .unwrap_or_else(|| {
                            panic!(
                                "{}.{}: mapping source {} not in the catalog",
                                config.id, field.field, mapping.source
                            )
                        });
                    assert!(
                        provider
                            .fields
                            .iter()
                            .any(|option| option.field == mapping.field),
                        "{}.{}: {} declares no mappable field {:?}",
                        config.id,
                        field.field,
                        mapping.source,
                        mapping.field
                    );
                }
                if let Some(provider) = &field.external_ref {
                    let item = ctx
                        .catalog
                        .iter()
                        .find(|item| item.id == *provider)
                        .unwrap_or_else(|| {
                            panic!(
                                "{}.{}: externalRef {provider} not in the catalog",
                                config.id, field.field
                            )
                        });
                    // The type constraint is literal per preset too: every
                    // value must be one the provider actually offers.
                    for external_type in &field.external_types {
                        assert!(
                            item.types
                                .iter()
                                .any(|option| option.value == *external_type),
                            "{}.{}: {} declares no external type {:?}",
                            config.id,
                            field.field,
                            provider,
                            external_type
                        );
                    }
                }
            }
            if !config.external_priority.is_empty() {
                let title = find_field(config, "title").expect("title field");
                assert!(
                    !title.external_fields.is_empty(),
                    "{}: no provider maps a title",
                    config.id
                );
                let cover = find_field(config, "cover_url").expect("cover field");
                assert!(
                    !cover.external_fields.is_empty(),
                    "{}: no provider maps a cover",
                    config.id
                );
            }
        }
    }

    #[test]
    fn wiring_varies_with_the_language() {
        // Bangumi is zh/ja data: zh leads with it and maps `name_cn`; ja keeps
        // it but maps the Japanese `name`; every other language demotes it in
        // the search priority and drops it from the title (TMDB/MAL localize
        // per request instead). Its Chinese summaries are zh-only.
        let zh = resolve(vec![], &["anime"], Some("zh-Hant")).types.remove(0);
        assert_eq!(zh.external_priority[0], "bangumi");
        let title = find_field(&zh, "title").unwrap();
        assert_eq!(title.external_fields[0].source, "bangumi");
        assert_eq!(title.external_fields[0].field, "name_cn");
        assert!(zh
            .body_sections
            .iter()
            .any(|s| s.external_fields.iter().any(|m| m.source == "bangumi")));

        let ja = resolve(vec![], &["anime"], Some("ja")).types.remove(0);
        assert_eq!(ja.external_priority[0], "bangumi");
        let title = find_field(&ja, "title").unwrap();
        assert_eq!(title.external_fields[0].source, "bangumi");
        assert_eq!(title.external_fields[0].field, "name");

        let en = resolve(vec![], &["anime"], Some("en")).types.remove(0);
        assert_eq!(en.external_priority[0], "anilist");
        assert_eq!(
            en.external_priority.last().map(String::as_str),
            Some("bangumi")
        );
        let title = find_field(&en, "title").unwrap();
        assert!(title.external_fields.iter().all(|m| m.source != "bangumi"));
        // Bangumi still wires covers and the external-ref field for everyone.
        let cover = find_field(&en, "cover_url").unwrap();
        assert!(cover.external_fields.iter().any(|m| m.source == "bangumi"));
        assert!(find_field(&en, "bangumi_url").is_some());
        // NeoDB provides a language-independent fallback summary for Music.
        let music = resolve(vec![], &["music"], Some("en")).types.remove(0);
        assert!(music
            .body_sections
            .iter()
            .any(|s| s.kind == BodySectionKind::External
                && s.external_fields
                    .iter()
                    .any(|mapping| mapping.source == "neodb" && mapping.field == "description")));
        // Characters fall back to the Japanese original name, never Chinese.
        let character = resolve(vec![], &["character"], Some("ko")).types.remove(0);
        let title = find_field(&character, "title").unwrap();
        assert_eq!(title.external_fields[0].field, "name");
    }

    #[test]
    fn event_preset_wires_eventernote_and_neodb_for_zh() {
        let zh = resolve(vec![], &["event"], Some("zh-Hans")).types.remove(0);
        assert_eq!(
            zh.external_priority,
            vec!["neodb".to_string(), "eventernote".to_string()]
        );
        assert!(find_field(&zh, "neodb_url").is_some());
        assert_external_types(&zh, "eventernote", &["event"]);
        assert!(find_field(&zh, "title_original").is_some());
        let date = find_field(&zh, "date").expect("event date");
        assert_eq!(date.date_role, Some(DateRole::Event));
        assert_mapping(date, "neodb", "opening_date");
        assert_mapping(date, "eventernote", "date");
        let location = find_field(&zh, "location").expect("event location");
        assert_mapping(location, "eventernote", "place");

        for language in [None, Some("ja"), Some("en")] {
            let other = resolve(vec![], &["event"], language).types.remove(0);
            assert_eq!(
                other.external_priority,
                vec!["eventernote".to_string()],
                "{language:?} event preset should be backed by eventernote"
            );
            assert!(find_field(&other, "neodb_url").is_none());
            assert_external_types(&other, "eventernote", &["event"]);
            assert!(find_field(&other, "title_original").is_none());
            let date = find_field(&other, "date").expect("event date");
            assert_mapping(date, "eventernote", "date");
            let location = find_field(&other, "location").expect("event location");
            assert_mapping(location, "eventernote", "place");
            let performer = find_field(&other, "artist").expect("performer fallback");
            assert_eq!(performer.field_type, FieldType::TextList);
            assert_mapping(performer, "eventernote", "actors");
        }
    }

    #[test]
    fn every_media_preset_has_a_status_role() {
        // The bug the presets fix vs. the old templates: status-driven behavior
        // needs enumRole + statusValues on the status field.
        let catalog = catalog();
        let ctx = BuildCtx::new(None, &catalog);
        for preset in built_presets(&ctx) {
            let Some(status) = find_field(&preset.config, "status") else {
                continue; // people/hub types have no status
            };
            assert_eq!(
                status.enum_role,
                Some(EnumRole::Status),
                "{} status missing enumRole",
                preset.config.id
            );
            let values = status.status_values.as_ref().expect("status_values");
            assert!(
                !values.completed.is_empty(),
                "{} completed unmapped",
                preset.config.id
            );
        }
    }

    #[test]
    fn wired_relation_falls_back_to_a_text_list_when_target_absent() {
        // Music alone: no artist type, so the provider-wired artist relation
        // keeps its wiring as a plain text list instead of vanishing.
        let music = resolve(vec![], &["music"], None).types.remove(0);
        let artist = find_field(&music, "artist").expect("artist fallback");
        assert_eq!(artist.field_type, FieldType::TextList);
        assert!(artist.relation_type.is_none());
        assert_mapping(artist, "musicbrainz", "artists");

        let event = resolve(vec![], &["event"], Some("zh")).types.remove(0);
        let performer = find_field(&event, "artist").expect("performer fallback");
        assert_eq!(performer.field_type, FieldType::TextList);
        assert_mapping(performer, "neodb", "performers");
        assert_mapping(performer, "eventernote", "actors");

        let books = resolve(vec![], &["books"], None).types.remove(0);
        let series = find_field(&books, "franchise").expect("series fallback");
        assert_eq!(series.field_type, FieldType::TextList);
        assert_mapping(series, "neodb", "series");
    }

    #[test]
    fn podcast_hosts_seed_exactly_one_field() {
        // Alone: the host relation falls back to a text list; there is no
        // second hosts field duplicating the same wiring.
        let podcast = resolve(vec![], &["podcast"], None).types.remove(0);
        let host = find_field(&podcast, "host").expect("host fallback");
        assert_eq!(host.field_type, FieldType::TextList);
        assert_mapping(host, "applepodcast", "host");
        assert_mapping(host, "neodb", "hosts");
        assert!(find_field(&podcast, "hosts").is_none());

        // With the artist preset co-selected: a real relation, still one field.
        let result = resolve(vec![], &["podcast", "artist"], None);
        let podcast = find_type(&result, "podcast");
        let host = find_field(podcast, "host").expect("host relation");
        assert_eq!(host.field_type, FieldType::Relation);
        assert_eq!(host.relation_type.as_deref(), Some("artist"));
        assert!(find_field(podcast, "hosts").is_none());
    }

    #[test]
    fn relation_wired_when_co_selected() {
        // Anime + Franchise together: the franchise link survives.
        let result = resolve(vec![], &["anime", "franchise"], None);
        let anime = result.types.iter().find(|t| t.id == "anime").unwrap();
        let franchise = find_field(anime, "franchise").expect("franchise relation kept");
        assert_eq!(franchise.relation_type.as_deref(), Some("franchise"));
        // No back-fills — both sides are new.
        assert!(result.backfills.is_empty());
    }

    #[test]
    fn existing_target_wins_over_a_co_selected_preset() {
        // The vault already has a `franchise` type AND the user co-selects the
        // Franchise preset (which gets suffixed to `franchise-2`). The tie-break:
        // relations bind to the *existing* type; the co-selected copy is still
        // added under its suffixed id, just not linked.
        let existing_franchise = resolve(vec![], &["franchise"], None).types.remove(0);
        let result = resolve(vec![existing_franchise], &["anime", "franchise"], None);
        let anime = result.types.iter().find(|t| t.id == "anime").unwrap();
        let link = find_field(anime, "franchise").expect("franchise relation kept");
        assert_eq!(link.relation_type.as_deref(), Some("franchise"));
        assert!(result.types.iter().any(|t| t.id == "franchise-2"));
    }

    #[test]
    fn backfill_proposed_for_existing_type_pointing_at_new_type() {
        // Anime already added (with its franchise relation stripped). Adding
        // Franchise later proposes back-filling anime's franchise link.
        let anime = resolve(vec![], &["anime"], None).types.remove(0);
        assert!(find_field(&anime, "franchise").is_none());
        let result = resolve(vec![anime], &["franchise"], None);
        assert_eq!(result.backfills.len(), 1);
        let backfill = &result.backfills[0];
        assert_eq!(backfill.type_id, "anime");
        assert_eq!(backfill.preset_id, "franchise");
        assert_eq!(backfill.field.field, "franchise");
        assert_eq!(backfill.field.relation_type.as_deref(), Some("franchise"));
    }

    #[test]
    fn artist_self_relation_survives() {
        // Artist's `groups` relation targets `artist` itself — always satisfiable.
        let result = resolve(vec![], &["artist"], None);
        let artist = &result.types[0];
        let groups = find_field(artist, "groups").expect("groups kept");
        assert_eq!(groups.relation_type.as_deref(), Some("artist"));
    }

    #[test]
    fn id_and_path_collisions_are_suffixed() {
        let existing = EntityTypeConfig {
            id: "anime".to_string(),
            label: "My Anime".to_string(),
            icon: None,
            path: "Anime".to_string(),
            external_priority: Vec::new(),
            filename: None,
            body_sections: Vec::new(),
            log: None,
            fields: Vec::new(),
        };
        let result = resolve(vec![existing], &["anime"], None);
        assert_eq!(result.types[0].id, "anime-2");
        assert_eq!(result.types[0].path, "Anime 2");
        assert_eq!(result.collisions.len(), 1);
        assert_eq!(result.collisions[0].assigned_id, "anime-2");
    }

    #[test]
    fn one_language_choice_stamps_titles_and_localizes_text() {
        // The single `language` choice drives both derivations. For a
        // Traditional-Chinese user the seeded *text* (label, path, statuses,
        // field names, shelf title, log hashtag) is 繁體 — while every stamped
        // language *key* is the bare primary subtag per the i18n invariant.
        let result = resolve(vec![], &["anime"], Some("zh-Hant"));
        let anime = &result.types[0];
        assert_eq!(anime.label, "動畫");
        assert_eq!(anime.path, "動畫");
        let title = find_field(anime, "title").unwrap();
        assert_eq!(title.title_language.as_deref(), Some("zh")); // bare, no script
        assert_eq!(title.display_name.as_deref(), Some("標題"));
        let season = find_field(anime, "season").unwrap();
        assert_eq!(season.season_language, Some(SeasonLanguage::Zh));
        assert!(anime.filename.is_none(), "the title field owns the title");
        let status = find_field(anime, "status").unwrap();
        assert!(status.enum_options.contains(&"想看".to_string()));
        assert!(status.enum_options.contains(&"看過".to_string()));
        let values = status.status_values.as_ref().unwrap();
        assert_eq!(values.ongoing, vec!["在看".to_string()]);
        assert_eq!(
            suggested_lists(&result.types, Some("zh-Hant"))[0].title,
            "在看的動畫"
        );
        let log = anime.log.as_ref().unwrap();
        assert_eq!(log.line_format.as_deref(), Some("- {title} {note} #動畫"));

        // Same title language, Simplified script for the text.
        let hans = resolve(vec![], &["anime"], Some("zh-Hans"));
        assert_eq!(hans.types[0].label, "动画");
        let title = find_field(&hans.types[0], "title").unwrap();
        assert_eq!(title.title_language.as_deref(), Some("zh"));

        // Japanese.
        let ja = resolve(vec![], &["games"], Some("ja"));
        let games = &ja.types[0];
        assert_eq!(games.label, "ゲーム");
        let status = find_field(games, "status").unwrap();
        assert!(status.enum_options.contains(&"プレイ中".to_string()));
        assert_eq!(
            suggested_lists(&ja.types, Some("ja"))[0].title,
            "プレイ中のゲーム"
        );
    }

    #[test]
    fn no_preset_claims_one_title_twice() {
        // A filename with a titleLanguage/titleRole *is* a title, so a preset must
        // never give the filename and a title field (or two title fields) the same
        // language or the original role — one would silently shadow the other.
        let ids: Vec<String> = type_presets_response(None)
            .presets
            .into_iter()
            .map(|preset| preset.id)
            .collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        for language in [
            None,
            Some("en"),
            Some("ja"),
            Some("zh-Hans"),
            Some("zh-Hant"),
            Some("ko"),
        ] {
            for entity_type in resolve(vec![], &ids, language).types {
                let mut claims: Vec<String> = Vec::new();
                if let Some(filename) = &entity_type.filename {
                    claims.extend(filename.title_language.iter().map(|l| format!("lang:{l}")));
                    claims.extend(filename.title_role.iter().map(|r| format!("role:{r:?}")));
                }
                for field in entity_type
                    .fields
                    .iter()
                    .filter(|field| field.field_type == FieldType::Title)
                {
                    claims.extend(field.title_language.iter().map(|l| format!("lang:{l}")));
                    claims.extend(field.title_role.iter().map(|r| format!("role:{r:?}")));
                }
                let unique: std::collections::BTreeSet<&String> = claims.iter().collect();
                assert_eq!(
                    unique.len(),
                    claims.len(),
                    "{} ({language:?}) claims a title twice: {claims:?}",
                    entity_type.id
                );
            }
        }
    }

    #[test]
    fn unwritten_languages_keep_titles_but_fall_back_to_english_text() {
        // Korean isn't a language the presets are written in: the title
        // language is still honored (ko titles/filenames), only the text is
        // English. Absent language → English throughout.
        let ko = resolve(vec![], &["anime"], Some("ko"));
        assert_eq!(ko.types[0].label, "Anime");
        assert_eq!(
            suggested_lists(&ko.types, Some("ko"))[0].title,
            "Watching Anime"
        );
        let title = find_field(&ko.types[0], "title").unwrap();
        assert_eq!(title.title_language.as_deref(), Some("ko"));

        let none = resolve(vec![], &["anime"], None);
        assert_eq!(none.types[0].label, "Anime");
        let title = find_field(&none.types[0], "title").unwrap();
        assert_eq!(title.title_language.as_deref(), Some("en"));
    }

    #[test]
    fn summaries_localize_for_the_language_preference() {
        let response = type_presets_response(Some("ja"));
        let anime = response.presets.iter().find(|p| p.id == "anime").unwrap();
        assert_eq!(anime.label, "アニメ");
        assert!(!anime.description.is_empty());
        assert_ne!(
            anime.description,
            "Track what you're watching and where you left off."
        );
        let watch = response
            .categories
            .iter()
            .find(|c| c.id == TypePresetCategory::Watch)
            .unwrap();
        assert_eq!(watch.label, "観る");

        // Region subtags map to a script: zh-TW means Traditional.
        let hant = type_presets_response(Some("zh-TW"));
        let anime = hant.presets.iter().find(|p| p.id == "anime").unwrap();
        assert_eq!(anime.label, "動畫");
    }

    #[test]
    fn external_refs_and_mappings_wire_from_catalog() {
        // Chinese wiring — the branch where Bangumi feeds the title.
        let anime = resolve(vec![], &["anime"], Some("zh-Hans")).types.remove(0);
        // Title maps from Bangumi's localized name.
        let title = find_field(&anime, "title").unwrap();
        assert!(title
            .external_fields
            .iter()
            .any(|m| m.source == "bangumi" && m.field == "name_cn"));
        // External-ref field carries the provider id and the preset's type
        // constraint — Bangumi is multi-type, so anime pins subject type 2.
        let bgm = find_field(&anime, "bangumi_url").expect("bangumi_url");
        assert_eq!(bgm.external_ref.as_deref(), Some("bangumi"));
        assert_eq!(bgm.field_type, FieldType::ExternalRef);
        assert_eq!(bgm.external_types, ["2"]);
        // Summary body section wired from providers.
        assert!(anime
            .body_sections
            .iter()
            .any(|s| s.kind == BodySectionKind::External && !s.external_fields.is_empty()));
    }

    #[test]
    fn provider_priorities_and_type_constraints_match_each_domain() {
        for (preset_id, neodb_type) in [
            ("drama", "tv"),
            ("movie", "movie"),
            ("games", "game"),
            ("music", "music"),
            ("podcast", "podcast"),
        ] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert_external_types(&config, "neodb", &[neodb_type]);
        }

        // Key-less fallbacks sit at the bottom for a non-zh/ja user: NeoDB
        // last where Bangumi isn't wired, and Bangumi (structurally zh/ja
        // data) below even NeoDB where it is. zh keeps Bangumi above NeoDB.
        for preset_id in ["drama", "movie", "podcast", "books"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert_eq!(
                config.external_priority.last().map(String::as_str),
                Some("neodb"),
                "{preset_id} should keep NeoDB at lowest priority"
            );
        }
        for preset_id in ["games", "music"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert_eq!(
                config.external_priority.last().map(String::as_str),
                Some("bangumi"),
                "{preset_id} should demote Bangumi below NeoDB for non-zh/ja"
            );
            let zh = resolve(vec![], &[preset_id], Some("zh")).types.remove(0);
            assert_eq!(
                zh.external_priority.last().map(String::as_str),
                Some("neodb"),
                "{preset_id} should keep Bangumi above NeoDB for zh"
            );
        }

        // Books: NeoDB's catalog skews Chinese, so it leads only for zh.
        let books_zh = resolve(vec![], &["books"], Some("zh")).types.remove(0);
        assert_eq!(
            books_zh.external_priority.first().map(String::as_str),
            Some("neodb")
        );
        let books_ja = resolve(vec![], &["books"], Some("ja")).types.remove(0);
        assert_eq!(
            books_ja.external_priority.last().map(String::as_str),
            Some("neodb")
        );

        for preset_id in ["drama", "movie", "books"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert!(!config.external_priority.iter().any(|id| id == "bangumi"));
            assert!(find_field(&config, "bangumi_url").is_none());
        }
        for preset_id in ["anime", "games", "manga", "music", "character", "artist"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert!(config.external_priority.iter().any(|id| id == "bangumi"));
        }

        let music = resolve(vec![], &["music"], None).types.remove(0);
        assert_external_types(&music, "discogs", &["release"]);
        let board_games = resolve(vec![], &["board"], None).types.remove(0);
        assert_external_types(&board_games, "bgg", &["boardgame", "boardgameexpansion"]);
        assert_mapping(
            find_field(&board_games, "players").unwrap(),
            "bgg",
            "players",
        );
        assert_mapping(
            find_field(&board_games, "playtime").unwrap(),
            "bgg",
            "playtime",
        );
    }

    #[test]
    fn localized_and_original_title_sources_keep_their_semantics() {
        for language in [None, Some("zh"), Some("ja")] {
            for preset_id in ["anime", "drama", "movie"] {
                let config = resolve(vec![], &[preset_id], language).types.remove(0);
                let title = find_field(&config, "title").unwrap();
                assert!(
                    mapping_pairs(title)
                        .iter()
                        .all(|mapping| *mapping != ("thetvdb", "name")),
                    "{preset_id} must use TheTVDB's localized candidate title fallback"
                );
            }
        }

        let anime = resolve(vec![], &["anime"], None).types.remove(0);
        assert_eq!(
            mapping_pairs(find_field(&anime, "title_original").unwrap()),
            vec![
                ("bangumi", "name"),
                ("anilist", "native_title"),
                ("tmdb", "original_title"),
                ("thetvdb", "name")
            ]
        );

        for preset_id in ["drama", "movie"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert_eq!(
                mapping_pairs(find_field(&config, "title_original").unwrap()),
                vec![
                    ("tmdb", "original_title"),
                    ("thetvdb", "name"),
                    ("neodb", "original_title")
                ]
            );
        }

        let books = resolve(vec![], &["books"], None).types.remove(0);
        assert_eq!(
            mapping_pairs(find_field(&books, "title_original").unwrap()),
            vec![("neodb", "original_title")]
        );
        let manga = resolve(vec![], &["manga"], None).types.remove(0);
        assert_eq!(
            mapping_pairs(find_field(&manga, "title_original").unwrap()),
            vec![("bangumi", "name"), ("anilist", "native_title")]
        );
    }

    #[test]
    fn started_dates_are_seeded_only_for_progressive_media() {
        for preset_id in ["anime", "drama", "games", "books", "manga"] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            let started = find_field(&config, "started_date").expect("started date");
            assert_eq!(started.field_type, FieldType::Date);
            assert_eq!(started.date_role, Some(DateRole::Started));
        }
        for preset_id in [
            "movie",
            "board",
            "music",
            "podcast",
            "artist",
            "franchise",
            "character",
            "event",
        ] {
            let config = resolve(vec![], &[preset_id], None).types.remove(0);
            assert!(
                find_field(&config, "started_date").is_none(),
                "{preset_id} should not seed a started date"
            );
        }
    }

    #[test]
    fn open_taxonomies_and_new_metadata_fields_preserve_provider_values() {
        let games = resolve(vec![], &["games"], None).types.remove(0);
        for field_name in ["platform", "genre"] {
            let taxonomy = find_field(&games, field_name).expect("game taxonomy");
            assert_eq!(taxonomy.field_type, FieldType::TextList);
            assert!(taxonomy.enum_options.is_empty());
        }

        let music = resolve(vec![], &["music"], None).types.remove(0);
        for field_name in ["owned", "genres", "styles"] {
            let taxonomy = find_field(&music, field_name).expect("music taxonomy");
            assert_eq!(taxonomy.field_type, FieldType::TextList);
            assert!(taxonomy.enum_options.is_empty());
        }
        assert_mapping(find_field(&music, "owned").unwrap(), "discogs", "format");
        assert_mapping(find_field(&music, "owned").unwrap(), "neodb", "format");
        assert_mapping(
            find_field(&music, "track_count").unwrap(),
            "applemusic",
            "track_count",
        );
        assert_mapping(find_field(&music, "genres").unwrap(), "discogs", "genres");
        assert_mapping(find_field(&music, "styles").unwrap(), "discogs", "styles");

        let podcast = resolve(vec![], &["podcast"], None).types.remove(0);
        assert_eq!(
            find_field(&podcast, "genres").unwrap().field_type,
            FieldType::TextList
        );
        assert_eq!(
            find_field(&podcast, "feed_url").unwrap().field_type,
            FieldType::Text
        );
        assert_mapping(find_field(&podcast, "genres").unwrap(), "neodb", "genres");
        assert_mapping(
            find_field(&podcast, "feed_url").unwrap(),
            "applepodcast",
            "feed_url",
        );
        assert!(podcast.body_sections.iter().any(|section| {
            section.kind == BodySectionKind::External
                && section
                    .external_fields
                    .iter()
                    .any(|mapping| mapping.source == "neodb" && mapping.field == "description")
        }));
    }

    #[test]
    fn provider_credits_map_into_relations_when_targets_survive_resolution() {
        for (preset_id, target_id, field_name, language, expected) in [
            (
                "games",
                "franchise",
                "franchise",
                None,
                &[("igdb", "franchise")][..],
            ),
            (
                "books",
                "franchise",
                "franchise",
                None,
                &[("neodb", "series")][..],
            ),
            (
                "music",
                "artist",
                "artist",
                None,
                &[
                    ("musicbrainz", "artists"),
                    ("applemusic", "artists"),
                    ("discogs", "artists"),
                    ("neodb", "artists"),
                ][..],
            ),
            (
                "podcast",
                "artist",
                "host",
                None,
                &[("applepodcast", "host"), ("neodb", "hosts")][..],
            ),
            // NeoDB backs the event preset only for zh.
            (
                "event",
                "artist",
                "artist",
                Some("zh"),
                &[("neodb", "performers")][..],
            ),
            (
                "character",
                "artist",
                "voice_by",
                None,
                &[("bangumi", "voice_actors")][..],
            ),
        ] {
            let result = resolve(vec![], &[preset_id, target_id], language);
            let relation = find_field(find_type(&result, preset_id), field_name)
                .unwrap_or_else(|| panic!("{preset_id}.{field_name} relation missing"));
            assert_eq!(relation.relation_type.as_deref(), Some(target_id));
            for (source, source_field) in expected {
                assert_mapping(relation, source, source_field);
            }
        }
    }

    #[test]
    fn counts_are_mapped_from_each_presets_providers() {
        // The season field pulls from providers' air dates (coerced to a season)
        // and MAL's explicit season; the total-episodes field pulls the count.
        let anime = resolve(vec![], &["anime"], None).types.remove(0);
        let season = find_field(&anime, "season").expect("season field");
        assert!(
            season
                .external_fields
                .iter()
                .any(|m| m.source == "bangumi" && m.field == "date"),
            "season should coerce from Bangumi's air date"
        );
        assert!(season
            .external_fields
            .iter()
            .any(|m| m.source == "myanimelist" && m.field == "season"));

        let episodes = find_field(&anime, "episodes").expect("episodes field");
        assert!(episodes
            .external_fields
            .iter()
            .any(|m| m.source == "bangumi" && m.field == "eps"));
        assert!(episodes
            .external_fields
            .iter()
            .any(|m| m.source == "tmdb" && m.field == "episode_count"));

        // Manga's chapter count wires from MAL/MangaUpdates/Comic Vine.
        let manga = resolve(vec![], &["manga"], None).types.remove(0);
        let chapters = find_field(&manga, "chapters").expect("chapters field");
        assert!(chapters
            .external_fields
            .iter()
            .any(|m| m.source == "myanimelist" && m.field == "chapters"));
        assert!(chapters
            .external_fields
            .iter()
            .any(|m| m.source == "mangaupdates" && m.field == "latest_chapter"));
        assert_mapping(chapters, "comicvine", "issues_count");

        // Books carry a page count without declaring a provider-backed list.
        let books = resolve(vec![], &["books"], None).types.remove(0);
        let pages = find_field(&books, "pages").expect("book pages field");
        assert_eq!(pages.field_type, FieldType::Number);
        for provider in ["neodb", "googlebooks", "openlibrary", "hardcover"] {
            assert_mapping(pages, provider, "pages");
        }
        assert!(!books
            .body_sections
            .iter()
            .any(|section| section.kind == BodySectionKind::Episodes));
    }

    #[test]
    fn progress_is_the_episode_list_and_counts_are_plain_numbers() {
        // No preset seeds a scalar progress field: progress is the provider-backed
        // checklist. Counts from providers are plain `number` metadata.
        let all: Vec<String> = type_presets_response(None)
            .presets
            .into_iter()
            .map(|preset| preset.id)
            .collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        for entity_type in resolve(vec![], &all, None).types {
            assert!(
                find_field(&entity_type, "progress").is_none(),
                "{} seeds a progress field",
                entity_type.id
            );
        }

        let anime = resolve(vec![], &["anime"], None).types.remove(0);
        assert_eq!(
            find_field(&anime, "episodes").map(|field| field.field_type),
            Some(FieldType::Number)
        );
        assert!(anime
            .body_sections
            .iter()
            .any(|section| section.kind == BodySectionKind::Episodes));

        // Podcasts opt into a provider-backed checklist only; being open-ended
        // they have no count.
        let podcast = resolve(vec![], &["podcast"], None).types.remove(0);
        assert!(find_field(&podcast, "episodes").is_none());
        let list = podcast
            .body_sections
            .iter()
            .find(|s| s.kind == BodySectionKind::Episodes)
            .expect("episodes section");
        assert_eq!(list.tracking, Some(EpisodeTracking::Checklist));

        // Music's list is plain rows (not a checklist); Apple Music's
        // track_count is just a number.
        let music = resolve(vec![], &["music"], None).types.remove(0);
        assert!(find_field(&music, "tracks").is_none());
        let list = music
            .body_sections
            .iter()
            .find(|s| s.kind == BodySectionKind::Episodes)
            .expect("tracks section");
        assert_eq!(list.tracking, Some(EpisodeTracking::None));

        // Movies have neither a list nor a count.
        let movie = resolve(vec![], &["movie"], None).types.remove(0);
        assert!(!movie
            .body_sections
            .iter()
            .any(|section| section.kind == BodySectionKind::Episodes));
    }

    #[test]
    fn one_suggested_list_per_type_preferring_ongoing() {
        // Anime has an ongoing shelf, Event has an upcoming shelf, and the
        // date-less Franchise type has no default shelf.
        let result = resolve(vec![], &["anime", "franchise", "event"], None);
        let suggestions = suggested_lists(&result.types, None);
        assert_eq!(suggestions.len(), 2);
        let ongoing = &suggestions[0];
        assert_eq!(ongoing.id, "ongoing-anime");
        assert_eq!(ongoing.entity_type, "anime");
        assert_eq!(ongoing.title, "Watching Anime");
        assert_eq!(ongoing.sort.property.as_str(), "note.season");

        let upcoming = &suggestions[1];
        assert_eq!(upcoming.id, "upcoming-event");
        assert_eq!(upcoming.entity_type, "event");
        assert_eq!(upcoming.title, "Upcoming Events");
        assert_eq!(upcoming.sort.property.as_str(), "note.date");
        assert_eq!(upcoming.sort.direction, SortDirection::Asc);
        let criteria = upcoming.criteria.as_ref().expect("upcoming criteria");
        assert!(criteria.rules.iter().any(|rule| {
            rule.field.as_deref() == Some("status") && rule.value.as_deref() == Some("Planned")
        }));
        assert!(criteria.rules.iter().any(|rule| {
            rule.field.as_deref() == Some("date")
                && rule.op == Some(SmartCompareOp::Gte)
                && rule.relative.as_ref().is_some_and(|relative| {
                    relative.amount == 0
                        && relative.unit == SmartDurationUnit::Days
                        && !relative.future
                })
        }));

        // The date-less type is still added — just shelf-less.
        assert!(result.types.iter().any(|t| t.id == "franchise"));
        assert!(result.types.iter().any(|t| t.id == "event"));
    }

    #[test]
    fn multi_type_resolve_yields_at_most_one_shelf_per_type() {
        // Every media preset maps an ongoing status, so a three-type onboarding
        // yields exactly three shelves — all in-progress ones, no "Recent"
        // duplicates bloating the default home.
        let result = resolve(vec![], &["anime", "games", "movie"], None);
        let suggestions = suggested_lists(&result.types, None);
        assert_eq!(suggestions.len(), 3);
        assert!(suggestions
            .iter()
            .all(|section| section.id.starts_with("ongoing-")));
    }

    #[test]
    fn ongoing_list_criteria_derive_from_the_status_role() {
        // The criteria come from the status role's ongoing mapping: field name
        // and value are the mapped data, nothing hardcoded. Only the shelf
        // *title* comes from the vocabulary's per-language template.
        let result = resolve(vec![], &["games"], None);
        let suggestions = suggested_lists(&result.types, None);
        let ongoing = suggestions
            .iter()
            .find(|section| section.id == "ongoing-games")
            .expect("ongoing shelf");
        assert_eq!(ongoing.title, "Playing Games");
        let criteria = ongoing.criteria.as_ref().expect("criteria");
        assert_eq!(criteria.rules.len(), 1);
        let rule = &criteria.rules[0];
        assert_eq!(rule.field.as_deref(), Some("status"));
        assert_eq!(rule.value.as_deref(), Some("Playing"));
    }

    #[test]
    fn suggestions_follow_custom_roles_and_values() {
        let mut config = resolve(vec![], &["anime"], None).types.remove(0);
        config.id = "custom".to_string();
        config.label = "Stories / tales".to_string();
        for field in &mut config.fields {
            if field.enum_role == Some(EnumRole::Status) {
                field.field = "進捗".to_string();
                field.status_values.as_mut().unwrap().ongoing = vec!["Doing".to_string()];
            }
            if field.date_role == Some(DateRole::Planning) {
                field.field = "when".to_string();
            }
        }
        let suggestions = suggested_lists(&[config], None);
        assert_eq!(suggestions.len(), 1);
        let suggestion = &suggestions[0];
        assert_eq!(suggestion.title, "In progress: Stories / tales");
        assert_eq!(suggestion.sort.property, "note.when");
        let rule = &suggestion.criteria.as_ref().unwrap().rules[0];
        assert_eq!(rule.field.as_deref(), Some("進捗"));
        assert_eq!(rule.value.as_deref(), Some("Doing"));
    }

    #[test]
    fn resolved_config_serializes_to_yaml() {
        let anime = resolve(vec![], &["anime"], Some("en")).types.remove(0);
        let yaml = serde_yaml::to_string(&anime).unwrap();
        assert!(yaml.contains("id: anime"));
        assert!(yaml.contains("enumRole: status"));
    }
}
