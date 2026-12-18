// Pure helpers behind the Year in Review page: calendar-grid geometry, deltas,
// and the persona. Everything the core already derives (totals, streaks, the
// rankings) stays in the core; this is only what a picture or a sentence needs.

import { todayLocal } from "@/lib/date";
import type { YearInReviewMonth, YearInReviewResponse, YearInReviewTotals } from "@/types/api";

/** One square of the day heatmap. `date` is null for the padding squares that
 * fall outside the year (the first and last weeks are partial). */
export type HeatmapCell = { date: string | null; count: number; future: boolean };

export type HeatmapLayout = {
  /** Week columns, each Monday→Sunday. */
  weeks: HeatmapCell[][];
  /** The column each month starts in, for labels above the grid. */
  monthStarts: { month: number; week: number }[];
  /** The busiest day's count — the top of the intensity scale. */
  max: number;
};

function iso(date: Date) {
  return todayLocal(date);
}

/** Monday-first weekday index (0 = Monday). */
export function mondayIndex(date: Date) {
  return (date.getDay() + 6) % 7;
}

/** Lays a year out GitHub-style: one column per week, Monday at the top. */
export function heatmapLayout(
  year: number,
  days: readonly { date: string; count: number }[],
  through?: string | null,
): HeatmapLayout {
  const counts = new Map(days.map((day) => [day.date, day.count]));
  const first = new Date(year, 0, 1);
  const offset = mondayIndex(first);
  const weeks: HeatmapCell[][] = [];
  const monthStarts: { month: number; week: number }[] = [];
  for (let day = new Date(first); day.getFullYear() === year; day.setDate(day.getDate() + 1)) {
    const dayOfYear = Math.round((day.getTime() - first.getTime()) / 86_400_000);
    const slot = offset + dayOfYear;
    const week = Math.floor(slot / 7);
    if (!weeks[week]) {
      weeks[week] = Array.from({ length: 7 }, () => ({ date: null, count: 0, future: false }));
    }
    const date = iso(day);
    weeks[week][slot % 7] = {
      date,
      count: counts.get(date) ?? 0,
      future: Boolean(through && date > through),
    };
    if (day.getDate() === 1) monthStarts.push({ month: day.getMonth(), week });
  }
  return { weeks, monthStarts, max: Math.max(1, ...days.map((day) => day.count)) };
}

/** Five intensity levels (0 = nothing). Quartiles of the busiest day, so one
 * extraordinary day doesn't wash every other day out to the lightest step. */
export function heatLevel(count: number, max: number): 0 | 1 | 2 | 3 | 4 {
  if (count <= 0) return 0;
  const ratio = count / Math.max(1, max);
  if (ratio <= 0.25) return 1;
  if (ratio <= 0.5) return 2;
  if (ratio <= 0.75) return 3;
  return 4;
}

/** Whole-percent change from last year, or undefined when there's no base. */
export function percentChange(current: number, previous: number | undefined) {
  if (previous === undefined || previous <= 0) return undefined;
  return Math.round(((current - previous) / previous) * 100);
}

export function monthTotal(month: YearInReviewMonth) {
  return month.completed + month.started + month.events + month.episodes + month.journal;
}

/** Index of the largest value (the first on a tie), or undefined when all are 0. */
export function peakIndex(values: readonly number[]) {
  let best: number | undefined;
  values.forEach((value, index) => {
    if (value > 0 && (best === undefined || value > values[best])) best = index;
  });
  return best;
}

export const PERSONAS = [
  "binger",
  "completionist",
  "chronicler",
  "explorer",
  "timeTraveler",
  "trendsetter",
  "devotee",
  "curator",
] as const;
export type Persona = (typeof PERSONAS)[number];

/**
 * The one word for the year. Each persona scores how strongly the year leans
 * its way (roughly 0–1, ≥ 0.5 meaning "clearly"); the strongest wins, and a
 * year that leans nowhere is a curator's. Deliberately coarse — it's a
 * flourish on top of real numbers, never a claim of its own.
 */
export function persona(review: YearInReviewResponse): Persona {
  const totals: YearInReviewTotals = review.totals;
  const engaged = Math.max(1, totals.completed + totals.started + totals.events);
  const decades = review.releaseDecades ?? [];
  const dated = decades.reduce((sum, decade) => sum + decade.count, 0);
  const oldDecades = decades
    .filter((decade) => decade.decade <= review.year - 30)
    .reduce((sum, decade) => sum + decade.count, 0);
  const activeTypes = (review.byType ?? []).filter((type) => type.touched > 0).length;
  const scores: Record<Persona, number> = {
    // Lots of episodes, and many per finished thing.
    binger: Math.min(1, totals.episodes / 150) * Math.min(1, totals.episodes / (engaged * 6)),
    // Finishes what it starts — and finishes a lot.
    completionist:
      Math.min(1, totals.completed / 20) *
      (totals.started > 0 ? Math.min(1, totals.completed / totals.started) : 0.8),
    // The journal is where the year happened.
    chronicler:
      Math.min(1, totals.journalDays / 60) *
      Math.min(1, totals.journalDays / Math.max(1, totals.activeDays * 0.5)),
    // Range across the schema's types.
    explorer: activeTypes >= 3 ? Math.min(1, (activeTypes - 2) / 3) * 0.9 : 0,
    // Digging into the archives.
    timeTraveler: dated >= 5 ? (oldDecades / dated) * 1.2 : 0,
    // Keeping up with what's new.
    trendsetter: dated >= 5 ? (review.newReleases / dated) * 1.4 : 0,
    // Showing up, day after day.
    devotee: Math.min(1, (review.longestStreak?.days ?? 0) / 21),
    curator: 0.35,
  };
  return PERSONAS.reduce((best, candidate) =>
    scores[candidate] > scores[best] ? candidate : best,
  );
}

/** Whether a review has anything at all to show. */
export function hasActivity(review: YearInReviewResponse) {
  return review.totals.touched > 0;
}
