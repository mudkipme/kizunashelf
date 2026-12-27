import { Suspense } from "react";
import { afterEach, expect, it, vi } from "vitest";

import { render } from "@/test/render";

import { lazyPage, loadOrReload } from "./lazy-page";

afterEach(() => {
  sessionStorage.clear();
  vi.restoreAllMocks();
});

const missing = () => Promise.reject(new Error("Failed to fetch dynamically imported module"));

it("reloads once for a page that is gone, then reports it", async () => {
  const reload = vi.fn();

  // Never settles: the loading frame stays up while the document is replaced.
  void loadOrReload(missing, reload);
  await expect.poll(() => reload.mock.calls.length).toBe(1);

  // Still missing after the reload.
  await expect(loadOrReload(missing, reload)).rejects.toThrow("Failed to fetch");
  expect(reload).toHaveBeenCalledTimes(1);
});

it("may reload again once a page has loaded", async () => {
  const reload = vi.fn();
  void loadOrReload(missing, reload);
  await expect.poll(() => reload.mock.calls.length).toBe(1);

  await expect(loadOrReload(async () => "page", reload)).resolves.toBe("page");

  void loadOrReload(missing, reload);
  await expect.poll(() => reload.mock.calls.length).toBe(2);
});

it("does not reload while offline", async () => {
  vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  const reload = vi.fn();
  await expect(loadOrReload(missing, reload)).rejects.toThrow("Failed to fetch");
  expect(reload).not.toHaveBeenCalled();
});

it("shows a preloaded page without its loading state", async () => {
  const load = vi.fn(async () => ({ default: () => <p>The page</p> }));
  const fallback = vi.fn(() => null);
  const Fallback = fallback;
  const Page = lazyPage(load);
  Page.preload();
  await load.mock.results[0]?.value;
  await Promise.resolve();

  const screen = await render(
    <Suspense fallback={<Fallback />}>
      <Page />
    </Suspense>,
  );
  await expect.element(screen.getByText("The page")).toBeVisible();
  expect(fallback).not.toHaveBeenCalled();
  expect(load).toHaveBeenCalledTimes(1);
});

it("loads a page on render when nothing preloaded it", async () => {
  const Page = lazyPage(async () => ({ default: () => <p>The page</p> }));
  const screen = await render(
    <Suspense fallback={null}>
      <Page />
    </Suspense>,
  );
  await expect.element(screen.getByText("The page")).toBeVisible();
});
