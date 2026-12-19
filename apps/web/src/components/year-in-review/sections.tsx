import { Plural, Trans, useLingui } from "@lingui/react/macro";
import {
  BookOpenTextIcon,
  CalendarHeartIcon,
  FlameIcon,
  HourglassIcon,
  type LucideIcon,
  MountainIcon,
  RocketIcon,
  TvIcon,
  ZapIcon,
} from "lucide-react";
import { Fragment, type ReactNode, useMemo, useState } from "react";
import { Link } from "react-router-dom";

import { BarList } from "@/components/analytics/bar-list";
import { EntityTitle } from "@/components/entities/entity-title";
import { Button } from "@/components/ui/button";
import { RatingScore } from "@/components/ui/rating-score";
import { useTitleLanguage } from "@/lib/language";
import { useDateFormat, useIsoDateFormat, useNumberFormat } from "@/lib/locale";
import { entityTitleParts } from "@/lib/title-language";
import { cn } from "@/lib/utils";
import { peakIndex } from "@/lib/year-in-review";
import type { EntitySummary, YearInReviewCompletion, YearInReviewResponse } from "@/types/api";

import { ReviewCover, ReviewSection } from "./parts";

// --- highlights ---------------------------------------------------------------

function HighlightCard({
  icon: Icon,
  eyebrow,
  headline,
  detail,
  entity,
  covers,
  delay,
}: {
  icon: LucideIcon;
  eyebrow: ReactNode;
  headline: ReactNode;
  detail?: ReactNode;
  entity?: EntitySummary;
  covers?: EntitySummary[];
  delay: number;
}) {
  const language = useTitleLanguage();
  return (
    <article
      className="yir-rise flex min-w-0 gap-3 rounded-xl border bg-card p-3"
      style={{ ["--yir-delay" as string]: `${delay}ms` }}
    >
      {entity ? <ReviewCover entity={entity} className="w-14" /> : null}
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
          <Icon className="size-3.5" aria-hidden="true" />
          {eyebrow}
        </div>
        <div className="text-lg leading-tight font-semibold tracking-tight">{headline}</div>
        {entity ? (
          <Link
            to={`/entities/${encodeURIComponent(entity.id)}`}
            className="min-w-0 truncate text-sm hover:underline"
          >
            <EntityTitle entity={entity} language={language} />
          </Link>
        ) : null}
        {detail ? <div className="text-xs text-muted-foreground">{detail}</div> : null}
        {covers && covers.length > 0 ? (
          <div className="mt-1 flex -space-x-2">
            {covers.slice(0, 6).map((cover) => (
              <ReviewCover
                key={cover.id}
                entity={cover}
                className="w-7 rounded-sm ring-2 ring-card"
              />
            ))}
          </div>
        ) : null}
      </div>
    </article>
  );
}

/** The year's standout moments, each shown only when the year has one. */
export function Highlights({ review }: { review: YearInReviewResponse }) {
  const format = useNumberFormat();
  const formatDay = useIsoDateFormat({ month: "long", day: "numeric" });
  const formatDayWithYear = useIsoDateFormat({ year: "numeric", month: "long", day: "numeric" });
  const cards: ReactNode[] = [];
  const push = (key: string, card: Omit<Parameters<typeof HighlightCard>[0], "delay">) =>
    cards.push(<HighlightCard key={key} {...card} delay={cards.length * 70} />);

  const busiest = review.busiestDay;
  if (busiest && busiest.count > 1) {
    const date = formatDay(busiest.date);
    push("busiest", {
      icon: ZapIcon,
      eyebrow: <Trans>Busiest day</Trans>,
      headline: date,
      detail: <Plural value={busiest.count} one="# thing in one day" other="# things in one day" />,
      covers: busiest.entities,
    });
  }
  const streak = review.longestStreak;
  if (streak && streak.days > 1) {
    const start = formatDay(streak.start);
    const end = formatDay(streak.end);
    push("streak", {
      icon: FlameIcon,
      eyebrow: <Trans>Longest streak</Trans>,
      headline: <Plural value={streak.days} one="# day in a row" other="# days in a row" />,
      detail: (
        <Trans>
          {start} – {end}
        </Trans>
      ),
    });
  }
  const binge = review.biggestBinge;
  if (binge) {
    const date = formatDay(binge.date);
    push("binge", {
      icon: TvIcon,
      eyebrow: <Trans>Biggest binge</Trans>,
      headline: <Plural value={binge.count} one="# episode in a day" other="# episodes in a day" />,
      entity: binge.entity,
      detail: <Trans>on {date}</Trans>,
    });
  }
  const mostWatched = review.mostEpisodes[0];
  if (mostWatched && mostWatched.entity.id !== binge?.entity.id) {
    push("watched", {
      icon: TvIcon,
      eyebrow: <Trans>Most episodes</Trans>,
      headline: <Plural value={mostWatched.count} one="# episode" other="# episodes" />,
      entity: mostWatched.entity,
    });
  }
  const journey = review.longestJourney;
  if (journey && journey.days > 0) {
    // A journey that began in an earlier year says so.
    const start = journey.started.startsWith(String(review.year))
      ? formatDay(journey.started)
      : formatDayWithYear(journey.started);
    push("journey", {
      icon: MountainIcon,
      eyebrow: <Trans>The long way round</Trans>,
      headline: <Plural value={journey.days} one="# day" other="# days" />,
      entity: journey.entity,
      detail: <Trans>from start ({start}) to finish</Trans>,
    });
  }
  const quickest = review.quickestFinish;
  if (quickest && quickest.entity.id !== journey?.entity.id) {
    push("quickest", {
      icon: RocketIcon,
      eyebrow: <Trans>Quickest finish</Trans>,
      headline:
        quickest.days === 0 ? (
          <Trans>Same day</Trans>
        ) : (
          <Plural value={quickest.days} one="# day" other="# days" />
        ),
      entity: quickest.entity,
    });
  }
  const mentioned = review.mostMentioned[0];
  if (mentioned) {
    push("mentioned", {
      icon: BookOpenTextIcon,
      eyebrow: <Trans>On your mind</Trans>,
      headline: <Plural value={mentioned.count} one="# journal day" other="# journal days" />,
      entity: mentioned.entity,
    });
  }
  const oldest = review.oldestRelease;
  if (oldest && oldest.year < review.year) {
    const year = oldest.year;
    push("oldest", {
      icon: HourglassIcon,
      eyebrow: <Trans>Oldest discovery</Trans>,
      headline: <Trans>From {year}</Trans>,
      entity: oldest.entity,
    });
  }
  if (review.newReleases > 0) {
    const count = format(review.newReleases);
    const year = review.year;
    push("new", {
      icon: CalendarHeartIcon,
      eyebrow: <Trans>Fresh off the press</Trans>,
      headline: <Trans>{count} new</Trans>,
      detail: <Trans>released in {year} itself</Trans>,
    });
  }

  if (cards.length === 0) return null;
  return (
    <ReviewSection title={<Trans>Highlights</Trans>}>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">{cards}</div>
    </ReviewSection>
  );
}

// --- top rated ----------------------------------------------------------------

export function TopRated({ review }: { review: YearInReviewResponse }) {
  const language = useTitleLanguage();
  const format = useNumberFormat();
  const [first, ...rest] = review.topRated;
  if (!first) return null;
  const average = review.ratingAverage;
  const averageValue = average ? format(Math.round(average.value * 10) / 10) : "";
  const averageMax = average?.max != null ? format(average.max) : undefined;
  const ratedCount = average?.count ?? 0;

  return (
    <ReviewSection
      title={<Trans>Your highest rated</Trans>}
      description={
        average ? (
          averageMax ? (
            <Plural
              value={ratedCount}
              one={`Averaging ${averageValue} / ${averageMax} across # rated entry`}
              other={`Averaging ${averageValue} / ${averageMax} across # rated entries`}
            />
          ) : (
            <Plural
              value={ratedCount}
              one={`Averaging ${averageValue} across # rated entry`}
              other={`Averaging ${averageValue} across # rated entries`}
            />
          )
        ) : undefined
      }
    >
      <div className="grid gap-4 md:grid-cols-[minmax(0,14rem)_1fr]">
        <Link
          to={`/entities/${encodeURIComponent(first.entity.id)}`}
          className="group relative mx-auto block w-full max-w-56 self-start overflow-hidden rounded-xl md:max-w-none"
        >
          <ReviewCover
            entity={first.entity}
            link={false}
            className="w-full rounded-xl transition-transform duration-500 group-hover:scale-[1.03]"
          />
          <div className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/40 to-transparent p-3 pt-12 text-white">
            <div className="text-[10px] font-semibold tracking-[0.2em] uppercase opacity-80">
              <Trans>No. 1</Trans>
            </div>
            <EntityTitle
              entity={first.entity}
              language={language}
              as="div"
              className="line-clamp-2 text-base leading-tight font-semibold"
            />
            <RatingScore
              value={first.rating.value}
              max={first.rating.max}
              className="mt-1 text-xs [&_svg]:text-white"
            />
          </div>
        </Link>
        {rest.length > 0 ? (
          <ol className="flex min-w-0 flex-col divide-y">
            {rest.map((item, index) => (
              <li key={item.entity.id}>
                <Link
                  to={`/entities/${encodeURIComponent(item.entity.id)}`}
                  className="yir-rise flex items-center gap-3 rounded-md px-1 py-1.5 hover:bg-accent"
                  style={{ ["--yir-delay" as string]: `${index * 50}ms` }}
                >
                  <span className="w-5 text-right text-sm font-semibold text-muted-foreground tabular-nums">
                    {index + 2}
                  </span>
                  <ReviewCover entity={item.entity} link={false} className="w-8 rounded-sm" />
                  <span className="min-w-0 flex-1">
                    <EntityTitle
                      entity={item.entity}
                      language={language}
                      as="div"
                      className="truncate text-sm font-medium"
                    />
                    <span className="block truncate text-xs text-muted-foreground">
                      {item.entity.typeLabel}
                    </span>
                  </span>
                  <RatingScore
                    value={item.rating.value}
                    max={item.rating.max}
                    className="shrink-0 text-xs"
                  />
                </Link>
              </li>
            ))}
          </ol>
        ) : null}
      </div>
    </ReviewSection>
  );
}

// --- the shelf ----------------------------------------------------------------

const SHELF_PREVIEW = 60;

/** Everything finished this year as a wall of covers, month by month. */
export function CompletedShelf({ review }: { review: YearInReviewResponse }) {
  const { t } = useLingui();
  const language = useTitleLanguage();
  const formatMonth = useDateFormat({ month: "short" });
  const formatDay = useIsoDateFormat();
  const [expanded, setExpanded] = useState(false);
  // Finishes and attended events alike, so not `totals.completed`.
  const total = review.completed.length;
  const groups = useMemo(() => {
    const visible = expanded ? review.completed : review.completed.slice(0, SHELF_PREVIEW);
    const byMonth = new Map<number, YearInReviewCompletion[]>();
    for (const item of visible) {
      const month = item.month ?? 13;
      byMonth.set(month, [...(byMonth.get(month) ?? []), item]);
    }
    return [...byMonth.entries()];
  }, [review.completed, expanded]);
  if (total === 0) return null;
  const year = review.year;

  return (
    <ReviewSection
      title={<Trans>The shelf</Trans>}
      description={
        <Plural
          value={total}
          one="# entry finished, in order"
          other="# entries finished, in order"
        />
      }
    >
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap gap-2">
          {groups.map(([month, items]) => (
            <Fragment key={month}>
              {/* A month marker the size of a cover, so the wall reads as one
                  continuous shelf with the months as its dividers. */}
              <div className="flex aspect-[2/3] w-14 flex-col justify-between rounded-md border border-dashed p-1.5 sm:w-16">
                <span className="text-xs leading-tight font-semibold">
                  {month === 13 ? (
                    <Trans>Sometime in {year}</Trans>
                  ) : (
                    formatMonth(new Date(review.year, month - 1, 1))
                  )}
                </span>
                <span className="text-xs text-muted-foreground tabular-nums">{items.length}</span>
              </div>
              {items.map((item, index) => {
                const title = entityLabel(item.entity, language);
                const date = item.date ? formatDay(item.date) : undefined;
                return (
                  <div
                    key={item.entity.id}
                    title={date ? t`${title} — ${date}` : title}
                    className="yir-pop w-14 sm:w-16"
                    style={{ ["--yir-delay" as string]: `${Math.min(index, 12) * 30}ms` }}
                  >
                    <ReviewCover entity={item.entity} />
                  </div>
                );
              })}
            </Fragment>
          ))}
        </div>
        {!expanded && total > SHELF_PREVIEW ? (
          <Button
            variant="outline"
            size="sm"
            className="self-center"
            onClick={() => setExpanded(true)}
          >
            <Plural
              value={review.completed.length}
              one="Show all # entry"
              other="Show all # entries"
            />
          </Button>
        ) : null}
      </div>
    </ReviewSection>
  );
}

function entityLabel(entity: EntitySummary, language: string) {
  return entityTitleParts(entity, language).text;
}

// --- weekly rhythm ------------------------------------------------------------

export function WeekdayRhythm({ weekdays }: { weekdays: number[] }) {
  const { t } = useLingui();
  const format = useNumberFormat();
  const formatShort = useDateFormat({ weekday: "short" });
  const formatLong = useDateFormat({ weekday: "long" });
  const peak = peakIndex(weekdays);
  const max = Math.max(1, ...weekdays);
  // 2024-01-01 is a Monday: index 0 → Monday, matching the core's order.
  const day = (index: number) => new Date(2024, 0, 1 + index);
  const favorite = peak !== undefined ? formatLong(day(peak)) : undefined;

  return (
    <ReviewSection
      title={<Trans>Your weekly rhythm</Trans>}
      description={favorite ? <Trans>Most active on {favorite}</Trans> : undefined}
      className="flex flex-col"
    >
      <div className="grid min-h-36 flex-1 grid-cols-7 items-end gap-2 border-b">
        {weekdays.map((value, index) => {
          const name = formatLong(day(index));
          const count = format(value);
          return (
            <div
              key={index}
              className="relative flex h-full flex-col justify-end"
              title={t`${name}: ${count}`}
            >
              {index === peak ? (
                <span
                  className="absolute inset-x-0 text-center text-[10px] font-medium tabular-nums"
                  style={{ bottom: `calc(${(value / max) * 100}% + 4px)` }}
                >
                  {format(value)}
                </span>
              ) : null}
              <span
                className={cn("yir-grow w-full rounded-t-[4px]", value === 0 && "hidden")}
                style={{
                  height: `${(value / max) * 100}%`,
                  background: index === peak ? "var(--yir-heat-3)" : "var(--yir-heat-2)",
                  ["--yir-delay" as string]: `${index * 60}ms`,
                }}
              />
            </div>
          );
        })}
      </div>
      <div className="mt-1 grid grid-cols-7 gap-2 text-center text-[10px] text-muted-foreground">
        {weekdays.map((_, index) => (
          <span key={index} className={cn(index === peak && "font-semibold text-foreground")}>
            {formatShort(day(index))}
          </span>
        ))}
      </div>
    </ReviewSection>
  );
}

// --- breakdowns ---------------------------------------------------------------

export function TypeBreakdown({ review }: { review: YearInReviewResponse }) {
  const { t } = useLingui();
  const format = useNumberFormat();
  if (review.byType.length === 0) return null;
  return (
    <ReviewSection title={<Trans>Across your shelf</Trans>}>
      <BarList
        items={review.byType.map((type) => {
          const finished = format(type.completed);
          const started = format(type.started);
          const episodes = format(type.episodes);
          const events = format(type.events);
          const parts = [
            type.completed > 0 ? t`${finished} finished` : undefined,
            type.started > 0 ? t`${started} started` : undefined,
            type.episodes > 0 ? t`${episodes} episodes` : undefined,
            type.events > 0 ? t`${events} events` : undefined,
          ].filter(Boolean);
          return {
            name: type.icon ? `${type.icon} ${type.label}` : type.label,
            count: type.touched,
            href: `/library?type=${encodeURIComponent(type.id)}`,
            meta: parts.join(" · ") || undefined,
          };
        })}
      />
    </ReviewSection>
  );
}

export function StartedOutcomes({ review }: { review: YearInReviewResponse }) {
  const { t } = useLingui();
  const outcomes = review.startedOutcomes;
  const started = review.totals.started;
  const rows = [
    { name: t`Finished`, count: outcomes.completed },
    { name: t`Still going`, count: outcomes.ongoing },
    { name: t`Paused`, count: outcomes.paused },
    { name: t`Dropped`, count: outcomes.dropped },
    { name: t`Back on the list`, count: outcomes.planning },
  ].filter((row) => row.count > 0);
  if (started === 0 || rows.length === 0) return null;
  return (
    <ReviewSection
      title={<Trans>Where things stand</Trans>}
      description={
        <Plural
          value={started}
          one="The # entry you started this year, today"
          other="The # entries you started this year, today"
        />
      }
    >
      <BarList items={rows} max={started} />
    </ReviewSection>
  );
}

export function ReleaseDecades({ review }: { review: YearInReviewResponse }) {
  const { t } = useLingui();
  if (review.releaseDecades.length < 2) return null;
  return (
    <ReviewSection
      title={<Trans>Through the decades</Trans>}
      description={<Trans>When the things you spent time with were released</Trans>}
    >
      <BarList
        items={review.releaseDecades.map((item) => {
          const decade = item.decade;
          return { name: t`${decade}s`, count: item.count };
        })}
      />
    </ReviewSection>
  );
}

export function TopTags({ review }: { review: YearInReviewResponse }) {
  const format = useNumberFormat();
  if (review.topTags.length === 0) return null;
  const max = Math.max(...review.topTags.map((tag) => tag.count));
  return (
    <ReviewSection title={<Trans>Your year in tags</Trans>}>
      <ul className="flex flex-wrap items-baseline gap-x-3 gap-y-2">
        {review.topTags.map((tag, index) => (
          <li
            key={tag.name}
            className="yir-pop flex items-baseline gap-1"
            style={{ ["--yir-delay" as string]: `${index * 40}ms` }}
          >
            <span
              className="font-semibold tracking-tight"
              // Size steps with frequency, so the cloud reads at a glance; the
              // count beside it keeps the exact number.
              style={{ fontSize: `${0.8 + (tag.count / max) * 0.7}rem` }}
            >
              #{tag.name}
            </span>
            <span className="text-xs text-muted-foreground tabular-nums">{format(tag.count)}</span>
          </li>
        ))}
      </ul>
    </ReviewSection>
  );
}
