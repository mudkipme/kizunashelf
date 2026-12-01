import { plural } from "@lingui/core/macro";
import { Trans, useLingui } from "@lingui/react/macro";
import { useQueryClient } from "@tanstack/react-query";
import { SaveIcon } from "lucide-react";
import { type Ref, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { toast } from "sonner";

import { errorMessage, isConflictError } from "@/api/client";
import { settingsConfigQuery } from "@/api/queries";
import { saveSettingsConfig } from "@/api/settings";
import { addSuggestedSmartLists } from "@/api/smart-lists";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useLanguagePreference } from "@/lib/language";
import type { AppConfig, ExternalProviderCatalog, Language, VaultConfig } from "@/types/api";

import {
  EmptyConfigLine,
  OptionalToggle,
  PathField,
  SettingsSection,
  TextField,
} from "./settings-controls";
import { DailyNotesEditor } from "./settings-daily-notes";
import { TypesSection } from "./settings-dialogs";
import {
  cleanVaultConfig,
  defaultAliases,
  defaultDailyNotes,
  defaultTags,
  joinPath,
  normalizeVaultConfig,
} from "./settings-model";
import type { SettingsEditorHandle } from "./settings-shared";

type SettingsEditorProps = {
  ref?: Ref<SettingsEditorHandle>;
  onSavingChange?: (saving: boolean) => void;
  vaultConfigPath?: string;
  initialApp?: AppConfig | null;
  initialVault?: VaultConfig | null;
  initialRevision?: string | null;
  providerCatalog?: ExternalProviderCatalog;
  /** Title-language options from the core (`GET /api/languages`). */
  languages?: Language[];
  onboarding?: boolean;
  /** When false, the schema is read-only (server enforces it too). */
  settingsWritable?: boolean;
  /** Reports whether the form holds unsaved edits (differs from the saved schema). */
  onDirtyChange?: (dirty: boolean) => void;
  onBack?: () => void;
  onSaved?: () => void;
};

export function SettingsEditor({
  ref,
  onSavingChange,
  vaultConfigPath,
  initialApp,
  initialVault,
  initialRevision,
  providerCatalog,
  languages = [],
  onboarding = false,
  settingsWritable = true,
  onDirtyChange,
  onBack,
  onSaved,
}: SettingsEditorProps) {
  const { t } = useLingui();
  const queryClient = useQueryClient();
  const language = useLanguagePreference();
  // The editor edits the vault config (the schema) only. The vault root is owned
  // by the runtime (env / native switcher / @AppStorage) and is read-only here —
  // used for path display and the desktop "Browse" base, never edited or saved.
  const vaultRoot = initialApp?.vaultRoot ?? "";
  const [config, setConfig] = useState<VaultConfig>(() =>
    normalizeVaultConfig(initialVault ?? undefined),
  );
  // The last saved/loaded schema object. Every edit replaces `config` with a new
  // object (immutable updates), so dirtiness is a cheap reference check — no
  // per-keystroke serialization, and untouched-dialog open/close keeps the same
  // reference (not dirty).
  const [baselineConfig, setBaselineConfig] = useState(config);
  const [externalChange, setExternalChange] = useState(false);
  const [saving, setSaving] = useState(false);
  const taxonomyBase = joinPath(vaultRoot, config.taxonomyRoot);
  // The server only reports vaultConfigPath once a vault root is saved; during
  // onboarding derive it from the vault root for display.
  const vaultPath =
    vaultConfigPath ?? (vaultRoot ? joinPath(vaultRoot, "KizunaShelf/config.yaml") : undefined);
  const totalFields = config.types.reduce((sum, typeConfig) => sum + typeConfig.fields.length, 0);
  const configuredProviderCount = new Set(
    config.types.flatMap((typeConfig) => [
      ...(typeConfig.externalPriority ?? []),
      ...typeConfig.fields
        .filter((field) => field.fieldType === "externalRef")
        .map((field) => field.externalRef ?? "")
        .filter(Boolean),
    ]),
  ).size;
  const overviewItems = [
    // The machine-level "App" config (vault root + write mode) is no longer
    // edited here: the self-hosted web app sources it from env vars, and the
    // desktop app from its native vault switcher.
    {
      id: "vault",
      title: t`Vault`,
      detail: t`taxonomy: ${config.taxonomyRoot || "Taxonomy"}`,
    },
    {
      id: "daily-notes",
      title: t`Daily Notes`,
      detail: config.dailyNotes
        ? plural((config.dailyNotes.paths ?? []).length, { one: "# path", other: "# paths" })
        : t`Off`,
    },
    {
      id: "tags",
      title: t`Tags`,
      detail: config.tags ? config.tags.field?.trim() || t`On` : t`Off`,
    },
    {
      id: "aliases",
      title: t`Aliases`,
      detail: config.aliases ? config.aliases.field?.trim() || t`On` : t`Off`,
    },
    {
      id: "types",
      title: t`Types`,
      detail: plural(config.types.length, { one: "# type", other: "# types" }),
    },
  ];

  // Seed the editable config from the loaded config exactly once, when it first
  // arrives. Re-seeding on every prop identity change (e.g. a background refetch
  // on window focus) would silently discard the user's in-progress schema edits.
  const seededRef = useRef(false);
  const seenServerSignatureRef = useRef<string | undefined>(undefined);
  const loadedRevisionRef = useRef<string | undefined>(undefined);
  const dirty = config !== baselineConfig;
  const seedConfig = useCallback(
    (source: VaultConfig | null | undefined, revision?: string | null) => {
      const seeded = normalizeVaultConfig(source ?? undefined);
      setConfig(seeded);
      setBaselineConfig(seeded);
      loadedRevisionRef.current = revision ?? undefined;
      seededRef.current = true;
      setExternalChange(false);
    },
    [],
  );
  useEffect(() => {
    if (initialVault === undefined && initialRevision == null) return;
    const signature = initialRevision ?? JSON.stringify(initialVault ?? null);
    if (seenServerSignatureRef.current === signature) return;
    seenServerSignatureRef.current = signature;
    if (!seededRef.current) {
      seedConfig(initialVault, initialRevision);
      return;
    }
    if (dirty) setExternalChange(true);
    else seedConfig(initialVault, initialRevision);
  }, [dirty, initialRevision, initialVault, seedConfig]);

  // Dirty once any edit replaces the config object; resets when the baseline is
  // re-pointed at the current draft on seed/save.
  useEffect(() => {
    onDirtyChange?.(dirty);
    return () => onDirtyChange?.(false);
  }, [dirty, onDirtyChange]);

  async function save() {
    if (saving || externalChange || !settingsWritable) return { saved: false };
    setSaving(true);
    try {
      const request = cleanVaultConfig(config, providerCatalog);
      const response = await saveSettingsConfig({
        ...request,
        revision: loadedRevisionRef.current,
      });
      seedConfig(response.vault, response.revision);
      if (onboarding) {
        try {
          await addSuggestedSmartLists(language);
        } catch {
          toast.warning(t`Couldn't add suggested lists. You can retry from Home.`);
        }
      }

      toast.success(t`Settings saved`);
      // The schema every other query derives from just changed.
      void queryClient.invalidateQueries();
      onSaved?.();
      return { saved: true };
    } catch (error) {
      if (isConflictError(error)) setExternalChange(true);
      toast.error(errorMessage(error));
      return { saved: false, error };
    } finally {
      setSaving(false);
    }
  }

  useImperativeHandle(ref, () => ({
    save,
    canSave: !saving && !externalChange && settingsWritable,
  }));
  useEffect(() => {
    onSavingChange?.(saving);
  }, [saving, onSavingChange]);

  return (
    <div className="flex flex-col gap-4">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h1 className="truncate text-base font-semibold">
            {onboarding ? <Trans>Configure Vault</Trans> : <Trans>Settings</Trans>}
          </h1>
        </div>
        <div className="flex items-center gap-2">
          {onboarding && onBack ? (
            <Button type="button" variant="outline" onClick={onBack} disabled={saving}>
              <Trans>Back</Trans>
            </Button>
          ) : null}
          <Button
            type="button"
            onClick={save}
            disabled={saving || externalChange || !settingsWritable}
          >
            <SaveIcon data-icon="inline-start" />
            {saving ? t`Saving…` : onboarding ? t`Create vault` : t`Save`}
          </Button>
        </div>
      </header>

      {!settingsWritable ? (
        <Alert>
          <Trans>
            Schema editing is disabled on this instance (read-only). Set
            <code className="mx-1">KIZUNASHELF_SETTINGS_WRITABLE=true</code>
            to enable it.
          </Trans>
        </Alert>
      ) : null}

      {externalChange ? (
        <Alert className="flex flex-wrap items-center justify-between gap-3">
          <span className="min-w-0">
            <Trans comment="Warning banner in the structured schema editor after another app changes the vault config; the local draft has been preserved">
              The vault schema changed on disk. Your unsaved edits are still here.
            </Trans>
          </span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={async () => {
              const latest = await queryClient.fetchQuery({
                ...settingsConfigQuery(),
                staleTime: 0,
              });
              seenServerSignatureRef.current =
                latest.revision ?? JSON.stringify(latest.vault ?? null);
              seedConfig(latest.vault, latest.revision);
            }}
          >
            <Trans>Reload latest version</Trans>
          </Button>
        </Alert>
      ) : null}

      <div className="grid gap-4 lg:grid-cols-[220px_minmax(0,1fr)]">
        <SettingsOverview items={overviewItems} />

        {/* A disabled fieldset makes the whole schema form read-only natively. */}
        <fieldset
          disabled={saving || !settingsWritable || externalChange}
          className="m-0 flex min-w-0 flex-col gap-4 border-0 p-0"
        >
          <SettingsSection
            id="vault"
            title={t`Vault`}
            description={
              vaultPath
                ? t`Stored in the vault at ${vaultPath}. Taxonomy, assets, daily notes, and types — synced with the vault.`
                : t`Stored in the vault. Taxonomy, assets, daily notes, and types — synced with the vault.`
            }
            summary={<SummaryBadges items={[t`assets: ${config.assetRoot || "Assets"}`]} />}
          >
            <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
              <PathField
                label={t`Taxonomy root`}
                value={config.taxonomyRoot}
                base={vaultRoot}
                onChange={(value) => setConfig((current) => ({ ...current, taxonomyRoot: value }))}
              />
              <PathField
                label={t`Asset root`}
                value={config.assetRoot ?? ""}
                base={vaultRoot}
                onChange={(value) => setConfig((current) => ({ ...current, assetRoot: value }))}
              />
            </div>
          </SettingsSection>

          <SettingsSection
            id="daily-notes"
            title={t`Daily Notes`}
            summary={
              <SummaryBadges
                items={
                  config.dailyNotes
                    ? [
                        plural((config.dailyNotes.paths ?? []).length, {
                          one: "# path",
                          other: "# paths",
                        }),
                      ]
                    : [t`off`]
                }
              />
            }
            action={
              <OptionalToggle
                enabled={Boolean(config.dailyNotes)}
                onEnable={() =>
                  setConfig((current) => ({
                    ...current,
                    dailyNotes: current.dailyNotes ?? defaultDailyNotes(),
                  }))
                }
                onDisable={() => setConfig((current) => ({ ...current, dailyNotes: null }))}
              />
            }
          >
            {config.dailyNotes ? (
              <DailyNotesEditor
                config={config.dailyNotes}
                vaultRoot={vaultRoot}
                onChange={(dailyNotes) => setConfig((current) => ({ ...current, dailyNotes }))}
              />
            ) : (
              <EmptyConfigLine>
                <Trans>Daily note indexing is disabled.</Trans>
              </EmptyConfigLine>
            )}
          </SettingsSection>

          <SettingsSection
            id="tags"
            title={t`Tags`}
            description={t`Choose the frontmatter key used for tags.`}
            summary={
              <SummaryBadges items={[config.tags ? config.tags.field?.trim() || t`on` : t`off`]} />
            }
            action={
              <OptionalToggle
                enabled={Boolean(config.tags)}
                onEnable={() =>
                  setConfig((current) => ({ ...current, tags: current.tags ?? defaultTags() }))
                }
                onDisable={() => setConfig((current) => ({ ...current, tags: null }))}
              />
            }
          >
            {config.tags ? (
              <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                <TextField
                  label={t`Frontmatter key`}
                  value={config.tags.field ?? ""}
                  placeholder="tags"
                  onChange={(value) =>
                    setConfig((current) => ({ ...current, tags: { field: value } }))
                  }
                />
              </div>
            ) : (
              <EmptyConfigLine>
                <Trans>Tags are disabled.</Trans>
              </EmptyConfigLine>
            )}
          </SettingsSection>

          <SettingsSection
            id="aliases"
            title={t`Aliases`}
            description={t`Choose the frontmatter key used for alternate names. Aliases are searchable, and a link to an alias opens the entity when no note has that name.`}
            summary={
              <SummaryBadges
                items={[config.aliases ? config.aliases.field?.trim() || t`on` : t`off`]}
              />
            }
            action={
              <OptionalToggle
                enabled={Boolean(config.aliases)}
                onEnable={() =>
                  setConfig((current) => ({
                    ...current,
                    aliases: current.aliases ?? defaultAliases(),
                  }))
                }
                onDisable={() => setConfig((current) => ({ ...current, aliases: null }))}
              />
            }
          >
            {config.aliases ? (
              <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                <TextField
                  label={t`Frontmatter key`}
                  value={config.aliases.field ?? ""}
                  placeholder="aliases"
                  onChange={(value) =>
                    setConfig((current) => ({ ...current, aliases: { field: value } }))
                  }
                />
              </div>
            ) : (
              <EmptyConfigLine>
                <Trans>Aliases are disabled.</Trans>
              </EmptyConfigLine>
            )}
          </SettingsSection>

          <SettingsSection
            id="types"
            title={t`Types`}
            summary={
              <SummaryBadges
                items={[
                  plural(config.types.length, { one: "# type", other: "# types" }),
                  plural(totalFields, { one: "# field", other: "# fields" }),
                  plural(configuredProviderCount, { one: "# provider", other: "# providers" }),
                ]}
              />
            }
          >
            <TypesSection
              types={config.types}
              providerCatalog={providerCatalog}
              languages={languages}
              taxonomyBase={taxonomyBase}
              taxonomyRoot={config.taxonomyRoot}
              onChange={(types) => setConfig((current) => ({ ...current, types }))}
            />
          </SettingsSection>
        </fieldset>
      </div>
    </div>
  );
}

function SettingsOverview({
  items,
}: {
  items: Array<{ id: string; title: string; detail: string }>;
}) {
  return (
    <aside className="h-fit rounded-md border p-2 lg:sticky lg:top-3">
      <div className="px-2 py-1 text-xs font-medium text-muted-foreground">
        <Trans>Overview</Trans>
      </div>
      <div className="mt-1 flex flex-col gap-1">
        {items.map((item) => (
          <Button
            key={item.id}
            asChild
            variant="ghost"
            className="h-auto justify-between px-2 py-2"
          >
            <a href={`#${item.id}`} className="min-w-0">
              <span className="truncate text-sm">{item.title}</span>
              <span className="ml-2 shrink-0 text-xs text-muted-foreground">{item.detail}</span>
            </a>
          </Button>
        ))}
      </div>
    </aside>
  );
}

function SummaryBadges({ items }: { items: string[] }) {
  return (
    <div className="flex flex-wrap gap-1">
      {items.map((item) => (
        <Badge key={item} variant="secondary">
          {item}
        </Badge>
      ))}
    </div>
  );
}
