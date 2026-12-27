import type { EntityEditReviewResponseOutput, EntityEditDraft } from "@kizunashelf/api-contract";
import { Trans, useLingui } from "@lingui/react/macro";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckIcon, XIcon } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useBlocker, useNavigate, useParams } from "react-router-dom";

import { errorMessage, isConflictError } from "@/api/client";
import { saveEntity, reviewEntityDraft } from "@/api/entities";
import { useInvalidateEntityData } from "@/api/invalidate-entity-data";
import { configQuery, entityQuery } from "@/api/queries";
import { useRelationSearch } from "@/api/use-relation-search";
import { EditConflictReview } from "@/components/entities/edit-conflict-review";
import {
  type FrontmatterDraft,
  MetadataEditor,
  normalizeFrontmatter,
} from "@/components/entities/metadata-editor";
import { AppFrame } from "@/components/layout/app-frame";
import { CONTENT_MEASURE } from "@/components/layout/page-container";
import { SaveFailure } from "@/components/save-failure";
import { Alert } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Placeholder } from "@/components/ui/placeholder";
import { useUnsavedChangesWarning } from "@/hooks/use-unsaved-changes-warning";
import { contentWritesDisabled, useCapabilities } from "@/lib/capabilities";
import { useTitleLanguage } from "@/lib/language";
import { entityTitle } from "@/lib/title-language";
import { fieldLabelForKey } from "@/lib/type-config";

export function EntityEditPage() {
  const { t } = useLingui();
  const { id } = useParams();
  const navigate = useNavigate();
  const invalidateEntityData = useInvalidateEntityData();
  const detail = useQuery({ ...entityQuery(id ?? ""), enabled: Boolean(id) });
  const config = useQuery(configQuery());
  const capabilities = useCapabilities();
  const queryClient = useQueryClient();
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<unknown>();
  const [reviewing, setReviewing] = useState(false);
  const [review, setReview] = useState<EntityEditReviewResponseOutput>();
  const baselineRef = useRef<NonNullable<typeof entity> | undefined>(undefined);
  const draftBasenameRef = useRef<string | undefined>(undefined);
  const schemaRevisionRef = useRef<string | undefined>(undefined);
  const [conflict, setConflict] = useState(false);
  // A successful write may leave before React has rendered the clean draft.
  const savedRef = useRef(false);
  const [frontmatter, setFrontmatter] = useState<FrontmatterDraft>({});
  const [body, setBody] = useState("");
  // Tracks which entity the local draft was seeded from, so a background refetch
  // of the same entity doesn't clobber in-progress edits.
  const seededEntityIdRef = useRef<string | undefined>(undefined);
  // The optimistic-concurrency revision belongs to the draft, not the latest
  // query response. If Obsidian changes the entity while this draft is dirty,
  // saving must submit the old revision and receive a 409 instead of silently
  // overwriting the external edit.
  const seededRevisionRef = useRef<string | undefined>(undefined);
  // Snapshot of the seeded draft, for navigation and tab-close protection.
  const seededSnapshotRef = useRef<{ frontmatter: string; body: string } | null>(null);
  const loading = detail.isPending || config.isPending || capabilities.isPending;
  const queryError = detail.error ?? config.error ?? capabilities.error;
  const entity = detail.data?.entity;
  const contentWritable = capabilities.contentWritable;
  const language = useTitleLanguage();
  const typeConfig = useMemo(
    () => config.data?.types.find((type) => type.id === entity?.type),
    [config.data, entity?.type],
  );
  const seedDraft = useCallback((source: NonNullable<typeof entity>) => {
    baselineRef.current = source;
    draftBasenameRef.current = source.basename;
    schemaRevisionRef.current = undefined;
    seededEntityIdRef.current = source.id;
    seededRevisionRef.current = source.revision;
    savedRef.current = false;
    const seeded = normalizeFrontmatter(source.frontmatter);
    seededSnapshotRef.current = { frontmatter: JSON.stringify(seeded), body: source.body };
    setFrontmatter(seeded);
    setBody(source.body);
    setConflict(false);
  }, []);

  const snapshot = seededSnapshotRef.current;
  const dirty = Boolean(
    snapshot &&
    (JSON.stringify(frontmatter) !== snapshot.frontmatter ||
      body !== snapshot.body ||
      (baselineRef.current && draftBasenameRef.current !== baselineRef.current.basename)),
  );

  // Tab close/reload uses the native prompt; routes and history use the dialog.
  useUnsavedChangesWarning(dirty && !savedRef.current);
  const blocker = useBlocker(
    ({ currentLocation, nextLocation }) =>
      dirty &&
      !savedRef.current &&
      (currentLocation.pathname !== nextLocation.pathname ||
        currentLocation.search !== nextLocation.search),
  );
  // History navigation can change the pending destination during a save.
  const blockerRef = useRef(blocker);
  blockerRef.current = blocker;

  useEffect(() => {
    if (!entity) return;
    if (seededEntityIdRef.current !== entity.id) {
      seedDraft(entity);
      return;
    }
    if (savedRef.current || seededRevisionRef.current === entity.revision) return;
    // Clean forms adopt an external edit immediately. Dirty forms keep their
    // draft and surface the existing reload/conflict recovery instead.
    if (dirty) setConflict(true);
    else seedDraft(entity);
  }, [dirty, entity, seedDraft]);

  async function reviewLatest() {
    const baseline = baselineRef.current;
    if (!baseline || reviewing || saving) return;
    setReviewing(true);
    setSaveError(undefined);
    try {
      const result = await reviewEntityDraft(baseline.id, {
        type: baseline.type,
        baseline: {
          basename: baseline.basename,
          body: baseline.body,
          frontmatter: baseline.frontmatter,
        },
        draft: { basename: draftBasenameRef.current ?? baseline.basename, body, frontmatter },
      });
      setReview(result);
    } catch (error) {
      setSaveError(error);
    } finally {
      setReviewing(false);
    }
  }

  function applyReviewedDraft(draft: EntityEditDraft) {
    if (!review) return;
    queryClient.setQueryData(entityQuery(review.entity.id).queryKey, (current) =>
      current ? { ...current, entity: review.entity } : current,
    );
    seedDraft(review.entity);
    schemaRevisionRef.current = review.schemaRevision;
    draftBasenameRef.current = draft.basename;
    setFrontmatter(normalizeFrontmatter(draft.frontmatter));
    setBody(draft.body);
    setReview(undefined);
    setSaveError(undefined);
    void queryClient.invalidateQueries({ queryKey: configQuery().queryKey });
  }

  const searchRelations = useRelationSearch();

  async function save() {
    if (!entity || !contentWritable || saving || reviewing || conflict) return;
    setSaving(true);
    setSaveError(undefined);
    try {
      const result = await saveEntity(entity.id, {
        revision: seededRevisionRef.current ?? entity.revision,
        schemaRevision: schemaRevisionRef.current,
        ...(draftBasenameRef.current !== baselineRef.current?.basename
          ? { renameTo: draftBasenameRef.current }
          : {}),
        frontmatterDraft: frontmatter,
        body,
      });
      savedRef.current = true;
      await invalidateEntityData();
      const pending = blockerRef.current;
      if (pending.state === "blocked") pending.proceed();
      else navigate(`/entities/${encodeURIComponent(result.entity.id)}`);
    } catch (error) {
      savedRef.current = false;
      setSaveError(error);
      if (isConflictError(error)) setConflict(true);
    } finally {
      setSaving(false);
    }
  }

  function leave() {
    if (entity) navigate(`/entities/${encodeURIComponent(entity.id)}`);
    else navigate("/library");
  }

  const pageTitle = entity ? t`Edit ${entityTitle(entity, language)}` : t`Edit entity`;

  return (
    <AppFrame title={pageTitle} error={queryError ? errorMessage(queryError) : undefined}>
      {/* A fixed toolbar and one scrolling column, matching the detail page. */}
      <div className="flex h-full min-h-0 flex-col overflow-hidden">
        <div className="flex min-h-(--toolbar-height) shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5">
          {/* What is being edited, kept on screen while the form scrolls. */}
          <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
            {entity?.path}
          </span>
          <div className="flex items-center gap-2">
            <Button type="button" variant="outline" size="sm" onClick={leave} disabled={saving}>
              <XIcon data-icon="inline-start" />
              <Trans>Cancel</Trans>
            </Button>
            <Button
              type="button"
              size="sm"
              onClick={save}
              disabled={saving || reviewing || conflict || !contentWritable || !entity}
            >
              <CheckIcon data-icon="inline-start" />
              {saving ? <Trans>Saving…</Trans> : <Trans>Save</Trans>}
            </Button>
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-auto overscroll-contain px-4 py-4">
          <div className={CONTENT_MEASURE}>
            <h1 className="mb-8 text-2xl leading-tight font-semibold tracking-tight">
              {pageTitle}
            </h1>

            {!contentWritable ? <Alert className="mb-6">{contentWritesDisabled()}</Alert> : null}

            {conflict ? (
              <Alert className="mb-6 flex flex-wrap items-center justify-between gap-3">
                <span className="min-w-0">
                  <Trans>
                    This changed elsewhere. Review the latest version to keep your edits.
                  </Trans>
                </span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => void reviewLatest()}
                  disabled={saving || reviewing}
                >
                  <Trans>Review changes</Trans>
                </Button>
              </Alert>
            ) : null}

            {saveError && !isConflictError(saveError) ? (
              <div className="mb-4">
                <SaveFailure error={saveError} />
              </div>
            ) : null}
            {loading ? (
              <Placeholder>
                <Trans>Loading…</Trans>
              </Placeholder>
            ) : entity ? (
              <MetadataEditor
                entityId={entity.id}
                typeConfig={typeConfig}
                frontmatter={frontmatter}
                bodyText={body}
                disabled={!contentWritable || saving || reviewing || Boolean(review)}
                onRelationSearch={searchRelations}
                onFrontmatterChange={setFrontmatter}
                onBodyChange={setBody}
              />
            ) : (
              <Placeholder>
                <Trans>Entity not found</Trans>
              </Placeholder>
            )}
          </div>
        </div>
      </div>

      {review ? (
        <EditConflictReview
          key={review.entity.revision}
          review={review}
          label={(field) => fieldLabelForKey(typeConfig, field)}
          onAccept={applyReviewedDraft}
          onCancel={() => setReview(undefined)}
        />
      ) : null}
      <AlertDialog
        open={blocker.state === "blocked"}
        onOpenChange={(open) => {
          if (!open && !saving && !reviewing && blocker.state === "blocked") blocker.reset();
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              <Trans comment="Title of the confirmation dialog when navigating away from an entity editor with an unsaved draft">
                Unsaved changes
              </Trans>
            </AlertDialogTitle>
            <AlertDialogDescription>
              <Trans comment="Explains the options for leaving an entity editor with an unsaved draft">
                Save your edits before leaving, or discard them.
              </Trans>
            </AlertDialogDescription>
          </AlertDialogHeader>
          {saveError ? <SaveFailure error={saveError} /> : null}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={saving || reviewing}>
              <Trans>Keep editing</Trans>
            </AlertDialogCancel>
            <Button
              type="button"
              variant="outline"
              disabled={saving || reviewing}
              onClick={() => {
                if (blocker.state === "blocked") blocker.proceed();
              }}
            >
              <Trans>Discard</Trans>
            </Button>
            <Button
              type="button"
              onClick={() => void save()}
              disabled={saving || reviewing || conflict || !contentWritable || !entity}
            >
              {saving ? (
                <Trans>Saving…</Trans>
              ) : (
                <Trans comment="Saves the entity draft and then continues the navigation the user requested">
                  Save and leave
                </Trans>
              )}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </AppFrame>
  );
}
