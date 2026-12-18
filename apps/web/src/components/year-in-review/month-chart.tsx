import { Trans, useLingui } from "@lingui/react/macro";
import { useMemo, useState } from "react";

import { useDateFormat, useNumberFormat } from "@/lib/locale";
import { cn } from "@/lib/utils";
import { monthTotal, peakIndex } from "@/lib/year-in-review";
import type { YearInReviewMonth } from "@/types/api";

import { SERIES, Swatch } from "./parts";

/**
 * Twelve stacked columns, one segment per activity kind (only the kinds this
 * year actually has). The busiest month carries the one direct label; hovering
 * or focusing any month reads its breakdown out above the plot, and the same
 * numbers are one click away as a table.
 */
export function MonthChart({ year, months }: { year: number; months: YearInReviewMonth[] }) {
  const { i18n, t } = useLingui();
  const format = useNumberFormat();
  const formatShort = useDateFormat({ month: "narrow" });
  const formatLong = useDateFormat({ month: "long" });
  const series = useMemo(
    () => SERIES.filter((item) => months.some((month) => month[item.key] > 0)),
    [months],
  );
  const totals = months.map(monthTotal);
  const max = Math.max(1, ...totals);
  const peak = peakIndex(totals);
  const [active, setActive] = useState<number>();
  const shown = active ?? peak;

  return (
    <div className="flex flex-col gap-3">
      <ul className="flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-foreground">
        {series.map((item) => (
          <li key={item.key} className="flex items-center gap-1.5">
            <Swatch color={item.color} />
            {i18n._(item.label)}
          </li>
        ))}
      </ul>

      <div className="min-h-9 text-xs" aria-live="polite">
        {shown !== undefined ? (
          <>
            <div className="font-medium">
              {formatLong(new Date(year, shown, 1))}
              <span className="ml-1.5 text-muted-foreground tabular-nums">
                {format(totals[shown])}
              </span>
            </div>
            <div className="mt-0.5 flex flex-wrap gap-x-3 text-muted-foreground tabular-nums">
              {series.map((item) => (
                <span key={item.key} className="flex items-center gap-1">
                  <Swatch color={item.color} className="size-2" />
                  {format(months[shown][item.key])}
                </span>
              ))}
            </div>
          </>
        ) : null}
      </div>

      <div
        className="relative mt-3 grid h-44 grid-cols-12 items-end gap-1.5 border-b sm:gap-2.5"
        onPointerLeave={() => setActive(undefined)}
      >
        {months.map((month, index) => {
          const total = totals[index];
          const label = formatLong(new Date(year, index, 1));
          const value = format(total);
          return (
            <button
              key={index}
              type="button"
              aria-label={t`${label}: ${value}`}
              onPointerEnter={() => setActive(index)}
              onFocus={() => setActive(index)}
              className="group relative flex h-full flex-col justify-end outline-none"
            >
              {index === peak ? (
                <span
                  className="absolute inset-x-0 text-center text-[10px] font-medium tabular-nums"
                  style={{ bottom: `calc(${(total / max) * 100}% + 4px)` }}
                >
                  {format(total)}
                </span>
              ) : null}
              <span
                className={cn(
                  "yir-grow flex w-full flex-col-reverse gap-[2px] overflow-hidden rounded-t-[4px] transition-opacity",
                  active !== undefined && active !== index && "opacity-45",
                  "group-focus-visible:ring-2 group-focus-visible:ring-ring",
                )}
                style={{
                  height: `${(total / max) * 100}%`,
                  ["--yir-delay" as string]: `${index * 45}ms`,
                }}
              >
                {series.map((item) =>
                  month[item.key] > 0 ? (
                    <span
                      key={item.key}
                      className="w-full shrink-0"
                      style={{ flexGrow: month[item.key], flexBasis: 0, background: item.color }}
                    />
                  ) : null,
                )}
              </span>
            </button>
          );
        })}
      </div>
      <div className="-mt-2 grid grid-cols-12 gap-1.5 text-center text-[10px] text-muted-foreground sm:gap-2.5">
        {months.map((_, index) => (
          <span key={index}>{formatShort(new Date(year, index, 1))}</span>
        ))}
      </div>

      <details className="text-xs">
        <summary className="w-fit cursor-pointer text-muted-foreground hover:text-foreground">
          <Trans>View as table</Trans>
        </summary>
        <div className="mt-2 overflow-x-auto">
          <table className="w-full text-left tabular-nums">
            <thead className="text-muted-foreground">
              <tr>
                <th className="py-1 pr-3 font-medium">
                  <Trans>Month</Trans>
                </th>
                {series.map((item) => (
                  <th key={item.key} className="py-1 pr-3 text-right font-medium">
                    {i18n._(item.label)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {months.map((month, index) => (
                <tr key={index} className="border-t">
                  <td className="py-1 pr-3">{formatLong(new Date(year, index, 1))}</td>
                  {series.map((item) => (
                    <td key={item.key} className="py-1 pr-3 text-right">
                      {format(month[item.key])}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}
