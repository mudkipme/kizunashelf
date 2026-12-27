import { beforeEach, expect, it, vi } from "vitest";

import { ComingUpSection } from "@/components/home/coming-up-section";
import { testEntity } from "@/test/api-stub";
import { render } from "@/test/render";
import type { ActivityItem } from "@/types/api";

const state = vi.hoisted(() => ({ items: [] as unknown[] }));

vi.mock("@/lib/date", async (original) => ({
  ...(await original<typeof import("@/lib/date")>()),
  todayLocal: () => "2026-12-27",
}));
vi.mock("@/api/queries", () => ({
  upcomingQuery: () => ({
    queryKey: ["upcoming"],
    queryFn: async () => ({ items: state.items }),
  }),
  configQuery: () => ({ queryKey: ["config"], queryFn: async () => ({ types: [] }) }),
}));

const item = (id: string, date: string, dateText?: string): ActivityItem => ({
  date,
  dateText,
  entity: testEntity({ id }),
  entries: [],
});

beforeEach(() => {
  state.items = [];
});

it("names a season instead of counting down to the day it is anchored to", async () => {
  state.items = [
    item("Running", "2026-12-27", "2026 Fall"),
    item("Next", "2027-01-01", "2027 Winter"),
  ];
  const screen = await render(<ComingUpSection />);
  await expect.element(screen.getByText("2026 Fall")).toBeVisible();
  await expect.element(screen.getByText("2027 Winter")).toBeVisible();
  expect(screen.getByText("Today").elements()).toHaveLength(0);
  expect(screen.getByText("in 5 days").elements()).toHaveLength(0);
  // Nor filed under a heading that claims the same precision.
  expect(screen.getByText("This week").elements()).toHaveLength(0);
  await expect.element(screen.getByText("This month")).toBeVisible();
});

it("still counts down to a real date", async () => {
  state.items = [item("Release", "2027-01-01")];
  const screen = await render(<ComingUpSection />);
  await expect.element(screen.getByText("in 5 days")).toBeVisible();
  await expect.element(screen.getByText("Jan 1, 2027")).toBeVisible();
  await expect.element(screen.getByText("This week")).toBeVisible();
});
