import { Plural, Trans, useLingui } from "@lingui/react/macro";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  ClipboardCopyIcon,
  PlayIcon,
  SparklesIcon,
} from "lucide-react";
import { useMemo } from "react";

import { Button } from "@/components/ui/button";
import { useIsoDateFormat } from "@/lib/locale";
import type { EntitySummary, YearInReviewResponse } from "@/types/api";

import { CountUp, ReviewCover } from "./parts";

/** Covers worth showing in the background: this year's, with an image, once each. */
export function yearCovers(review: YearInReviewResponse, limit: number): EntitySummary[] {
  const seen = new Set<string>();
  const covers: EntitySummary[] = [];
  const candidates = [
    ...review.topRated.map((item) => item.entity),
    ...review.completed.map((item) => item.entity),
    ...review.mostEpisodes.map((item) => item.entity),
    ...review.mostMentioned.map((item) => item.entity),
    ...(review.busiestDay?.entities ?? []),
  ];
  for (const entity of candidates) {
    if (!entity.image || seen.has(entity.id)) continue;
    seen.add(entity.id);
    covers.push(entity);
    if (covers.length >= limit) break;
  }
  return covers;
}

/** Endless vertical columns of covers, drifting at different speeds. */
export function CoverDrift({
  covers,
  columns,
  className,
}: {
  covers: EntitySummary[];
  columns: number;
  className?: string;
}) {
  const lanes = useMemo(() => {
    const result: EntitySummary[][] = Array.from({ length: columns }, () => []);
    covers.forEach((cover, index) => result[index % columns].push(cover));
    // A lane needs enough covers to overflow its box before it can loop.
    return result.map((lane) =>
      lane.length === 0 ? lane : [...lane, ...lane, ...lane].slice(0, 8),
    );
  }, [covers, columns]);
  if (covers.length === 0) return null;
  return (
    <div aria-hidden="true" className={className}>
      {lanes.map((lane, index) => (
        <div key={index} className="min-w-0 flex-1 overflow-hidden">
          <div
            className="yir-drift flex flex-col gap-3"
            style={{
              ["--yir-duration" as string]: `${48 + index * 13}s`,
              marginTop: `${-(index % 2) * 40}px`,
            }}
          >
            {/* Twice over, so translating by half lands exactly where it began. */}
            {[...lane, ...lane].map((cover, position) => (
              <ReviewCover
                key={`${cover.id}-${position}`}
                entity={cover}
                link={false}
                className="w-full rounded-lg shadow-lg ring-white/10"
              />
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

export function ReviewHero({
  review,
  onPlay,
  onCopy,
  onYear,
}: {
  review: YearInReviewResponse;
  onPlay: () => void;
  onCopy: () => void;
  onYear: (year: number) => void;
}) {
  const { t } = useLingui();
  const formatThrough = useIsoDateFormat({ month: "long", day: "numeric" });
  const covers = useMemo(() => yearCovers(review, 24), [review]);
  // Years run newest first; "previous" is the older neighbour.
  const years = review.availableYears.includes(review.year)
    ? review.availableYears
    : [...review.availableYears, review.year].sort((a, b) => b - a);
  const position = years.indexOf(review.year);
  const older = years[position + 1];
  const newer = position > 0 ? years[position - 1] : undefined;
  const through = review.through ? formatThrough(review.through) : undefined;
  const { touched, completed, activeDays } = review.totals;
  const empty = touched === 0;

  return (
    <section className="relative isolate overflow-hidden rounded-2xl bg-[#07080c] text-white shadow-xl">
      {/* Light: two slow glows in the series hues behind everything. */}
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
        <div className="yir-glow absolute -top-1/3 -left-1/4 size-[36rem] rounded-full bg-[#257de0]/35 blur-3xl" />
        <div
          className="yir-glow absolute -right-1/4 -bottom-1/2 size-[32rem] rounded-full bg-[#e24d8b]/30 blur-3xl"
          style={{ animationDelay: "-7s" }}
        />
      </div>
      <CoverDrift
        covers={covers}
        columns={4}
        className="pointer-events-none absolute inset-y-0 right-0 -z-10 hidden w-[46%] gap-3 [mask-image:linear-gradient(to_left,black_30%,transparent),linear-gradient(to_bottom,transparent,black_20%,black_80%,transparent)] [mask-composite:intersect] p-3 opacity-55 md:flex"
      />

      <div className="flex flex-col gap-6 p-6 sm:p-8 md:max-w-[62%] md:p-10">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <span className="inline-flex items-center gap-1.5 rounded-full bg-white/10 px-2.5 py-1 text-xs font-medium backdrop-blur">
            <SparklesIcon className="size-3.5" aria-hidden="true" />
            <Trans>Year in Review</Trans>
          </span>
          <nav className="flex items-center gap-1" aria-label={t`Choose a year`}>
            <Button
              size="icon-sm"
              variant="ghost"
              className="text-white hover:bg-white/10 hover:text-white"
              disabled={older === undefined}
              onClick={() => older !== undefined && onYear(older)}
              aria-label={t`Previous year`}
            >
              <ChevronLeftIcon />
            </Button>
            <select
              value={review.year}
              onChange={(event) => onYear(Number(event.target.value))}
              aria-label={t`Year`}
              className="h-(--control-height-sm) rounded-md border border-white/15 bg-white/5 px-2 text-sm text-white tabular-nums outline-none focus-visible:ring-2 focus-visible:ring-white/50 pointer-coarse:text-base [&>option]:text-black"
            >
              {years.map((year) => (
                <option key={year} value={year}>
                  {year}
                </option>
              ))}
            </select>
            <Button
              size="icon-sm"
              variant="ghost"
              className="text-white hover:bg-white/10 hover:text-white"
              disabled={newer === undefined}
              onClick={() => newer !== undefined && onYear(newer)}
              aria-label={t`Next year`}
            >
              <ChevronRightIcon />
            </Button>
          </nav>
        </div>

        <div key={review.year}>
          <h1 className="yir-rise bg-gradient-to-br from-[#cce3fd] via-[#ee7fac] to-[#f2a600] bg-clip-text text-[clamp(4.5rem,15vw,9.5rem)] leading-[0.85] font-black tracking-tighter text-transparent tabular-nums">
            {review.year}
          </h1>
          <p
            className="yir-rise mt-3 text-base text-white/75 sm:text-lg"
            style={{ ["--yir-delay" as string]: "120ms" }}
          >
            {through ? (
              <Trans>Your year on the shelf, so far — through {through}.</Trans>
            ) : (
              <Trans>Your year on the shelf.</Trans>
            )}
          </p>
        </div>

        {empty ? (
          <p className="max-w-prose text-sm text-white/70">
            <Trans>
              Nothing was dated in this year yet. Your review fills in as entries get start and
              finish dates, episodes get checked off, events pass, and your daily notes link to
              things.
            </Trans>
          </p>
        ) : (
          <dl key={`stats-${review.year}`} className="grid grid-cols-3 gap-4 sm:max-w-lg">
            {[
              {
                value: touched,
                label: <Plural value={touched} one="thing touched" other="things touched" />,
              },
              {
                value: completed,
                label: <Trans>finished</Trans>,
              },
              {
                value: activeDays,
                label: <Plural value={activeDays} one="active day" other="active days" />,
              },
            ].map((stat, index) => (
              <div
                key={index}
                className="yir-rise"
                style={{ ["--yir-delay" as string]: `${240 + index * 90}ms` }}
              >
                <dt className="sr-only">{stat.label}</dt>
                <dd className="text-3xl font-bold tracking-tight sm:text-4xl">
                  <CountUp value={stat.value} delay={300 + index * 90} />
                </dd>
                <dd aria-hidden="true" className="mt-0.5 text-xs text-white/60">
                  {stat.label}
                </dd>
              </div>
            ))}
          </dl>
        )}

        {!empty ? (
          <div className="flex flex-wrap gap-2">
            <Button
              size="lg"
              onClick={onPlay}
              className="rounded-full bg-white px-5 text-black shadow-lg shadow-white/10 hover:bg-white/90"
            >
              <PlayIcon className="fill-current" />
              <Trans>Play your story</Trans>
            </Button>
            <Button
              size="lg"
              variant="ghost"
              onClick={onCopy}
              className="rounded-full text-white hover:bg-white/10 hover:text-white"
            >
              <ClipboardCopyIcon />
              <Trans>Copy summary</Trans>
            </Button>
          </div>
        ) : null}
      </div>
    </section>
  );
}
