import { describe, expect, it } from "vitest";

import type { YearInReviewResponse } from "@/types/api";

import { heatLevel, heatmapLayout, peakIndex, percentChange, persona } from "./year-in-review";

function review(overrides: Partial<YearInReviewResponse> = {}): YearInReviewResponse {
  const totals = {
    touched: 0,
    completed: 0,
    started: 0,
    events: 0,
    episodes: 0,
    journalDays: 0,
    activeDays: 0,
  };
  return {
    generatedAt: "",
    year: 2026,
    availableYears: [2026],
    totals,
    months: [],
    days: [],
    weekdays: [0, 0, 0, 0, 0, 0, 0],
    byType: [],
    completed: [],
    topRated: [],
    mostMentioned: [],
    mostEpisodes: [],
    startedOutcomes: { planning: 0, ongoing: 0, paused: 0, completed: 0, dropped: 0 },
    releaseDecades: [],
    newReleases: 0,
    topTags: [],
    ...overrides,
  };
}

describe("heatmapLayout", () => {
  it("lays a year out in Monday-first week columns", () => {
    // 2026-01-01 is a Thursday: three padding squares open the first week.
    const layout = heatmapLayout(2026, [{ date: "2026-01-01", count: 3 }], "2026-12-18");
    expect(layout.weeks[0].slice(0, 3).every((cell) => cell.date === null)).toBe(true);
    expect(layout.weeks[0][3]).toEqual({ date: "2026-01-01", count: 3, future: false });
    expect(layout.weeks.flat().filter((cell) => cell.date).length).toBe(365);
    expect(layout.weeks.length).toBe(53);
    expect(layout.monthStarts[0]).toEqual({ month: 0, week: 0 });
    expect(layout.monthStarts).toHaveLength(12);
    const last = layout.weeks
      .flat()
      .filter((cell) => cell.date)
      .at(-1);
    expect(last).toMatchObject({ date: "2026-12-31", future: true });
    expect(layout.max).toBe(3);
  });

  it("handles leap years", () => {
    const layout = heatmapLayout(2024, []);
    expect(layout.weeks.flat().filter((cell) => cell.date).length).toBe(366);
  });
});

describe("small math", () => {
  it("buckets intensity by quartile of the busiest day", () => {
    expect([0, 1, 2, 3, 4].map((count) => heatLevel(count, 4))).toEqual([0, 1, 2, 3, 4]);
  });

  it("only reports a change against a real base", () => {
    expect(percentChange(15, 10)).toBe(50);
    expect(percentChange(5, 10)).toBe(-50);
    expect(percentChange(5, 0)).toBeUndefined();
    expect(percentChange(5, undefined)).toBeUndefined();
  });

  it("finds the first peak and ignores all-zero series", () => {
    expect(peakIndex([1, 4, 4, 2])).toBe(1);
    expect(peakIndex([0, 0])).toBeUndefined();
  });
});

describe("persona", () => {
  const totals = review().totals;

  it("falls back to curator for a quiet year", () => {
    expect(persona(review({ totals: { ...totals, touched: 2, completed: 1 } }))).toBe("curator");
  });

  it("spots a binge-heavy year", () => {
    expect(
      persona(review({ totals: { ...totals, touched: 4, completed: 3, episodes: 400 } })),
    ).toBe("binger");
  });

  it("spots a completionist", () => {
    expect(
      persona(review({ totals: { ...totals, touched: 30, completed: 30, started: 25 } })),
    ).toBe("completionist");
  });

  it("spots a year spent in the archives", () => {
    expect(
      persona(
        review({
          totals: { ...totals, touched: 8, completed: 8 },
          releaseDecades: [
            { decade: 1970, count: 4 },
            { decade: 1980, count: 3 },
            { decade: 2020, count: 1 },
          ],
        }),
      ),
    ).toBe("timeTraveler");
  });
});
