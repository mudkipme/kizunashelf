import { describe, expect, it } from "vitest";

import type { EntitySummary, TypeConfig } from "@/types/api";

import { editableFieldSpecs } from "./metadata-field-specs";

describe("editableFieldSpecs relation suggestions", () => {
  const typeConfig = {
    id: "anime",
    label: "Anime",
    path: "Anime",
    fields: [{ field: "related", fieldType: "relation" }],
  } as unknown as TypeConfig;

  const suggestion = {
    basename: "Steins;Gate 0 (Anime)",
    title: "Steins;Gate 0",
    titles: { ja: "シュタインズ・ゲート ゼロ" },
    type: "anime",
    typeLabel: "Anime",
  } as unknown as EntitySummary;

  function relationOptions(language: string) {
    const specs = editableFieldSpecs(typeConfig, {}, [suggestion], undefined, language);
    return specs.find((spec) => spec.key === "related")?.relationOptions ?? [];
  }

  it("labels suggestions with the viewer's language title (value stays the basename)", () => {
    expect(relationOptions("ja")).toEqual([
      { value: "Steins;Gate 0 (Anime)", label: "シュタインズ・ゲート ゼロ" },
    ]);
  });

  it("falls back to the canonical title when the viewer's language is missing", () => {
    expect(relationOptions("en")).toEqual([
      { value: "Steins;Gate 0 (Anime)", label: "Steins;Gate 0" },
    ]);
  });
});

describe("editableFieldSpecs built-in tags (opt-in)", () => {
  it("claims the configured tags key up front when the feature is enabled", () => {
    const specs = editableFieldSpecs(undefined, {}, [], undefined, "en", {
      tags: { key: "labels", label: "Tags", options: ["cozy"] },
    });
    expect(specs[0]).toMatchObject({
      key: "labels",
      kind: "list",
      options: ["cozy"],
      configured: true,
    });
  });

  it("treats a frontmatter key named tags as an ordinary unknown field when disabled", () => {
    const specs = editableFieldSpecs(undefined, { tags: ["cozy"] }, [], undefined, "en");
    expect(specs).toHaveLength(1);
    expect(specs[0]).toMatchObject({ key: "tags", kind: "list", configured: false });
  });
});

describe("editableFieldSpecs built-in aliases (opt-in)", () => {
  it("claims the configured aliases key as a free-entry list when enabled", () => {
    const specs = editableFieldSpecs(undefined, { aka: ["AA"] }, [], undefined, "en", {
      aliases: { key: "aka", label: "Aliases" },
    });
    expect(specs).toHaveLength(1);
    expect(specs[0]).toMatchObject({
      key: "aka",
      label: "Aliases",
      kind: "list",
      options: [],
      configured: true,
    });
  });

  it("orders tags before aliases and renders each key once", () => {
    const specs = editableFieldSpecs(undefined, {}, [], undefined, "en", {
      tags: { key: "tags", label: "Tags", options: [] },
      aliases: { key: "aliases", label: "Aliases" },
    });
    expect(specs.map((spec) => spec.key)).toEqual(["tags", "aliases"]);
  });
});
