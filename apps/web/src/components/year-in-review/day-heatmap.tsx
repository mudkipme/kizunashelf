import { Plural, Trans, useLingui } from "@lingui/react/macro";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router-dom";

import { parseIsoDateLocal } from "@/lib/date";
import { useDateFormat, useIsoDateFormat } from "@/lib/locale";
import { cn } from "@/lib/utils";
import { heatLevel, heatmapLayout } from "@/lib/year-in-review";
import type { YearInReviewDay } from "@/types/api";

const LEVEL_FILL = [
  "var(--color-muted)",
  "var(--yir-heat-1)",
  "var(--yir-heat-2)",
  "var(--yir-heat-3)",
  "var(--yir-heat-4)",
];

/**
 * Every day of the year as one square, a column per week (Monday on top), the
 * fill stepping up a single-hue ramp with the number of things touched that
 * day. Each day opens in the calendar; hovering or focusing one reads it out
 * in the caption row, so the grid never needs a floating tooltip.
 */
export function DayHeatmap({
  year,
  days,
  through,
}: {
  year: number;
  days: YearInReviewDay[];
  through?: string | null;
}) {
  const { t } = useLingui();
  const layout = useMemo(() => heatmapLayout(year, days, through), [year, days, through]);
  const formatDay = useIsoDateFormat({ weekday: "short", month: "short", day: "numeric" });
  const formatMonth = useDateFormat({ month: "short" });
  const formatWeekday = useDateFormat({ weekday: "short" });
  const [hovered, setHovered] = useState<{ date: string; count: number }>();
  const scroller = useRef<HTMLDivElement>(null);
  // Where the grid has to scroll (a phone), open on the latest weeks: in a
  // running year that's today, and in a finished one it's the year's end.
  useEffect(() => {
    const element = scroller.current;
    if (element) element.scrollLeft = element.scrollWidth;
  }, [year]);

  // Monday 2024-01-01 anchors the weekday labels; only alternate rows are
  // labelled, as a calendar heatmap conventionally does, to keep it quiet.
  const weekdayLabels = [0, 2, 4].map((offset) => ({
    row: offset,
    label: formatWeekday(new Date(2024, 0, 1 + offset)),
  }));

  return (
    <div className="flex flex-col gap-2">
      <div ref={scroller} className="overflow-x-auto pb-1">
        <div className="grid min-w-[640px] grid-cols-[auto_1fr] gap-x-2">
          <span />
          <div
            className="relative h-4 text-[10px] text-muted-foreground"
            style={{ display: "grid", gridTemplateColumns: `repeat(${layout.weeks.length}, 1fr)` }}
          >
            {layout.monthStarts.map(({ month, week }) => (
              <span key={month} style={{ gridColumnStart: week + 1 }} className="whitespace-nowrap">
                {formatMonth(new Date(year, month, 1))}
              </span>
            ))}
          </div>

          <div className="grid grid-rows-7 gap-[3px] text-[10px] leading-none text-muted-foreground">
            {Array.from({ length: 7 }, (_, row) => (
              <span key={row} className="flex items-center">
                {weekdayLabels.find((item) => item.row === row)?.label ?? ""}
              </span>
            ))}
          </div>
          <div
            className="grid gap-[3px]"
            style={{ gridTemplateColumns: `repeat(${layout.weeks.length}, minmax(0, 1fr))` }}
            onPointerLeave={() => setHovered(undefined)}
          >
            {layout.weeks.map((week, column) => (
              <div key={column} className="grid grid-rows-7 gap-[3px]">
                {week.map((cell, row) => {
                  if (!cell.date) return <span key={row} className="aspect-square" />;
                  const level = heatLevel(cell.count, layout.max);
                  const date = cell.date;
                  const label = formatDay(date);
                  const count = cell.count;
                  const parsed = parseIsoDateLocal(date);
                  const params = new URLSearchParams({
                    year: String(year),
                    month: String((parsed?.getMonth() ?? 0) + 1),
                    date,
                  });
                  return (
                    <Link
                      key={row}
                      to={`/calendar?${params.toString()}`}
                      aria-label={t`${label}: ${count} — open in calendar`}
                      onPointerEnter={() => setHovered({ date, count: cell.count })}
                      onFocus={() => setHovered({ date, count: cell.count })}
                      className={cn(
                        "block aspect-square rounded-[3px] outline-offset-1 hover:outline hover:outline-1 hover:outline-ring focus-visible:outline focus-visible:outline-2 focus-visible:outline-ring",
                        cell.future && "opacity-40",
                      )}
                      style={{
                        background: cell.future ? "transparent" : LEVEL_FILL[level],
                        boxShadow: cell.future ? "inset 0 0 0 1px var(--color-border)" : undefined,
                      }}
                    />
                  );
                })}
              </div>
            ))}
          </div>
        </div>
      </div>

      <div className="flex min-h-5 flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span aria-live="polite" className="tabular-nums">
          {hovered ? (
            <>
              <span className="font-medium text-foreground">{formatDay(hovered.date)}</span>
              {" · "}
              {hovered.count > 0 ? (
                <Plural value={hovered.count} one="# thing" other="# things" />
              ) : (
                <Trans>nothing recorded</Trans>
              )}
            </>
          ) : (
            <Trans>Hover a day to see it; select one to open it in the calendar.</Trans>
          )}
        </span>
        <span className="flex items-center gap-1">
          <Trans>less</Trans>
          {LEVEL_FILL.map((fill, index) => (
            <span key={index} className="size-2.5 rounded-[3px]" style={{ background: fill }} />
          ))}
          <Trans>more</Trans>
        </span>
      </div>
    </div>
  );
}
