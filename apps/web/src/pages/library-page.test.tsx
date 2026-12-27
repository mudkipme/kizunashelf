import type { ReactNode } from "react";
import { useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { page } from "vitest/browser";

import { LibraryPage } from "@/pages/library-page";
import { render } from "@/test/render";

vi.mock("@/api/queries", async (original) => {
  const { testStats } = await import("@/test/api-stub");
  const query = (key: string, data: unknown) => () => ({
    queryKey: [key],
    queryFn: async () => data,
  });
  return {
    ...(await original<typeof import("@/api/queries")>()),
    statsQuery: query("stats", testStats),
    configQuery: query("config", { types: [] }),
    providerCatalogQuery: query("providers", { providers: [] }),
    allTagsQuery: query("tags", { tags: [] }),
    smartListPreviewQuery: query("preview", { items: [], total: 0, page: 1, totalPages: 1 }),
  };
});
vi.mock("@/lib/capabilities", () => ({
  contentWritesDisabled: () => "Read only",
  useCapabilities: () => ({ contentWritable: true }),
}));
vi.mock("@/components/layout/app-frame", () => ({
  AppFrame: ({ children }: { children: ReactNode }) => children,
}));

function Search() {
  return <output data-testid="search">{useLocation().search}</output>;
}

const renderPage = () =>
  render(
    <>
      <LibraryPage />
      <Search />
    </>,
    { route: "/library?type=all&sort=file.name" },
  );

beforeEach(() => localStorage.clear());
afterEach(() => localStorage.clear());

it("keeps a phone's toolbar to one row, with the rest behind one button", async () => {
  await page.viewport(390, 800);
  const screen = await renderPage();
  const options = screen.getByRole("button", { name: "View options" });
  await expect.element(options).toBeVisible();

  const row = ["Filter", "View options"].map((name) => screen.getByRole("button", { name }));
  const tops = [
    screen.getByRole("combobox", { name: "Type" }),
    ...row,
    screen.getByRole("link", { name: "Add" }),
  ].map((control) => Math.round(control.element().getBoundingClientRect().top));
  expect(new Set(tops).size).toBe(1);
  expect(screen.getByRole("combobox", { name: "Sort" }).elements()).toHaveLength(0);

  const search = () => screen.getByTestId("search").element().textContent;
  await options.click();
  await screen.getByRole("combobox", { name: "Sort" }).selectOptions("Update time");
  await expect.poll(search).toContain("sort=file.mtime");
  await screen.getByRole("button", { name: "Grid" }).click();
  await expect.poll(search).toContain("view=grid");

  await screen.getByRole("button", { name: "Save as smart list" }).click();
  await expect.element(screen.getByRole("dialog", { name: "Save as smart list" })).toBeVisible();
});

it("keeps every control in the toolbar on a wide window", async () => {
  await page.viewport(1280, 800);
  const screen = await renderPage();
  await expect.element(screen.getByRole("combobox", { name: "Sort" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Grid" })).toBeVisible();
  expect(screen.getByRole("button", { name: "View options" }).elements()).toHaveLength(0);
});
