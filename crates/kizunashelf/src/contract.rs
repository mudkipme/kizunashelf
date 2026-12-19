use crate::calendar::CalendarDay;
use crate::relations::Count;
use crate::types::{
    AppConfig, CanonicalStatus, Entity, EntityRating, EntitySummary, EntityTypeConfig,
    EpisodeTracking, LibraryDiagnostic, Relation, VaultConfig,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

dto! {
    pub struct HealthResponse {
        pub ok: bool,
        pub generated_at: String,
        pub entity_count: usize,
        pub relation_count: usize,
        pub diagnostic_count: usize,
        pub diagnostics: Vec<LibraryDiagnostic>,
        /// Present on `/api/refresh`: `false` when a conditional refresh
        /// (`ifChanged=true`) confirmed the vault was unchanged and reused the
        /// cached library; `true` when the library was reloaded.
        opt changed: bool,
    }

    pub struct ErrorResponse {
        pub error: String,
    }

    pub struct CapabilitiesResponse {
        pub settings_writable: bool,
        pub content_writable: bool,
        /// Whether this runtime can observe external vault filesystem changes.
        /// Native web/desktop VFSes support it; injected mobile VFSes do not.
        pub vault_watch_enabled: bool,
        pub external_search_enabled: bool,
        pub external_apply_enabled: bool,
        pub asset_download_enabled: bool,
    }

    /// Result of waiting for the native vault watcher to advance. The request is a
    /// bounded long poll: `changed = false` is a normal keepalive timeout, not an
    /// error. Clients pass the returned generation into their next request.
    pub struct VaultChangesResponse {
        pub supported: bool,
        pub generation: u64,
        pub changed: bool,
    }

    pub struct SettingsConfigResponse {
        /// The inline app config (vault root + write mode), owned by the runtime.
        opt app: AppConfig,
        /// Path to the vault config file (`<vaultRoot>/KizunaShelf/config.yaml`).
        /// `None` until a vault root is configured.
        opt vault_config_path: String,
        /// Whether the vault config file exists on disk.
        /// `false` means the VFS definitively returned `NotFound`; malformed and
        /// temporarily unreadable files are never reported as missing.
        pub vault_exists: bool,
        /// Content revision of the raw config file, used to guard schema writes.
        opt revision: String,
        opt vault: VaultConfig,
        /// Validation error for an existing config that could be read but not used.
        /// VFS/read failures return a non-2xx response instead.
        opt error: String,
    }

    pub struct SaveSettingsRequest {
        /// The vault config (the schema) to write. The vault root and write mode are
        /// owned by the runtime (env vars / the native vault switcher / `@AppStorage`),
        /// so they are never sent here. Omitting `vault` is a no-op.
        opt vault: VaultConfig,
        /// Revision returned with the loaded settings. Optional only for first-time
        /// vault creation and backwards-compatible clients.
        opt revision: String,
    }

    /// The raw YAML text of the vault config (`KizunaShelf/config.yaml`), for the
    /// plain-text "advanced" editor that bypasses the structured schema form.
    pub struct RawConfigResponse {
        /// Path to the vault config file (`<vaultRoot>/KizunaShelf/config.yaml`).
        pub vault_config_path: String,
        /// Whether the vault config file exists on disk.
        pub vault_exists: bool,
        opt revision: String,
        /// The raw YAML text of the config file, verbatim (empty when it doesn't
        /// exist yet).
        pub content: String,
    }

    /// Raw YAML text to validate and write verbatim to the vault config. The text is
    /// strictly parsed first: type errors, missing required fields, invalid enum
    /// values, and any unknown field are rejected (`400`) rather than dropped.
    pub struct SaveRawConfigRequest {
        pub content: String,
        opt revision: String,
    }

    pub struct PathSuggestionsResponse {
        pub suggestions: Vec<String>,
    }

    pub struct ConfigResponse {
        pub taxonomy_root: String,
        /// Absolute vault root, used by the desktop runtime to resolve local assets
        /// directly from disk (the web runtime uses the `/api/assets` route instead).
        pub vault_root: String,
        /// Vault-relative directory where downloaded assets are stored.
        pub asset_root: String,
        /// The resolved frontmatter key for the built-in tags field (configured via
        /// `tags.field`), or absent when the tags feature is disabled — it is opt-in,
        /// enabled only by setting `tags.field`. Clients use this for the tag editor,
        /// the Library tag filter, and to hide tags from the generic "Details" view —
        /// and hide the tag UI entirely when it is absent.
        opt tags_field: String,
        /// The resolved frontmatter key for the built-in aliases field (configured
        /// via `aliases.field`), or absent when the opt-in aliases feature is
        /// disabled. Clients use it for the alias editor, the detail header, and to
        /// hide aliases from the generic "Details" view.
        opt aliases_field: String,
        pub types: Vec<EntityTypeConfig>,
        /// Reviewed creation seeds derived from each type's status-role mapping.
        /// Clients copy a matching seed into a new draft only, keeping user edits.
        #[serde(default)]
        pub creation_defaults: Vec<EntityCreationDefaults>,
    }

    pub struct EntityCreationDefaults {
        #[serde(rename = "type")]
        pub entity_type: String,
        pub canonical_status: CanonicalStatus,
        pub frontmatter: Map<String, Value>,
    }

    pub struct ExternalProviderCatalogResponse {
        pub providers: Vec<ExternalProviderCatalogItem>,
    }

    pub struct ExternalProviderCatalogItem {
        pub id: String,
        pub label: String,
        pub fields: Vec<ExternalProviderFieldOption>,
        pub types: Vec<ExternalProviderTypeOption>,
        pub default_external_types: Vec<String>,
        /// Credential fields this provider needs. Empty for keyless providers. The
        /// frontend and iOS render their credential editors from this list rather
        /// than hard-coding per-provider inputs — core is the single source.
        #[serde(default)]
        pub credentials: Vec<ExternalProviderCredentialField>,
        /// Whether the provider supports free-text search. `false` means it only
        /// resolves a pasted URL/ID (the query box should hint that to the user).
        pub search_supported: bool,
    }

    /// One credential input a provider requires (e.g. an API key). The `key` is the
    /// secret-store key (also the `KIZUNASHELF_<UPPER_KEY>` env var on web/desktop).
    pub struct ExternalProviderCredentialField {
        pub key: String,
        pub label: String,
        /// Render as a masked/password input and never echo back the stored value.
        pub secret: bool,
        /// A required credential gates the provider; an optional one only refines it.
        pub required: bool,
        /// Whether this build ships a compiled-in default for this credential.
        /// Never exposes the value itself; lets clients hint that an empty field is
        /// still backed by a built-in key and that entering a value overrides it.
        #[serde(default)]
        pub has_bundled_default: bool,
    }

    pub struct ExternalProviderFieldOption {
        pub field: String,
        pub label: String,
    }

    pub struct ExternalProviderTypeOption {
        pub value: String,
        pub label: String,
    }
}

// --- Built-in type presets (onboarding / "add built-in type") ------------------
//
// A preset is a fully-wired [`EntityTypeConfig`] plus picker metadata, served by
// `GET /api/type-presets`. The actual config is materialized (with the chosen
// title language and relation wiring) only by `POST /api/type-presets/resolve`,
// so the picker payload stays small and language-agnostic. Single source of truth
// for every frontend — see [`crate::presets`].

dto! {
    /// One built-in type the picker can offer. Metadata only: the concrete
    /// [`EntityTypeConfig`] comes from the resolve endpoint, since it depends on the
    /// chosen title language and which other presets are being added alongside it.
    pub struct TypePresetSummary {
        /// Stable preset id — also the default [`EntityTypeConfig::id`] and the key a
        /// client uses to match an already-added type (id equality). Never localized.
        pub id: String,
        pub category: TypePresetCategory,
        pub icon: String,
        /// Display label in the requested `language` (English for languages the
        /// presets aren't written in). Localized by the core — presets seed user
        /// data, so their text ships with the registry rather than client catalogs.
        pub label: String,
        /// One-line, plain-language description for the picker card, localized like
        /// `label`.
        pub description: String,
        /// Providers this preset wires up, in priority order — rendered as chips.
        pub providers: Vec<TypePresetProvider>,
        /// Preset ids this type links to via relation fields (e.g. `["franchise"]`).
        /// Drives the picker's "pairs well with" suggestions entirely client-side.
        vec relation_targets: String,
    }

    /// A provider chip on a preset card (id + display label from the catalog).
    pub struct TypePresetProvider {
        pub id: String,
        pub label: String,
    }

    /// A preset category — the "what do you want to track?" grouping. A flat string
    /// enum (not doc-commented variants) so swift-openapi-generator renders proper
    /// Swift cases, matching `FieldType`/`DateRole`.
    #[derive(Hash)]
    pub enum TypePresetCategory {
        Watch,
        Play,
        Read,
        Listen,
        People,
        Life,
    }

    /// A category with its display label (localized like the preset labels), so the
    /// picker can render group headers without hardcoding the set. Order in the
    /// response is the display order.
    pub struct TypePresetCategoryInfo {
        pub id: TypePresetCategory,
        pub label: String,
    }

    pub struct TypePresetsResponse {
        pub presets: Vec<TypePresetSummary>,
        /// Categories in display order — the picker renders a group per entry.
        pub categories: Vec<TypePresetCategoryInfo>,
    }

    /// Request to materialize one or more presets into concrete types, merged against
    /// the schema the client currently holds (empty during onboarding). Stateless: the
    /// endpoint reads no vault, so onboarding and the settings editor call it the same
    /// way.
    pub struct ResolveTypePresetsRequest {
        /// The types already in the editor/vault. Used to wire relations, detect
        /// id/path collisions, and propose back-fills. Empty for a fresh vault.
        #[serde(default)]
        pub current_types: Vec<EntityTypeConfig>,
        /// Preset ids the user selected, in the order to add them.
        pub preset_ids: Vec<String>,
        /// The language for the new types, as a user-language preference code (may
        /// carry a script subtag, e.g. `zh-Hant`). The **single** language choice —
        /// both derivations flow from it: its bare primary subtag is stamped as the
        /// title/filename/season language, and it picks the language of the seeded
        /// *text* (labels, status values, folder names, shelf titles) for the
        /// languages the presets ship. Other languages still stamp their titles but
        /// fall back to English text (e.g. `ko`: Korean titles, English labels).
        /// Script subtags affect text glyphs only — stored keys stay bare `zh`.
        /// Absent → English throughout.
        opt language: String,
    }

    /// The result of resolving presets: ready-to-insert types plus proposed edits to
    /// existing types. The client shows any back-fills/collisions for confirmation and
    /// merges the accepted result into its editor state — no merge logic is duplicated
    /// per runtime.
    pub struct ResolveTypePresetsResponse {
        /// New entity types to append, with relations to absent types stripped and
        /// relations to co-selected/existing types kept, and any id/path collisions
        /// already suffixed (see `collisions`).
        pub types: Vec<EntityTypeConfig>,
        /// Proposed relation fields to add to *existing* types so they can link to a
        /// newly added type (the "add one, then another later" case). Proposals only —
        /// the client applies the ones the user accepts.
        vec backfills: TypePresetBackfill,
        /// Presets whose id/path collided with an existing type and were suffixed, so
        /// the UI can surface a rename.
        vec collisions: TypePresetCollision,
    }

    /// Duplicate the caller's current draft type without reading or writing a vault.
    pub struct DuplicateEntityTypeRequest {
        pub current_types: Vec<EntityTypeConfig>,
        pub source_type_id: String,
        /// Optional identity chosen by the user. Omitted values receive unique defaults.
        opt new_id: String,
        opt new_label: String,
        opt new_path: String,
    }

    pub struct DuplicateEntityTypeResponse {
        pub entity_type: EntityTypeConfig,
    }

    /// A proposed relation field to add to an existing type.
    pub struct TypePresetBackfill {
        /// The existing type to add the field to.
        pub type_id: String,
        pub type_label: String,
        /// The preset (newly added) that this relation targets.
        pub preset_id: String,
        pub preset_label: String,
        // The relation field to add to `type_id`. Deliberately NOT a doc comment:
        // schemars encodes a described required ref as `allOf: [$ref]`, which
        // swift-openapi-generator turns into an inline `fieldPayload` wrapper
        // reached through `.value1`. Undescribed, it stays a plain `$ref` and the
        // Swift client sees `FieldConfig` directly.
        pub field: crate::types::FieldConfig,
    }

    /// A preset whose default id/path collided with an existing type and was suffixed.
    pub struct TypePresetCollision {
        pub preset_id: String,
        pub requested_id: String,
        pub assigned_id: String,
        pub requested_path: String,
        pub assigned_path: String,
    }

    /// A title-language option for the schema editor: an ISO 639-1 `code`. The
    /// display name is rendered client-side from the code with the platform's
    /// localized language-name API (`Locale.localizedString` / `Intl.DisplayNames`),
    /// so it follows the UI language instead of being a hardcoded English exonym.
    /// See [`crate::languages`].
    pub struct Language {
        pub code: String,
    }

    /// A user-language preference option for the clients' single language picker:
    /// the preference code (which, unlike a title language, may carry a script
    /// subtag — `zh-Hans`/`zh-Hant`), its endonym label, and the bare title/content
    /// language it maps to. Whether the UI is *translated* into a code is a
    /// per-client build fact, not core data, so each client derives it from its own
    /// shipped-locale set. See [`crate::languages`].
    pub struct UserLanguage {
        pub code: String,
        pub label: String,
        pub title_language: String,
    }

    pub struct LanguagesResponse {
        pub languages: Vec<Language>,
        /// The language-picker options the preference is chosen from; every
        /// language-sensitive behavior (UI locale, title language, provider request
        /// language) derives from the picked entry.
        pub user_languages: Vec<UserLanguage>,
    }

    pub struct HomeListResponse {
        /// The pinned smart list; clients open its first supported view.
        pub id: String,
        pub name: String,
        opt view: String,
        pub total: usize,
        pub items: Vec<EntitySummary>,
    }

    pub struct HomeResponse {
        pub generated_at: String,
        pub lists: Vec<HomeListResponse>,
    }

    pub struct StatsResponse {
        pub generated_at: String,
        pub total: usize,
        pub relations: usize,
        pub by_type: Vec<TypeCount>,
        pub by_canonical_status: CanonicalStatusCounts,
        pub date_fields: Vec<String>,
    }

    /// Entity counts per canonical lifecycle status (schema-driven per type via
    /// `statusValues`), scoped like the rest of the stats response. Entities with
    /// no status field, no value, or an unmapped value are counted in none of them.
    /// Fixed fields (not a map) for codegen-friendliness, mirroring [`StatusValues`].
    #[derive(Copy, Default, Eq, PartialEq)]
    pub struct CanonicalStatusCounts {
        pub planning: usize,
        pub ongoing: usize,
        pub paused: usize,
        pub completed: usize,
        pub dropped: usize,
    }

    pub struct TypeCount {
        pub id: String,
        pub label: String,
        opt icon: String,
        pub count: usize,
    }

    pub struct EntityListResponse {
        pub items: Vec<EntitySummary>,
        pub total: usize,
        pub page: i64,
        pub page_size: i64,
        pub total_pages: i64,
    }

    pub struct EntityDetailResponse {
        pub entity: Entity,
        // Concrete actions derived by the shared log policy and write capabilities.
        pub log_actions: LogActions,
        pub relations: Vec<Relation>,
        pub related_entities: Vec<EntitySummary>,
        /// The parsed episodes/tracks list, when the entity's type declares an
        /// `episodes` body section. `None` otherwise.
        opt episodes: EntityEpisodes,
        /// The entity body to render in the generic "Notes" view: identical to
        /// `entity.body` except sections that have a dedicated UI (the episodes
        /// section) are removed, so they aren't shown twice. `entity.body` stays the
        /// raw source of truth for editing.
        pub notes_body: String,
    }

    /// The parsed contents of an entity's episodes/tracks body section: groups
    /// (season/disc sub-headings; ungrouped items land in one unlabeled group) and a
    /// watched/total roll-up. Derived from the Markdown body, which stays the source
    /// of truth.
    pub struct EntityEpisodes {
        pub heading: String,
        pub tracking: EpisodeTracking,
        pub groups: Vec<EpisodeGroup>,
        pub total: usize,
        pub watched: usize,
        /// Free-text Markdown the user wrote *above* the list (between the heading and
        /// the first item/sub-heading); empty when there is none. Shown by the
        /// dedicated episodes UI since the body's generic render drops this section.
        pub description: String,
        /// Free-text Markdown *below* the last list item; empty when there is none.
        pub trailing: String,
    }

    #[derive(Eq, PartialEq)]
    pub struct EpisodeGroup {
        /// Sub-heading label (season/disc); empty for the ungrouped group.
        pub label: String,
        pub items: Vec<Episode>,
    }

    #[derive(Eq, PartialEq)]
    pub struct Episode {
        /// The episode/track number or identifier (e.g. `0`, `12.5`, `OVA1`); may be
        /// empty for an item with no parseable number.
        pub key: String,
        pub title: String,
        pub watched: bool,
        /// The air/release date (`YYYY-MM-DD`), rendered as an Obsidian Tasks
        /// `📅 YYYY-MM-DD` suffix on the list item. Absent when the provider has no
        /// per-item date (e.g. album tracks).
        opt date: String,
        /// The completion date (`YYYY-MM-DD`), rendered as an Obsidian Tasks
        /// `✅ YYYY-MM-DD` suffix. Stamped when the item is checked and cleared when
        /// unchecked; preserved across external syncs.
        opt done: String,
    }

    /// Episodes/tracks fetched from an external provider for an entity, mirroring the
    /// provider's structure: a flat list comes back as one unlabeled group; a
    /// season/disc-structured set as one group per season/disc.
    pub struct ProviderEpisodes {
        pub groups: Vec<ProviderEpisodeGroup>,
    }
}

dto! {
    pub struct ProviderEpisodeGroup {
        /// Season/disc label (e.g. "Season 1"); empty for a flat provider.
        pub label: String,
        pub items: Vec<ProviderEpisodeItem>,
    }

    pub struct ProviderEpisodeItem {
        pub key: String,
        pub title: String,
        /// The item's air/release date (`YYYY-MM-DD`) when the provider exposes one;
        /// absent otherwise (e.g. CD tracks).
        opt date: String,
    }

    /// A provider that can supply episodes for an entity (it supports episode import
    /// and the entity has a matching external ref with a value).
    pub struct EpisodeSource {
        pub provider: String,
        pub label: String,
    }

    /// Response of the episodes `fetch`: the providers that can supply episodes for
    /// this entity, plus the structured episodes from the chosen one.
    pub struct EpisodeSyncResponse {
        pub sources: Vec<EpisodeSource>,
        /// The provider these `groups` came from (empty when there are no sources).
        pub provider: String,
        pub groups: Vec<ProviderEpisodeGroup>,
        /// Merge matching and default selection computed by the shared core.
        opt review: EpisodeSyncReview,
    }

    pub struct EpisodeSyncReview {
        /// Revision of the exact local episode snapshot used for this review.
        pub revision: String,
        pub grouped: bool,
        pub rows: Vec<EpisodeSyncRow>,
    }

    pub struct EpisodeSyncRow {
        pub group_index: usize,
        pub item_index: usize,
        pub existing_grouped: bool,
        pub existing_flat: bool,
        pub selected: bool,
    }

    pub struct FetchEpisodesRequest {
        /// Provider id to fetch from; defaults to the entity's first episode source.
        opt provider: String,
        /// Preferred episode-title language: the viewer's language preference, which
        /// may carry a script subtag (`zh-Hans`/`zh-Hant`). Providers that support
        /// translations honor it, normalizing to whatever their API distinguishes.
        opt language: String,
    }

    /// Checks or unchecks a single episode/track, identified by its group label and
    /// key — so toggling watched state sends just the changed item, not the whole
    /// list. Checking stamps `date` as the completion date (`✅`); unchecking clears it.
    /// Independent of daily-note logging (`/log`), which never touches episodes.
    pub struct ToggleEpisodeRequest {
        pub revision: String,
        /// The season/disc group label of the episode (empty for the ungrouped list).
        #[serde(default)]
        pub group: String,
        /// The episode/track key within the group (its number/identifier). Used to
        /// locate the item when it uniquely identifies one; otherwise `index` wins.
        pub key: String,
        /// The item's 0-based position within its group — the fallback locator when
        /// `key` is empty or duplicated (titles can repeat too, so position is the
        /// stable tiebreaker; the revision guard keeps it valid).
        pub index: u32,
        pub watched: bool,
        /// The completion date (`YYYY-MM-DD`) to stamp when checking — **required**, the
        /// client's local date, so the `✅` matches the user's day rather than a UTC
        /// server clock. Ignored when unchecking. Re-checking a watched episode with a
        /// different `date` is how the completion date is edited.
        pub date: String,
    }

    /// Checks/unchecks one Markdown task item (`- [ ]`) written in the entity's body.
    /// Addressed in the coordinate space the clients render — `notesBody`, i.e. the
    /// body minus sections that have their own UI.
    pub struct ToggleTaskRequest {
        pub revision: String,
        /// The task item's 1-based line number within `notesBody`.
        pub line: u32,
        /// That line's source text, exactly as it appears in `notesBody`. Verified
        /// against the located line, so a locator that has drifted fails with a 404
        /// instead of silently toggling a different item.
        pub text: String,
        pub done: bool,
        /// The completion date (`YYYY-MM-DD`) to stamp when checking — **required**, the
        /// client's local date, so the `✅` matches the user's day rather than a UTC
        /// server clock. Ignored when unchecking.
        pub date: String,
    }

    /// Imports provider episodes (the chosen subset, already grouped/flattened by the
    /// client) by merging them into the entity's existing episodes.
    pub struct ImportEpisodesRequest {
        pub revision: String,
        pub groups: Vec<EpisodeGroup>,
        /// When true, a matched existing item's title is overwritten with the incoming
        /// one (the client ticked it). Defaults false — matched titles are only filled
        /// when empty, never replacing a hand edit — so older clients keep that behavior.
        #[serde(default)]
        pub overwrite: bool,
    }

    pub struct EntityMutationResponse {
        pub entity: Entity,
        /// Present only for a rename that repointed `[[wikilinks]]` in other managed
        /// files (configured type folders, daily notes, and list pages): how many
        /// links changed and across how many files. Absent for non-rename updates and
        /// for renames that touched nothing, so a client can show "Updated N links"
        /// only when it happened.
        opt updated_links: RenameLinkUpdate,
    }

    /// Tally of the wikilink repointing a rename performed. See
    /// [`EntityMutationResponse::updated_links`].
    pub struct RenameLinkUpdate {
        pub files: u32,
        pub links: u32,
    }

    /// An editor snapshot. Values are normalized only by the shared draft policy.
    #[derive(PartialEq)]
    pub struct EntityEditDraft {
        pub basename: String,
        pub body: String,
        pub frontmatter: Map<String, Value>,
    }

    pub struct EntityEditReviewRequest {
        #[serde(rename = "type")]
        pub entity_type: String,
        pub baseline: EntityEditDraft,
        pub draft: EntityEditDraft,
    }

    /// Read-only three-way review. Conflicts retain the latest value until the host
    /// explicitly chooses a side. Accepting a review is not a vault mutation.
    pub struct EntityEditReviewResponse {
        pub entity: Entity,
        pub local: EntityEditDraft,
        pub merged: EntityEditDraft,
        pub conflict_fields: Vec<String>,
        pub body_conflict: bool,
        pub name_conflict: bool,
        pub schema_revision: String,
    }

    /// One field's exact previous state, used only by explicit revision-guarded Undo.
    pub struct RatingSnapshot {
        pub present: bool,
        /// Exact frontmatter value, including null or unrecognized legacy data.
        pub value: Value,
    }

    pub struct SetEntityRatingRequest {
        pub revision: String,
        pub field: String,
        /// The scale the user saw. A changed schema rejects the write.
        pub max: Option<f64>,
        /// Null clears the rating. Mutually exclusive with restore.
        pub value: Option<f64>,
        /// Explicit Undo can restore legacy values outside the current scale losslessly.
        pub restore: Option<RatingSnapshot>,
    }

    pub struct SetEntityRatingResponse {
        pub entity: Entity,
        pub previous: RatingSnapshot,
    }

    pub struct UpdateEntityRequest {
        pub revision: String,
        /// Optional schema precondition from an edit review. Prevents applying that
        /// review under a changed field interpretation; older clients may omit it.
        opt schema_revision: String,
        opt frontmatter: Map<String, Value>,
        /// An entity-editor draft: every value the way the user entered it (strings,
        /// bools, string lists). The core serializes it against the schema — trims,
        /// drops empties, coerces progress/rating text to numbers, wraps relations in
        /// `[[wikilinks]]` — and deletes every currently-present key the draft no
        /// longer carries, so a cleared field is removed rather than kept stale.
        /// Editors send this instead of hand-building a `frontmatter` merge patch.
        opt frontmatter_draft: Map<String, Value>,
        opt body: String,
        opt rename_to: String,
    }

    pub struct CreateEntityRequest {
        #[serde(rename = "type")]
        pub entity_type: String,
        pub basename: String,
        #[serde(default)]
        pub frontmatter: Map<String, Value>,
        /// An entity-editor draft, serialized server-side exactly like
        /// [`UpdateEntityRequest::frontmatter_draft`] (minus the deletion diff —
        /// empty values are simply not written). When present it replaces
        /// `frontmatter`.
        opt frontmatter_draft: Map<String, Value>,
        opt body: String,
    }

    /// Quick-add: create a library entity directly from an external search candidate
    /// in one server-side step — schema-map its fields/body, derive a safe filename,
    /// download covers (fail-safe), and import episodes (fail-safe). The client echoes
    /// the candidate it picked from search; the core re-runs the schema mapping itself
    /// and never trusts client-mapped values.
    pub struct QuickAddRequest {
        #[serde(rename = "type")]
        pub entity_type: String,
        pub candidate: ExternalCandidate,
        /// Override the derived basename. When absent, the core derives it from the
        /// type's filename title language (falling back to the candidate title).
        opt basename: String,
        /// Canonical status to seed when the provider candidate does not map one.
        /// Defaults to `planning` for existing clients and the ordinary Quick Capture
        /// flow; status-specific clients can opt into another mapped write target.
        opt default_status: CanonicalStatus,
        /// An explicit option of the type's status field (`enumRole: status`) that the
        /// user picked. Written verbatim, it wins over both the provider mapping and
        /// `defaultStatus`. Must be one of the field's options; a type without a status
        /// field rejects it.
        opt status: String,
        /// The viewer's language preference (may carry a script subtag), used for the
        /// fail-safe episode import so episode titles arrive localized.
        opt language: String,
    }

    /// The episode-import outcome of a quick-add. Present only when the type declares
    /// an episodes section and the candidate's provider supports episodes.
    pub struct QuickAddEpisodeResult {
        pub provider: String,
        pub imported: usize,
        /// A fetch/import failure. The entity is still created; the client can retry
        /// from the detail page.
        opt error: String,
    }

    pub struct QuickAddResponse {
        pub entity: Entity,
        /// True when the candidate already resolved to a library entity (via an
        /// external ref) and nothing new was created — the returned entity is the
        /// existing one, so the client just navigates to it.
        pub already_existed: bool,
        /// True when a title collision forced a disambiguated basename (` (2023)`, …).
        pub basename_adjusted: bool,
        /// Per-cover download outcomes. A failed cover keeps its remote URL in
        /// frontmatter (fail-safe) and never fails the request.
        vec cover: AssetDownloadItemResult,
        opt episodes: QuickAddEpisodeResult,
    }

    pub struct DeleteEntityRequest {
        pub revision: String,
    }

    pub struct DeleteEntityResponse {
        pub deleted_id: String,
        pub backup_path: String,
    }
}

dto! {
    /// Which kind of list a summary row is: a hand-curated Markdown list or a
    /// criteria-driven smart list (`.base` file). The two live in the same index
    /// but are served by different detail endpoints.
    #[derive(Default)]
    pub enum ListKind {
        #[default]
        Static,
        Smart,
    }

    /// One row in the lists index. `description` is the prose above the first list;
    /// `itemCount` and `ordered` summarize the list without its full contents.
    pub struct ListSummary {
        /// Stable identifier: the list file's basename (without its extension).
        /// Static and smart lists are separate id namespaces (different detail
        /// endpoints), so the same basename may appear once per kind.
        pub id: String,
        pub kind: ListKind,
        /// Display name (the basename).
        pub name: String,
        /// Vault-relative path of the Markdown file.
        pub path: String,
        pub description: String,
        /// Total item count across every section.
        pub item_count: usize,
        /// Number of named (`## heading`) sections; `0` for a flat list.
        pub section_count: usize,
        /// Whether the list contains the entity named by the `entity` query param.
        /// Only present when that param was supplied (drives the entity page's
        /// "manage lists" membership toggles); omitted otherwise.
        opt contains: bool,
    }

    /// The vault's full tag vocabulary (sorted, deduped) — backs tag autocomplete in
    /// the editor and the Library tag filter.
    pub struct TagsResponse {
        pub tags: Vec<String>,
    }

    pub struct ListsResponse {
        pub items: Vec<ListSummary>,
    }
}

/// How a list section renders: plain bullets, a numbered list, or a task list
/// with checkboxes. Per-section, since each Markdown list block is independent.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ListMarker {
    #[default]
    Unordered,
    Ordered,
    Todo,
}

dto! {
    /// One item of a list. `text` is the Markdown content after the list marker (and
    /// after any task checkbox), preserving annotations; `target` is the first
    /// wikilink target in it; `entity` is the resolved entity when the target matches
    /// an indexed note (else `null`); and `checked` is the task state for items in a
    /// `todo` section (`null` for non-task items).
    pub struct ListItem {
        pub text: String,
        opt target: String,
        opt entity: EntitySummary,
        opt checked: bool,
    }

    /// One section of a list: an optional `## heading`, its marker style, and the
    /// resolved items beneath it. `heading` is `null` for the ungrouped block of items
    /// above the first heading (and for a flat list, which is a single such section).
    pub struct ListSection {
        opt heading: String,
        pub marker: ListMarker,
        pub items: Vec<ListItem>,
    }

    /// A list's full editable state: description, its sections (each with its own
    /// heading, marker style, and resolved items), and the trailing Markdown.
    /// `revision` guards writes.
    pub struct ListDetail {
        pub id: String,
        pub name: String,
        pub path: String,
        pub description: String,
        pub sections: Vec<ListSection>,
        pub trailing: String,
        pub revision: String,
    }

    pub struct CreateListRequest {
        pub name: String,
    }

    /// One item as supplied by the client on a full list rewrite. Only the raw `text`
    /// is sent; the server re-derives the target/entity on the next read.
    pub struct ListItemInput {
        pub text: String,
        /// Task state for an item in a `todo` section; `null`/omitted otherwise.
        opt checked: bool,
    }

    /// One section as supplied by the client on a full list rewrite: an optional
    /// heading (`null`/empty for the ungrouped block), its marker style, and its items
    /// in their authoritative order.
    pub struct ListSectionInput {
        opt heading: String,
        // Keep serde's backward-compatible default, but make OpenAPI clients send the
        // enum directly instead of generating a default+allOf wrapper.
        #[serde(default)]
        #[schemars(!default)]
        pub marker: ListMarker,
        #[serde(default)]
        pub items: Vec<ListItemInput>,
    }

    /// Full rewrite of a list (reorder within and across sections, section add/rename,
    /// per-section marker toggle, description/trailing edits, item removal). The server
    /// renders the whole body from these parts, so the section and item order is
    /// authoritative.
    pub struct UpdateListRequest {
        pub revision: String,
        #[serde(default)]
        pub description: String,
        #[serde(default)]
        pub trailing: String,
        #[serde(default)]
        pub sections: Vec<ListSectionInput>,
        opt rename_to: String,
    }

    /// Adds a single entity to a list's first list block. Used cross-page (from an
    /// entity detail page), so it carries no client revision — it reads the file
    /// fresh, appends, and writes. The server computes the disambiguated wikilink.
    pub struct AddListItemRequest {
        pub entity_id: String,
    }

    pub struct DeleteListResponse {
        pub deleted_id: String,
        pub backup_path: String,
    }
}

// --- Smart lists -------------------------------------------------------------
//
// A smart list is an Obsidian Bases `.base` file; see `crate::smart_lists`.
// The criteria model here is deliberately depth-limited (a group of rules plus
// one level of subgroups — the iTunes shape) so the generated clients never
// see a recursive schema. Deeper nesting in hand-edited files still evaluates
// in the core; it surfaces here as an `unsupported` rule carrying the raw YAML,
// which round-trips verbatim on save.

dto! {
    /// How a smart-list filter group combines its members: every rule must match,
    /// any rule may match, or no rule may match (Bases `and`/`or`/`not`).
    #[derive(Default)]
    pub enum SmartFilterConjunction {
        #[default]
        All,
        Any,
        #[serde(rename = "none")]
        NoneOf,
    }

    /// The editable smart-list rule shapes. `unsupported` is the read-mostly
    /// escape hatch: a construct the editor can't model, carried as raw YAML.
    #[derive(Default)]
    pub enum SmartFilterRuleKind {
        Compare,
        Contains,
        StartsWith,
        EndsWith,
        IsEmpty,
        HasTag,
        LinksTo,
        InFolder,
        #[default]
        Unsupported,
    }

    pub enum SmartCompareOp {
        Eq,
        Ne,
        Gt,
        Gte,
        Lt,
        Lte,
    }

    #[derive(Default)]
    pub enum SmartContainsMode {
        #[default]
        Any,
        All,
    }

    /// The calendar unit of a relative-date rule ("in the last N …").
    pub enum SmartDurationUnit {
        Days,
        Weeks,
        Months,
        Years,
    }

    /// A date relative to today: `amount`×`unit` into the past (default) or the
    /// future (`future: true`) — "started in the last 90 days", "airing in the
    /// next 2 weeks". On `file.mtime` rules it is relative to `now()` instead.
    #[derive(Copy, PartialEq, Eq)]
    pub struct SmartRelativeDate {
        pub amount: u32,
        pub unit: SmartDurationUnit,
        #[serde(default)]
        pub future: bool,
    }

    /// One smart-list criterion. Which of the optional members apply depends on
    /// `kind`:
    ///
    /// - `compare` — `field`, `op`, and exactly one of `value`/`number`/`boolean`/
    ///   `date` (ISO `YYYY-MM-DD`)/`relative`.
    /// - `contains` — `field`, `values` (with `mode`, default any-of).
    /// - `startsWith` / `endsWith` — `field`, `values[0]`.
    /// - `isEmpty` — `field` (`negated: true` reads as "has a value").
    /// - `hasTag` — `values` (any listed tag).
    /// - `linksTo` — `values[0]`: an entity basename/path the note must link to.
    ///   An optional `field` scopes it to one relation field ("studio links to X"
    ///   rather than "links to X anywhere").
    /// - `inFolder` — `values[0]`: a vault-relative folder.
    /// - `unsupported` — `raw` only; preserved verbatim, ignored by evaluation.
    ///
    /// `field` is a frontmatter key, or the special `file.name` / `file.mtime`.
    #[derive(Default)]
    pub struct SmartFilterRule {
        pub kind: SmartFilterRuleKind,
        opt field: String,
        /// Logical negation of the rule (supported on every kind but `compare`,
        /// where the operator itself expresses it).
        #[serde(default)]
        pub negated: bool,
        opt op: SmartCompareOp,
        vec values: String,
        opt mode: SmartContainsMode,
        opt value: String,
        opt number: f64,
        opt boolean: bool,
        /// An absolute date literal, ISO `YYYY-MM-DD`.
        opt date: String,
        opt relative: SmartRelativeDate,
        /// `kind = unsupported`: the construct's raw YAML, round-tripped verbatim.
        opt raw: String,
    }

    /// A nested rule group — one level deep only (see the module note above).
    #[derive(Default)]
    pub struct SmartFilterSubgroup {
        #[serde(default)]
        #[schemars(!default)]
        pub conjunction: SmartFilterConjunction,
        #[serde(default)]
        pub rules: Vec<SmartFilterRule>,
    }

    /// A smart list's criteria: a conjunction over rules and (one level of)
    /// subgroups. The type scope is *not* in here — it rides separately as
    /// `scope` on the detail/requests and the server maintains its
    /// `file.inFolder(...)` atom.
    #[derive(Default)]
    pub struct SmartFilterGroup {
        #[serde(default)]
        #[schemars(!default)]
        pub conjunction: SmartFilterConjunction,
        #[serde(default)]
        pub rules: Vec<SmartFilterRule>,
        vec groups: SmartFilterSubgroup,
    }

    /// The app layout of one smart-list view: `list` ⇔ a Bases `table` view,
    /// `grid` ⇔ a Bases `cards` view.
    pub enum SmartViewLayout {
        List,
        Grid,
    }

    /// One sort key of a smart-list view. `property` is a Bases property
    /// reference: `note.<field>`, `file.name`, or `file.mtime`.
    pub struct SmartSortSpec {
        pub property: String,
        pub direction: crate::types::SortDirection,
    }

    /// One view of a smart list — a named tab with its own layout, extra filters
    /// (AND-ed with the global criteria), sort, and result limit.
    pub struct SmartListView {
        pub name: String,
        pub layout: SmartViewLayout,
        opt filters: SmartFilterGroup,
        vec sort: SmartSortSpec,
        opt limit: u32,
        /// Cards image property reference (grid views), e.g. `note.cover`.
        opt image: String,
    }

    /// A smart list's full editable state. `warnings` lists every construct in
    /// the underlying `.base` file that the app ignores (unsupported filters,
    /// views, sorts) — all of it preserved on save.
    pub struct SmartListDetail {
        pub show_on_home: bool,
        pub id: String,
        pub name: String,
        pub path: String,
        /// The entity type this list is scoped to, when the file carries the
        /// recognized `file.inFolder(<type folder>)` idiom; `null` = all types.
        opt scope: String,
        pub filters: SmartFilterGroup,
        pub views: Vec<SmartListView>,
        vec warnings: String,
        pub revision: String,
    }

    pub struct CreateSmartListRequest {
        pub name: String,
        /// Entity type id to scope the new list to (writes the `file.inFolder`
        /// atom and derives the grid view's cover image from the type's schema).
        opt scope: String,
    }

    /// Full rewrite of a smart list's criteria and views. Constructs the editor
    /// doesn't model (`unsupported` rules, non-table/cards views, unknown YAML
    /// keys) are preserved server-side.
    pub struct UpdateSmartListRequest {
        pub revision: String,
        opt scope: String,
        opt filters: SmartFilterGroup,
        #[serde(default)]
        pub views: Vec<SmartListView>,
        opt rename_to: String,
    }

    /// Changes only Home visibility, preserving the list's rules and views.
    pub struct SetSmartListHomeRequest {
        pub revision: String,
        pub show_on_home: bool,
    }

    pub struct SmartListSuggestion {
        pub id: String,
        pub name: String,
        #[serde(rename = "type")]
        pub entity_type: String,
        opt existing_list_id: String,
        pub show_on_home: bool,
    }

    pub struct SmartListSuggestionsResponse {
        pub suggestions: Vec<SmartListSuggestion>,
    }

    pub struct CreateSuggestedSmartListsRequest {
        /// Omitted creates all suggestions; an empty array creates none.
        opt suggestion_ids: Vec<String>,
        opt language: String,
    }

    pub struct CreateSuggestedSmartListsResponse {
        pub lists: Vec<SmartListDetail>,
    }

    /// Evaluates an unsaved smart-list definition — the live preview while the
    /// rule builder is open. Returns the standard entity page shape.
    pub struct SmartListPreviewRequest {
        opt scope: String,
        opt filters: SmartFilterGroup,
        vec sort: SmartSortSpec,
        opt limit: u32,
        opt page: f64,
        opt page_size: f64,
        opt title_language: String,
        /// Free-text search within the criteria's matches (titles, summary, path).
        /// With no explicit `sort`, matches are ranked by relevance — this is how
        /// the library's browse-and-search works, since browsing *is* an unsaved
        /// smart list.
        opt q: String,
        /// Today's date (`YYYY-MM-DD`), the client's **local** date, so `today()`
        /// date criteria are judged against the user's day rather than the host's
        /// clock. Falls back to the host's local date.
        opt today: String,
    }

    pub struct AssetDownloadRequest {
        pub revision: String,
        /// Restrict to these field names; when omitted, all image fields with remote
        /// URLs are downloaded.
        opt fields: Vec<String>,
    }

    pub enum AssetDownloadStatus {
        Downloaded,
        Skipped,
        Failed,
    }

    pub struct AssetDownloadItemResult {
        pub field: String,
        pub status: AssetDownloadStatus,
        /// Source URL that was downloaded (or attempted).
        opt source_url: String,
        /// Vault-relative local path written on success.
        opt path: String,
        /// Why the item was skipped or failed.
        opt message: String,
        /// True when an existing file referenced by another entity forced a
        /// disambiguated filename.
        #[serde(default, skip_serializing_if = "is_false")]
        pub conflict_resolved: bool,
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

dto! {
    pub struct AssetDownloadResponse {
        pub entity: Entity,
        pub results: Vec<AssetDownloadItemResult>,
    }

    pub struct AssetDownloadJobRequest {
        /// Restrict the batch to one entity type; when omitted, the whole library.
        opt entity_type: String,
    }

    /// A batch job's lifecycle. `Queued`, `Running`, and `Cancelling` mean a worker
    /// is still live (and the job still occupies the single download slot); the
    /// worker owns every terminal transition. `Failed` means the job could not run
    /// at all, for example because the library failed to load.
    pub enum AssetDownloadJobStatus {
        Queued,
        Running,
        Cancelling,
        Completed,
        Failed,
        Cancelled,
    }
}

impl AssetDownloadJobStatus {
    /// Whether a worker is queued, running, or still stopping. Admission control
    /// and polling must use this rather than "not terminal", so a cancel cannot
    /// release the one-job-at-a-time slot before the previous worker exits.
    pub fn is_busy(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Cancelling)
    }
}

dto! {
    pub struct AssetDownloadJobError {
        pub entity_id: String,
        pub entity_title: String,
        pub message: String,
    }

    pub struct AssetDownloadJob {
        pub id: String,
        pub status: AssetDownloadJobStatus,
        /// Human-readable scope, e.g. `all` or `type:anime`.
        pub scope: String,
        pub total: u32,
        pub processed: u32,
        pub downloaded: u32,
        pub failed: u32,
        pub skipped: u32,
        vec errors: AssetDownloadJobError,
        pub started_at: String,
        opt finished_at: String,
    }

    pub struct AssetDownloadJobListResponse {
        pub jobs: Vec<AssetDownloadJob>,
    }

    /// One remote image awaiting download, returned by the `plan` endpoint so a host
    /// (e.g. iOS) can fetch it itself — via a background `URLSession` — instead of
    /// having the core download it through `reqwest`.
    pub struct AssetDownloadPlanItem {
        pub entity_id: String,
        pub entity_title: String,
        pub entity_type: String,
        pub field: String,
        /// For image-list fields, the element's URL (used to derive a stable
        /// filename); absent for single image fields.
        opt list_key: String,
        pub source_url: String,
        /// Entity revision at plan time (advisory; ingest re-reads the entity).
        pub revision: String,
    }

    pub struct AssetDownloadPlan {
        /// Human-readable scope, e.g. `all` or `type:anime`.
        pub scope: String,
        pub items: Vec<AssetDownloadPlanItem>,
    }

    /// Hands the core one externally-downloaded image to validate, place under the
    /// vault, and write into a single frontmatter field.
    pub struct AssetIngestRequest {
        pub field: String,
        /// Present iff `field` is an image-list field; the list element's URL.
        opt list_key: String,
        pub source_url: String,
        /// Absolute host path of the file the client already downloaded. The core
        /// reads it directly (like `indexCacheDir`) and deletes it afterward.
        pub source_path: String,
        /// Content-Type the host observed, used as an image sniff hint.
        opt content_type: String,
        /// Optional expected entity revision, checked against fresh bytes under the
        /// content mutation lock. Omit for source-URL-conditional background merges.
        opt revision: String,
    }

    pub struct AssetIngestResponse {
        pub entity: Entity,
        pub result: AssetDownloadItemResult,
    }

    /// Places raw image bytes a web/desktop client picked from the device under the
    /// entity's asset directory. Unlike download/ingest, the core only *places* the
    /// file and returns its vault-relative path — it does not rewrite frontmatter.
    /// The editor stages that path into its draft and persists it on the normal save.
    pub struct AssetUploadRequest {
        pub field: String,
        /// Reserved for callers; the core derives a stable content-hash key for
        /// image-list elements regardless.
        opt list_key: String,
        /// The image bytes, base64-encoded (standard alphabet).
        pub data_base64: String,
        /// Client-observed Content-Type, used as an image-type/extension hint.
        opt content_type: String,
        /// Original filename, used only as an extension fallback.
        opt filename: String,
    }

    pub struct AssetUploadResponse {
        /// Vault-relative path of the placed asset.
        pub path: String,
        /// Whether the destination collided with another entity's asset and was
        /// disambiguated.
        pub conflict_resolved: bool,
    }

    pub struct ExternalProviderSummary {
        pub id: String,
        pub label: String,
        pub enabled: bool,
        /// Whether the provider supports free-text search (vs. URL/ID resolution only).
        pub search_supported: bool,
        /// Why the provider is disabled (no mapping, missing credentials, …). Absent
        /// when the provider is enabled.
        opt reason: String,
        /// Set when this provider was queried but its request failed, so the UI can
        /// surface "search failed" instead of silently implying zero results. One
        /// failing provider never fails the whole search.
        opt error: String,
    }

    pub struct ExternalCandidate {
        pub provider: String,
        pub source_id: String,
        pub url: String,
        pub title: String,
        opt original_title: String,
        opt brief: String,
        opt cover_url: String,
        #[serde(default)]
        pub titles: std::collections::BTreeMap<String, String>,
        #[serde(default)]
        pub metadata: Map<String, Value>,
        /// Set on free-text search results, which providers return deliberately
        /// thin: before the candidate is reviewed, applied, or quick-added, the
        /// server re-resolves its full detail (once — the flag is cleared then).
        /// Clients pass it back unchanged with the candidate.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub needs_detail: bool,
    }

    /// One field's value resolved from a candidate against the entity-type schema.
    /// The core does the schema-driven mapping (field-type normalization, list vs
    /// scalar, `externalRef`→url, date→season) so every runtime applies identical
    /// values; clients add only the human-facing label.
    pub struct MappedFieldValue {
        pub field: String,
        /// The resolved value: a scalar for scalar fields, an array for list fields.
        pub value: Value,
        /// The external source (provider id) the value came from.
        pub source: String,
        /// The provider field the value was read from. Absent for an `externalRef`
        /// field (its value is the candidate URL, not a metadata field).
        opt external_field: String,
        /// Whether the resolved value carries content (drives default selection).
        pub has_value: bool,
    }

    /// A body-section heading filled from a candidate's metadata, pre-rendered to
    /// Markdown. Clients merge it into the entity body (replace/append by heading).
    pub struct MappedBodySection {
        /// Stable selection key (`heading:source:field`).
        pub key: String,
        pub heading: String,
        pub source: String,
        pub external_field: String,
        pub markdown: String,
        pub has_value: bool,
    }

    /// A library entity a candidate already resolves to, via one of the entity's
    /// `externalRef` fields matching the candidate's provider + URL/id. Lets the UI
    /// mark a result "in library" and link straight to it instead of re-adding.
    pub struct ExistingEntityRef {
        pub id: String,
        pub title: String,
    }

    /// A search result: the raw candidate plus its schema-resolved field and body
    /// previews for a specific entity type.
    pub struct ExternalMatch {
        /// The entity type this candidate was resolved against. Always set — with a
        /// concrete `type` it echoes that type; in cross-type (`all`) search it is the
        /// type whose schema produced these field/body previews.
        pub entity_type: String,
        pub candidate: ExternalCandidate,
        vec fields: MappedFieldValue,
        vec body_sections: MappedBodySection,
        /// The existing library entity this candidate already maps to, if any.
        opt existing: ExistingEntityRef,
    }

    pub struct ExternalSearchResponse {
        pub providers: Vec<ExternalProviderSummary>,
        pub items: Vec<ExternalMatch>,
    }

    /// Review a chosen candidate against an existing entity: the core re-resolves
    /// the candidate's schema mapping and returns, per field and body section, the
    /// incoming and current values plus the default selection policy. The client
    /// renders toggles from this and passes the confirmed keys to the apply
    /// endpoint — the policy and the Markdown section comparison live here so every
    /// runtime reviews a match identically.
    pub struct ExternalReviewRequest {
        pub candidate: ExternalCandidate,
        /// The viewer's language preference (including script subtags), used when
        /// resolving full provider details for a search candidate.
        opt language: String,
    }

    /// One frontmatter field of a reviewed candidate, with its default selection.
    /// `selected`/`locked` follow the shared policy: a valueless or no-op entry is
    /// locked off, the external ref is locked on, an empty target defaults on, and a
    /// populated target defaults off so hand-entered metadata is only overwritten by
    /// an explicit choice.
    pub struct ExternalReviewField {
        pub field: String,
        /// The incoming (schema-resolved) value.
        pub value: Value,
        /// The entity's current value for this field. Absent when the field is unset.
        #[serde(default, skip_serializing_if = "Value::is_null")]
        pub current: Value,
        pub source: String,
        /// Absent for an `externalRef` field (see [`MappedFieldValue::external_field`]).
        opt external_field: String,
        pub has_value: bool,
        pub selected: bool,
        pub locked: bool,
    }

    /// One body section of a reviewed candidate. A section absent from the body
    /// defaults on; one whose current content already matches is locked off; a
    /// differing existing section defaults off but stays editable.
    pub struct ExternalReviewSection {
        /// Stable selection key (`heading:source:field`), as on [`MappedBodySection`].
        pub key: String,
        pub heading: String,
        pub source: String,
        pub external_field: String,
        pub markdown: String,
        pub has_value: bool,
        pub selected: bool,
        pub locked: bool,
        /// Whether the heading already exists in the body — applying replaces its
        /// content; otherwise a new section is appended.
        pub exists: bool,
    }

    pub struct ExternalReviewResponse {
        /// The entity type the candidate was resolved against.
        pub entity_type: String,
        pub candidate: ExternalCandidate,
        pub fields: Vec<ExternalReviewField>,
        pub sections: Vec<ExternalReviewSection>,
    }

    /// Apply a reviewed candidate to an existing entity. The core re-resolves the
    /// candidate server-side (it never trusts client-mapped values), merges the
    /// selected fields into frontmatter, and splices each selected body section
    /// under its heading (replacing existing content, appending a new `##` section
    /// otherwise). Revision-guarded like every entity write.
    pub struct ExternalApplyRequest {
        pub revision: String,
        pub candidate: ExternalCandidate,
        /// The viewer's language preference (including script subtags), used when
        /// resolving full provider details for a search candidate.
        opt language: String,
        /// Field keys to apply, from the review's `fields`.
        #[serde(default)]
        pub fields: Vec<String>,
        /// Body-section keys to apply, from the review's `sections`.
        #[serde(default)]
        pub sections: Vec<String>,
    }
}

// ---- Batch import ----------------------------------------------------------
//
// Import a user's library from an external service (public profile) or a file
// export (CSV) into vault entities. A `plan` job fetches and resolves items
// against the same "in library" dedup quick capture uses; a `commit` job then
// creates the approved entities through the quick-add primitives (schema
// mapping, atomic write, episode import). See `manual/content/reference/external.md`.

dto! {
    /// How an import source receives its input.
    pub enum ImportInputKind {
        // Plain `//` comments (see `FieldType`): keep this a flat string enum so
        // swift-openapi-generator renders proper cases.
        //
        // A public profile fetched by username/id.
        Profile,
        // A file export pasted as text (CSV).
        Csv,
    }

    /// One selectable import source in the catalog.
    pub struct ImportSourceCatalogItem {
        pub id: String,
        pub label: String,
        pub input: ImportInputKind,
        /// Human label for the input field ("Bangumi username", "Yamtrack CSV export").
        pub input_label: String,
        /// Provider ids this source resolves items to.
        pub providers: Vec<String>,
        vec credentials: ExternalProviderCredentialField,
        pub available: bool,
        opt unavailable_reason: String,
    }

    pub struct ImportSourceCatalogResponse {
        pub sources: Vec<ImportSourceCatalogItem>,
    }

    /// Input for a source fetch: a username (profile sources) or the pasted text of
    /// a CSV export (CSV sources). CSV arrives as a string field, not multipart, so
    /// the generated clients and the iOS in-process tunnel stay trivial.
    #[derive(Default)]
    pub struct ImportInput {
        opt username: String,
        opt csv_text: String,
        /// The viewer's language preference (request context, not user-entered),
        /// used to localize review-list display titles where the source distinguishes
        /// languages (e.g. Bangumi's `name`/`name_cn`). Mirrors the external-search
        /// `language` param. Optional; absent falls back to the source default.
        opt language: String,
    }

    pub struct CreateImportJobRequest {
        pub source: String,
        pub input: ImportInput,
    }

    pub enum ImportJobStatus {
        Queued,
        Fetching,
        Planned,
        Committing,
        Completed,
        Cancelled,
        Failed,
    }

    /// A planned item's disposition against the resident library.
    pub enum ImportPlanItemState {
        // Already in the library (loose "in library" match) — skipped, linked.
        Exists,
        // Resolvable to a target type — will be created on commit.
        WillCreate,
        // Needs manual resolution (`review_reason` says why) — not created by default.
        NeedsReview,
    }

    /// Why a planned item needs manual review.
    pub enum ImportReviewReason {
        // The source exposed no supported provider id for this item.
        NoSupportedId,
        // No entity type maps the item's provider + bucket.
        NoTypeMatch,
        // A duplicate of another item in the same import (merged away).
        DuplicateInBatch,
        // The resolving provider is unavailable (missing credentials).
        ProviderUnavailable,
    }

    /// A source "bucket" (the provider's own media kind, e.g. Bangumi `anime`) and
    /// the entity types it can map to. One candidate type is auto-selected; several
    /// leave `selected_type` empty for the user to pick.
    pub struct ImportPlanBucket {
        pub bucket: String,
        pub provider: String,
        pub candidate_types: Vec<String>,
        opt selected_type: String,
    }

    /// The user data resolved for a planned item, summarized for the review UI.
    #[derive(Default)]
    pub struct ImportPlanUserData {
        opt status: CanonicalStatus,
        opt score10: f64,
        opt watched_count: u32,
        opt started: String,
        opt completed: String,
        pub has_notes: bool,
    }

    pub struct ImportPlanItem {
        pub index: u32,
        pub title: String,
        pub provider: String,
        opt ref_url: String,
        pub bucket: String,
        pub state: ImportPlanItemState,
        opt existing: ExistingEntityRef,
        opt review_reason: ImportReviewReason,
        pub user_data: ImportPlanUserData,
    }

    pub struct ImportPlan {
        pub buckets: Vec<ImportPlanBucket>,
        pub items: Vec<ImportPlanItem>,
    }

    /// Opaque, versioned core-owned review state for an in-process host's private
    /// durable journal. Contains normalized source data, including private notes.
    /// Hosts must preserve this string intact and exclude it from backups/logs.
    /// It is not a commit authorization and cannot restore an executing job.
    pub struct ImportPlanSnapshot {
        pub snapshot: String,
    }

    /// A batch import job. Native hosts can persist execution checkpoints outside
    /// the vault. `plan` is populated once `status` reaches `planned`.
    pub struct ImportJob {
        pub id: String,
        pub source: String,
        pub status: ImportJobStatus,
        /// Execution is suspended or was interrupted. Resume explicitly; status keeps
        /// the phase so a committed import never falls back into review.
        #[serde(default)]
        pub paused: bool,
        pub total: u32,
        pub processed: u32,
        pub created: u32,
        pub skipped: u32,
        pub needs_review: u32,
        pub failed: u32,
        /// Present once the post-create episode-enrichment phase starts: how many
        /// created entities will have their episodes fetched, and how many are done.
        /// One provider fetch per entity, so on big imports this phase outlasts the
        /// create phase — clients show it as its own progress instead of sitting on
        /// a full `processed`/`total` bar while the job is still `committing`.
        opt episodes_total: u32,
        opt episodes_processed: u32,
        vec errors: String,
        pub started_at: String,
        opt finished_at: String,
        opt plan: ImportPlan,
    }

    pub struct ImportJobListResponse {
        pub jobs: Vec<ImportJob>,
    }

    pub enum ImportDecisionAction {
        Create,
        Skip,
    }

    /// A per-item override applied at commit: force a create/skip, choose a target
    /// type (for ambiguous buckets), or supply a hand-picked candidate for a
    /// `needsReview` item.
    pub struct ImportDecision {
        pub index: u32,
        pub action: ImportDecisionAction,
        opt type_override: String,
        opt candidate_override: ExternalCandidate,
    }

    pub struct ImportCommitOptions {
        pub import_user_data: bool,
        pub import_episodes: bool,
        pub mark_progress: bool,
    }

    pub struct CommitImportJobRequest {
        /// Bucket → chosen entity type id, for buckets with multiple candidate types.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        pub types: std::collections::BTreeMap<String, String>,
        vec decisions: ImportDecision,
        pub options: ImportCommitOptions,
    }

    /// Year-over-year activity: a year × month matrix of dated entities, filterable
    /// by type. Backs the statistics heatmap + per-year totals. (Browsing dated
    /// entities by period lives in the calendar's year/season views; this is the
    /// at-a-glance cross-year comparison.)
    pub struct AnalyticsActivity {
        /// Distinct entities with at least one parseable date.
        pub total_dated: usize,
        /// Type filter options (types that have dated entities), most first.
        pub types: Vec<AnalyticsActivityType>,
        /// Per-year rows, most recent year first.
        pub years: Vec<AnalyticsActivityYear>,
    }

    pub struct AnalyticsActivityType {
        pub id: String,
        pub label: String,
        pub total: usize,
    }

    pub struct AnalyticsActivityYear {
        pub year: i32,
        /// Dated occurrences in the year across all types.
        pub total: usize,
        /// Twelve monthly counts (Jan..Dec) across all types. Year-only dates count
        /// toward `total` but not toward any month bucket.
        pub months: Vec<u32>,
        /// Per-type monthly breakdown, for the type filter.
        pub by_type: Vec<AnalyticsActivityYearType>,
    }

    pub struct AnalyticsActivityYearType {
        pub type_id: String,
        pub total: usize,
        /// Twelve monthly counts (Jan..Dec) for this type within the year.
        pub months: Vec<u32>,
    }

    pub struct AnalyticsDataQuality {
        pub missing_cover: Vec<EntitySummary>,
        pub missing_external_refs: Vec<EntitySummary>,
        pub isolated: Vec<EntitySummary>,
    }

    pub struct CleanupQueueSummary {
        /// Stable machine id (e.g. `missing-cover`); the client localizes the display
        /// label from this. The core intentionally emits no English queue text.
        pub id: String,
        pub remaining: usize,
        pub total: usize,
    }
}

dto! {
    pub struct CleanupUnresolvedRelation {
        pub source: EntitySummary,
        pub relation: Relation,
    }

    pub struct CleanupQueuesResponse {
        pub generated_at: String,
        pub queues: Vec<CleanupQueueSummary>,
        pub missing_cover: Vec<EntitySummary>,
        pub missing_external_refs: Vec<EntitySummary>,
        pub isolated: Vec<EntitySummary>,
        /// Entities whose local cover path points to a file that no longer exists.
        pub broken_assets: Vec<EntitySummary>,
        pub unresolved_relations: Vec<CleanupUnresolvedRelation>,
        /// Entities whose canonical status contradicts a dated field: a `completed`
        /// entity with a completion/event date in the *future* (impossible), or a still
        /// -`planning` entity whose *event* date has already passed (a missed event you
        /// probably forgot to update). Date-relative, so computed against the client's
        /// local `today`.
        pub status_mismatch: Vec<EntitySummary>,
        /// Entities whose filename collides with another entity's after wikilink
        /// normalization (NFC, case-insensitive, last path segment). Such names are
        /// ambiguous targets for `[[wikilinks]]` — a bare `[[Name]]` resolves to only
        /// one of them — so they're surfaced for renaming. Grouped so colliding
        /// entries sit adjacent.
        pub duplicate_filenames: Vec<EntitySummary>,
    }

    pub struct AnalyticsTotals {
        pub entities: usize,
        pub relations: usize,
        pub unresolved_relations: usize,
        pub dated_entities: usize,
        pub connected_entities: usize,
    }

    pub struct AnalyticsDistributions {
        pub by_type: Vec<TypeCount>,
        pub by_relation_field: Vec<Count>,
        pub by_source_target_type: Vec<Count>,
    }

    pub struct AnalyticsResponse {
        pub generated_at: String,
        pub totals: AnalyticsTotals,
        pub distributions: AnalyticsDistributions,
        pub activity: AnalyticsActivity,
        pub data_quality: AnalyticsDataQuality,
    }
}

dto! {
    /// One year of the library, retold: what was finished, started, attended,
    /// watched, and written about, derived entirely from schema roles (`dateRole`,
    /// `enumRole: status`, `rating` fields, episode `✅` dates, daily-note links).
    /// No field is read by name. See [`crate::year_in_review`] for the rules.
    pub struct YearInReviewResponse {
        pub generated_at: String,
        /// The year this review covers.
        pub year: i32,
        /// Every year with at least one recorded activity, most recent first — the
        /// year picker's options. May not contain `year` when an empty year was asked
        /// for explicitly.
        pub available_years: Vec<i32>,
        /// Set while the year is still running: the review covers activity up to and
        /// including this date (the client's local today).
        opt through: String,
        pub totals: YearInReviewTotals,
        /// The same totals for the year before, when that year has any activity —
        /// for "up from last year" comparisons.
        opt previous_totals: YearInReviewTotals,
        /// Twelve monthly rows, January first.
        pub months: Vec<YearInReviewMonth>,
        /// Every day with day-precise activity, ascending. Days without any are
        /// omitted. Values that only name a month or season count toward `months`
        /// and `totals`, never toward a day.
        pub days: Vec<YearInReviewDay>,
        /// Entity-days per weekday, Monday first (seven values).
        pub weekdays: Vec<usize>,
        /// The longest run of consecutive active days.
        opt longest_streak: YearInReviewStreak,
        /// The day with the most distinct entities touched (earliest on a tie).
        opt busiest_day: YearInReviewBusiestDay,
        /// Per-type breakdown, in schema order; types with no activity are omitted.
        pub by_type: Vec<YearInReviewTypeStat>,
        /// Everything finished or attended this year, in date order (at most
        /// [`crate::year_in_review::COMPLETED_LIMIT`]). `totals.completed` counts
        /// only the finishes, and is exact.
        pub completed: Vec<YearInReviewCompletion>,
        /// The highest-rated entities you engaged with this year. Ratings are only
        /// compared on one scale: the most common one among this year's ratings.
        pub top_rated: Vec<YearInReviewRated>,
        /// The mean rating on that same scale.
        opt rating_average: YearInReviewRatingAverage,
        /// Entities by distinct daily-note days that mention them.
        pub most_mentioned: Vec<YearInReviewEntityCount>,
        /// Entities by episodes/tracks completed this year.
        pub most_episodes: Vec<YearInReviewEntityCount>,
        /// The most episodes of a single entity completed on one day (two or more).
        opt biggest_binge: YearInReviewBinge,
        /// Of the entities finished this year with a day-precise start, the one that
        /// took the longest from start to finish…
        opt longest_journey: YearInReviewJourney,
        /// …and the one that took the least.
        opt quickest_finish: YearInReviewJourney,
        /// How the entities started this year stand now, by canonical status.
        pub started_outcomes: CanonicalStatusCounts,
        /// Engaged entities by the decade of their `planning`-role (release) date,
        /// oldest decade first.
        pub release_decades: Vec<YearInReviewDecade>,
        /// Engaged entities whose release date falls in this same year.
        pub new_releases: usize,
        /// The engaged entity with the earliest release year.
        opt oldest_release: YearInReviewRelease,
        /// The most common tags across engaged entities.
        pub top_tags: Vec<Count>,
    }

    #[derive(Copy, Default, Eq, PartialEq)]
    pub struct YearInReviewTotals {
        /// Distinct entities with any activity, daily-note mentions included.
        pub touched: usize,
        /// Distinct entities with a `completed`-role date in the year.
        pub completed: usize,
        /// Distinct entities with a `started`-role date in the year.
        pub started: usize,
        /// Distinct entities with an attended `event`-role date in the year (the
        /// date has passed and the status is neither planning nor dropped).
        pub events: usize,
        /// Episodes/tracks with a completion (`✅`) date in the year.
        pub episodes: usize,
        /// Distinct daily-note days that link at least one entity.
        pub journal_days: usize,
        /// Distinct days with any day-precise activity.
        pub active_days: usize,
    }

    #[derive(Copy, Default, Eq, PartialEq)]
    pub struct YearInReviewMonth {
        pub completed: usize,
        pub started: usize,
        pub events: usize,
        pub episodes: usize,
        /// Entity mentions in that month's daily notes (one per entity per day).
        pub journal: usize,
    }

    pub struct YearInReviewDay {
        /// `YYYY-MM-DD`.
        pub date: String,
        /// Distinct entities touched that day.
        pub count: usize,
    }

    pub struct YearInReviewStreak {
        pub days: usize,
        pub start: String,
        pub end: String,
    }

    pub struct YearInReviewBusiestDay {
        pub date: String,
        pub count: usize,
        /// The entities touched that day (at most eight).
        pub entities: Vec<EntitySummary>,
    }

    pub struct YearInReviewTypeStat {
        pub id: String,
        pub label: String,
        opt icon: String,
        pub touched: usize,
        pub completed: usize,
        pub started: usize,
        pub events: usize,
        pub episodes: usize,
    }

    pub struct YearInReviewCompletion {
        pub entity: EntitySummary,
        /// Whether this is an event attended this year, dated by its `event`-role
        /// date, rather than a finish. An entity with both is listed as a finish.
        pub attended: bool,
        /// The completion (or event) date when it is day-precise (`YYYY-MM-DD`).
        opt date: String,
        /// The completion (or event) month (1–12), when the value names one.
        opt month: u32,
        /// The entity's first rating that carries a value.
        opt rating: EntityRating,
    }

    pub struct YearInReviewRated {
        pub entity: EntitySummary,
        pub rating: EntityRating,
    }

    pub struct YearInReviewRatingAverage {
        pub value: f64,
        /// The shared scale, when the rating fields declare one.
        opt max: f64,
        pub count: usize,
    }

    pub struct YearInReviewEntityCount {
        pub entity: EntitySummary,
        pub count: usize,
    }

    pub struct YearInReviewBinge {
        pub entity: EntitySummary,
        pub date: String,
        pub count: usize,
    }

    pub struct YearInReviewJourney {
        pub entity: EntitySummary,
        pub started: String,
        pub completed: String,
        /// Whole days from start to finish (`0` = finished the day it started).
        pub days: i64,
    }

    pub struct YearInReviewDecade {
        /// The decade's first year (`1990` for the 1990s).
        pub decade: i32,
        pub count: usize,
    }

    pub struct YearInReviewRelease {
        pub entity: EntitySummary,
        pub year: i32,
    }

    pub struct CalendarFilters {
        #[serde(rename = "type")]
        opt entity_type: String,
    }

    pub struct CalendarResponse {
        pub generated_at: String,
        pub year: i32,
        pub month: u32,
        pub filters: CalendarFilters,
        pub days: Vec<CalendarDay>,
    }

    /// Logs an activity to the day's daily note, and — for a `started`/`completed`
    /// log — stamps the matching frontmatter date field. Episode watching is a
    /// separate concern (`/episodes/watch`); logging never reads or writes the
    /// episode list.
    pub struct LogActivityRequest {
        /// `add` (default) records the activity; `remove` is its exact inverse.
        opt op: LogOp,
        /// The entity's current revision — required whenever the log mutates the
        /// entity: a `started`/`completed` log that stamps a `dateRole` field or flips
        /// a mapped `enumRole: status` field. Ignored for a daily-note-only log.
        opt revision: String,
        /// The log's date (`YYYY-MM-DD`), **required** — the client supplies the user's
        /// local date, so the server never assumes "today" in UTC and past actions can
        /// be logged.
        opt date: String,
        /// Whether this records progress, a start, or a completion. Drives the
        /// frontmatter date-stamp; does not affect the daily-note line.
        opt kind: LogKind,
        /// Freeform text for the `{note}` token.
        opt note: String,
    }

    #[derive(Default)]
    pub enum LogKind {
        #[default]
        Progress,
        Started,
        Completed,
    }

    /// Availability for the activity sheet. `progress` records a journal entry;
    /// it does not increment numeric fields or mark episodes watched.
    pub struct LogActions {
        pub kinds: Vec<LogKind>,
        pub writes_note: bool,
    }

    #[derive(Default)]
    pub enum LogOp {
        #[default]
        Add,
        Remove,
    }

    pub struct LogActivityResponse {
        pub dry_run: bool,
        /// The daily note the line was (or would be) written to.
        opt note_path: String,
        /// The note doesn't exist yet and would be created (from the template).
        pub note_will_be_created: bool,
        /// The heading the line is written under.
        opt section: String,
        /// The rendered line.
        opt line: String,
        /// `add`: the exact line is already in the section, so nothing was written.
        pub line_already_present: bool,
        /// `remove`: whether the exact line was found (and removed). `None` on `add`.
        opt line_matched: bool,
        /// The date field this log stamped (`add`) or cleared (`remove`) on the entity.
        opt will_stamp_date: StampedDate,
        /// The status this log flips the entity to. Present only for an `add` of a
        /// `started`/`completed` log when the type has a mapped `enumRole: status`
        /// field and the flip is a promotion (never a demotion, never from `dropped`).
        /// Always `None` on `remove` — a status flip has no safe inverse, so removing a
        /// log deliberately leaves status untouched.
        opt will_flip_status: FlippedStatus,
        /// The refreshed entity detail when the log mutated the entity (a date stamp or
        /// a status flip). `None` on a daily-note-only log or a dry run.
        opt entity: EntityDetailResponse,
    }

    pub struct StampedDate {
        pub field: String,
        pub value: String,
    }

    /// The status field, the value written, and the canonical it represents, for a
    /// log that flips the entity's status.
    pub struct FlippedStatus {
        pub field: String,
        pub value: String,
        pub canonical: CanonicalStatus,
    }
}
