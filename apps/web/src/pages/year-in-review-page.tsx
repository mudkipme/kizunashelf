import { plural } from "@lingui/core/macro";
import { Trans, useLingui } from "@lingui/react/macro";
import { useQuery } from "@tanstack/react-query";
import { ArrowLeftIcon, SparklesIcon } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { toast } from "sonner";

import { errorMessage } from "@/api/client";
import { yearInReviewQuery } from "@/api/queries";
import { AppFrame } from "@/components/layout/app-frame";
import { PageContainer } from "@/components/layout/page-container";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { DayHeatmap } from "@/components/year-in-review/day-heatmap";
import { MonthChart } from "@/components/year-in-review/month-chart";
import { CountUp, Delta, ReviewSection, SERIES, Swatch } from "@/components/year-in-review/parts";
import { PERSONA_COPY } from "@/components/year-in-review/persona";
import { ReviewHero } from "@/components/year-in-review/review-hero";
import { ReviewStory } from "@/components/year-in-review/review-story";
import {
  CompletedShelf,
  Highlights,
  ReleaseDecades,
  StartedOutcomes,
  TopRated,
  TopTags,
  TypeBreakdown,
  WeekdayRhythm,
} from "@/components/year-in-review/sections";
import { useTitleLanguage } from "@/lib/language";
import { useIsoDateFormat } from "@/lib/locale";
import { entityTitle } from "@/lib/title-language";
import { hasActivity, percentChange, persona as personaOf } from "@/lib/year-in-review";
import type { YearInReviewResponse, YearInReviewTotals } from "@/types/api";

export const YEAR_IN_REVIEW_PATH = "/statistics/year-in-review";

/** The `:year` route param, when it is a plausible year. */
function parseYear(value: string | undefined) {
  if (!value || !/^\d{4}$/.test(value)) return undefined;
  return Number(value);
}

export function YearInReviewPage() {
  const { t, i18n } = useLingui();
  const navigate = useNavigate();
  const params = useParams();
  const language = useTitleLanguage();
  const requested = parseYear(params.year);
  const query = useQuery(yearInReviewQuery(requested));
  const review = query.data;
  const [storyOpen, setStoryOpen] = useState(false);
  const persona = useMemo(() => (review ? personaOf(review) : "curator"), [review]);

  const goToYear = useCallback(
    (year: number) => navigate(`${YEAR_IN_REVIEW_PATH}/${year}`),
    [navigate],
  );

  const copySummary = useCallback(() => {
    if (!review) return;
    const { totals, year } = review;
    const stats = [
      totals.completed > 0 && plural(totals.completed, { one: "# finished", other: "# finished" }),
      totals.started > 0 && plural(totals.started, { one: "# started", other: "# started" }),
      totals.episodes > 0 && plural(totals.episodes, { one: "# episode", other: "# episodes" }),
      totals.events > 0 && plural(totals.events, { one: "# event", other: "# events" }),
      totals.activeDays > 0 &&
        plural(totals.activeDays, { one: "# active day", other: "# active days" }),
    ].filter(Boolean);
    const top = review.topRated[0]?.entity;
    const topTitle = top ? entityTitle(top, language) : undefined;
    const personaTitle = i18n._(PERSONA_COPY[persona].title);
    const text = [
      t`My ${year} on the shelf`,
      stats.join(" · "),
      topTitle ? t`Highest rated: ${topTitle}` : undefined,
      t`In one word: ${personaTitle}`,
    ]
      .filter(Boolean)
      .join("\n");
    navigator.clipboard
      .writeText(text)
      .then(() => toast.success(t`Summary copied`))
      .catch(() => toast.error(t`Couldn't copy the summary`));
  }, [review, language, persona, i18n, t]);

  return (
    <AppFrame title={t`Year in Review`} error={query.error ? errorMessage(query.error) : undefined}>
      <PageContainer width="wide" className="gap-5 pb-10">
        <Link
          to="/statistics"
          className="flex w-fit items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
        >
          <ArrowLeftIcon className="size-3.5" />
          <Trans>Statistics</Trans>
        </Link>

        {review ? (
          <ReviewHero
            review={review}
            onPlay={() => setStoryOpen(true)}
            onCopy={copySummary}
            onYear={goToYear}
          />
        ) : query.isPending ? (
          <Skeleton className="h-96 rounded-2xl" />
        ) : null}

        {review && hasActivity(review) ? (
          <div
            key={review.year}
            className={query.isPlaceholderData ? "opacity-60 transition-opacity" : undefined}
          >
            <ReviewBody review={review} persona={persona} />
          </div>
        ) : null}

        {review && !hasActivity(review) && review.availableYears.length > 0 ? (
          <ReviewSection title={<Trans>Years with a story to tell</Trans>}>
            <div className="flex flex-wrap gap-2">
              {review.availableYears.map((year) => (
                <Button key={year} variant="outline" size="sm" onClick={() => goToYear(year)}>
                  {year}
                </Button>
              ))}
            </div>
          </ReviewSection>
        ) : null}
      </PageContainer>

      {review && hasActivity(review) ? (
        <ReviewStory
          review={review}
          persona={persona}
          open={storyOpen}
          onOpenChange={setStoryOpen}
          onCopy={copySummary}
        />
      ) : null}
    </AppFrame>
  );
}

function ReviewBody({
  review,
  persona,
}: {
  review: YearInReviewResponse;
  persona: ReturnType<typeof personaOf>;
}) {
  const { i18n } = useLingui();
  const formatDay = useIsoDateFormat({ month: "long", day: "numeric" });
  const year = review.year;
  const copy = PERSONA_COPY[persona];
  const through = review.through ? formatDay(review.through) : undefined;

  return (
    <div className="flex flex-col gap-5">
      <NumbersStrip totals={review.totals} previous={review.previousTotals} year={year} />

      <ReviewSection
        title={<Trans>Every day of {year}</Trans>}
        description={
          through ? (
            <Trans>Each square is a day, darker when more happened. Through {through}.</Trans>
          ) : (
            <Trans>Each square is a day, darker when more happened.</Trans>
          )
        }
      >
        <DayHeatmap year={year} days={review.days} through={review.through} />
      </ReviewSection>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <ReviewSection title={<Trans>Month by month</Trans>}>
          <MonthChart year={year} months={review.months} />
        </ReviewSection>
        <WeekdayRhythm weekdays={review.weekdays} />
      </div>

      <section className="yir-rise relative isolate overflow-hidden rounded-xl bg-gradient-to-br from-[#1d0b4f] via-[#3b0f3a] to-[#4b0d2c] p-5 text-white sm:p-6">
        <div
          aria-hidden="true"
          className="yir-glow absolute -top-20 -right-10 -z-10 size-72 rounded-full bg-[#ee7fac]/25 blur-3xl"
        />
        <p className="flex items-center gap-1.5 text-xs font-semibold tracking-[0.2em] text-white/70 uppercase">
          <SparklesIcon className="size-3.5" aria-hidden="true" />
          <Trans>Your {year} in one word</Trans>
        </p>
        <p className="mt-2 text-3xl font-black tracking-tight sm:text-4xl">{i18n._(copy.title)}</p>
        <p className="mt-1 text-sm text-white/80">{i18n._(copy.line)}</p>
      </section>

      <Highlights review={review} />
      <TopRated review={review} />
      <CompletedShelf review={review} />

      {/* Columns, not a grid: these cards differ a lot in height, and a grid
          would pad every short one out to its row's tallest. */}
      <div className="columns-1 gap-5 lg:columns-2 [&>*]:mb-5 [&>*]:break-inside-avoid">
        <TypeBreakdown review={review} />
        <StartedOutcomes review={review} />
        <ReleaseDecades review={review} />
        <TopTags review={review} />
      </div>
    </div>
  );
}

/** The headline counts, each against last year when there was one. */
function NumbersStrip({
  totals,
  previous,
  year,
}: {
  totals: YearInReviewTotals;
  previous?: YearInReviewTotals | null;
  year: number;
}) {
  const { i18n, t } = useLingui();
  const colorOf = (key: string) => SERIES.find((series) => series.key === key)?.color;
  const tiles = [
    {
      key: "completed",
      label: i18n._(SERIES[0].label),
      value: totals.completed,
      before: previous?.completed,
    },
    {
      key: "started",
      label: i18n._(SERIES[1].label),
      value: totals.started,
      before: previous?.started,
    },
    {
      key: "episodes",
      label: i18n._(SERIES[2].label),
      value: totals.episodes,
      before: previous?.episodes,
    },
    {
      key: "events",
      label: i18n._(SERIES[3].label),
      value: totals.events,
      before: previous?.events,
    },
    {
      key: "journal",
      label: t`Journal days`,
      value: totals.journalDays,
      before: previous?.journalDays,
    },
    {
      key: "active",
      label: t`Active days`,
      value: totals.activeDays,
      before: previous?.activeDays,
    },
  ].filter((tile) => tile.value > 0 || (tile.before ?? 0) > 0);

  return (
    <section className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
      {tiles.map((tile, index) => {
        const color = colorOf(tile.key);
        return (
          <div
            key={tile.key}
            className="yir-rise flex flex-col gap-1 rounded-xl border bg-card p-3"
            style={{ ["--yir-delay" as string]: `${index * 60}ms` }}
          >
            <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
              {color ? <Swatch color={color} /> : null}
              {tile.label}
            </div>
            <div className="text-2xl font-bold tracking-tight sm:text-3xl">
              <CountUp value={tile.value} delay={index * 60} />
            </div>
            <Delta change={percentChange(tile.value, tile.before)} previousYear={year - 1} />
          </div>
        );
      })}
    </section>
  );
}
