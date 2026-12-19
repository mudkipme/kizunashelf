import { Plural, Trans, useLingui } from "@lingui/react/macro";
import {
  ClipboardCopyIcon,
  PauseIcon,
  PlayIcon,
  RotateCcwIcon,
  SparklesIcon,
  XIcon,
} from "lucide-react";
import { Dialog as DialogPrimitive } from "radix-ui";
import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import { EntityTitle } from "@/components/entities/entity-title";
import { RatingScore } from "@/components/ui/rating-score";
import { useTitleLanguage } from "@/lib/language";
import { useDateFormat, useIsoDateFormat, useNumberFormat } from "@/lib/locale";
import { cn } from "@/lib/utils";
import { monthTotal, peakIndex, type Persona } from "@/lib/year-in-review";
import type { YearInReviewResponse } from "@/types/api";

import { CountUp, ReviewCover, usePrefersReducedMotion } from "./parts";
import { PERSONA_COPY } from "./persona";
import { CoverDrift, yearCovers } from "./review-hero";

type Slide = {
  id: string;
  /** Background gradient stops. */
  tone: [string, string];
  /** How long the slide holds before advancing, in ms. */
  duration: number;
  content: ReactNode;
};

const delay = (ms: number) => ({ ["--yir-delay" as string]: `${ms}ms` }) as CSSProperties;

function Eyebrow({ children, at = 0 }: { children: ReactNode; at?: number }) {
  return (
    <p
      className="yir-rise text-xs font-semibold tracking-[0.22em] text-white/70 uppercase"
      style={delay(at)}
    >
      {children}
    </p>
  );
}

function Big({
  children,
  at = 0,
  className,
}: {
  children: ReactNode;
  at?: number;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "yir-pop text-[clamp(3.5rem,18vw,6.5rem)] leading-[0.9] font-black tracking-tighter tabular-nums",
        className,
      )}
      style={delay(at)}
    >
      {children}
    </div>
  );
}

function Line({
  children,
  at = 0,
  className,
}: {
  children: ReactNode;
  at?: number;
  className?: string;
}) {
  return (
    <p className={cn("yir-rise text-lg leading-snug text-white/85", className)} style={delay(at)}>
      {children}
    </p>
  );
}

/** Builds the story from whatever this year actually has: a slide only exists
 * when its numbers do, so a quiet year is a short story, never a hollow one. */
function useSlides(
  review: YearInReviewResponse,
  persona: Persona,
  actions: { onReplay: () => void; onCopy: () => void; onClose: () => void },
): Slide[] {
  const { i18n } = useLingui();
  const language = useTitleLanguage();
  const format = useNumberFormat();
  const formatDay = useIsoDateFormat({ month: "long", day: "numeric" });
  const formatDayWithYear = useIsoDateFormat({ year: "numeric", month: "short", day: "numeric" });
  const formatMonth = useDateFormat({ month: "long" });
  const formatMonthShort = useDateFormat({ month: "narrow" });
  const formatWeekday = useDateFormat({ weekday: "long" });

  return useMemo(() => {
    const slides: Slide[] = [];
    const { totals, year } = review;
    const covers = yearCovers(review, 24);

    slides.push({
      id: "intro",
      tone: ["#0b1d3a", "#3b0f3a"],
      duration: 4500,
      content: (
        <>
          <CoverDrift
            covers={covers}
            columns={3}
            className="pointer-events-none absolute inset-0 -z-10 flex gap-3 [mask-image:linear-gradient(to_bottom,transparent,black_30%,black_70%,transparent)] p-3 opacity-20 blur-[1px]"
          />
          <Eyebrow>
            <Trans>Year in Review</Trans>
          </Eyebrow>
          <div
            className="yir-pop mt-4 bg-gradient-to-br from-white via-[#f7b6d0] to-[#f2a600] bg-clip-text text-[clamp(5rem,26vw,9rem)] leading-[0.85] font-black tracking-tighter text-transparent"
            style={delay(150)}
          >
            {year}
          </div>
          <Line at={450} className="mt-6">
            <Trans>
              Let's look back at everything you finished, started, watched and wrote about.
            </Trans>
          </Line>
        </>
      ),
    });

    const activeDays = format(totals.activeDays);
    slides.push({
      id: "touched",
      tone: ["#0a2f5c", "#0b1020"],
      duration: 5500,
      content: (
        <>
          <Eyebrow>
            <Trans>This year you spent time with</Trans>
          </Eyebrow>
          <Big at={150} className="mt-4">
            <CountUp value={totals.touched} delay={250} />
          </Big>
          <Line at={300} className="mt-2 text-2xl font-semibold text-white">
            <Plural value={totals.touched} one="thing" other="things" />
          </Line>
          {review.byType.length > 1 ? (
            <ul className="mt-8 flex flex-wrap gap-2">
              {review.byType.map((type, index) => (
                <li
                  key={type.id}
                  className="yir-pop flex items-center gap-1.5 rounded-full bg-white/10 px-3 py-1.5 text-sm backdrop-blur"
                  style={delay(500 + index * 110)}
                >
                  {type.icon ? <span aria-hidden="true">{type.icon}</span> : null}
                  <span className="font-semibold tabular-nums">{format(type.touched)}</span>
                  <span className="text-white/75">{type.label}</span>
                </li>
              ))}
            </ul>
          ) : null}
          {totals.activeDays > 0 ? (
            <Line at={700} className="mt-6">
              <Plural
                value={totals.activeDays}
                one={`across ${activeDays} different day.`}
                other={`across ${activeDays} different days.`}
              />
            </Line>
          ) : null}
        </>
      ),
    });

    if (totals.completed > 0) {
      // Finishes only, to match the count; attended events have their own total.
      const finished = review.completed.filter((item) => !item.attended);
      const wall = finished.slice(0, 18);
      const firstEntity = finished[0]?.entity;
      slides.push({
        id: "completed",
        tone: ["#143d8f", "#081226"],
        duration: 7000,
        content: (
          <>
            <Eyebrow>
              <Trans>You finished</Trans>
            </Eyebrow>
            <Big at={100} className="mt-3">
              <CountUp value={totals.completed} delay={200} />
            </Big>
            <div className="mt-6 grid grid-cols-6 gap-1.5">
              {wall.map((item, index) => (
                <div key={item.entity.id} className="yir-pop" style={delay(400 + index * 70)}>
                  <ReviewCover entity={item.entity} link={false} className="w-full rounded" />
                </div>
              ))}
            </div>
            {firstEntity ? (
              <Line at={600 + wall.length * 70} className="mt-6 text-base">
                <Trans>
                  It started with{" "}
                  <EntityTitle entity={firstEntity} language={language} className="font-semibold" />
                  .
                </Trans>
              </Line>
            ) : null}
          </>
        ),
      });
    }

    const totalsByMonth = review.months.map(monthTotal);
    const peak = peakIndex(totalsByMonth);
    if (peak !== undefined) {
      const month = formatMonth(new Date(year, peak, 1));
      const max = Math.max(1, ...totalsByMonth);
      const peakCount = format(totalsByMonth[peak]);
      slides.push({
        id: "month",
        tone: ["#5a1d06", "#1a0b14"],
        duration: 6000,
        content: (
          <>
            <Eyebrow>
              <Trans>Your busiest month</Trans>
            </Eyebrow>
            <Big at={100} className="mt-3 text-[clamp(3rem,15vw,5.5rem)]">
              {month}
            </Big>
            <div className="mt-8 grid h-40 grid-cols-12 items-end gap-1.5">
              {totalsByMonth.map((value, index) => (
                <div key={index} className="flex h-full flex-col justify-end gap-1">
                  <span
                    className={cn(
                      "yir-grow w-full rounded-t-[4px]",
                      index === peak ? "bg-white" : "bg-white/25",
                    )}
                    style={{ height: `${(value / max) * 100}%`, ...delay(300 + index * 60) }}
                  />
                  <span className="text-center text-[10px] text-white/60">
                    {formatMonthShort(new Date(year, index, 1))}
                  </span>
                </div>
              ))}
            </div>
            <Line at={1100} className="mt-6">
              <Plural
                value={totalsByMonth[peak]}
                one={`${peakCount} moment on your shelf in a single month.`}
                other={`${peakCount} moments on your shelf in a single month.`}
              />
            </Line>
          </>
        ),
      });
    }

    if (totals.episodes > 0) {
      const binge = review.biggestBinge;
      const bingeDate = binge ? formatDay(binge.date) : "";
      slides.push({
        id: "episodes",
        tone: ["#00574a", "#05141a"],
        duration: 6500,
        content: (
          <>
            <Eyebrow>
              <Trans>Episodes watched</Trans>
            </Eyebrow>
            <Big at={100} className="mt-3">
              <CountUp value={totals.episodes} delay={200} />
            </Big>
            {binge ? (
              <div className="yir-rise mt-8 flex items-center gap-4" style={delay(700)}>
                <ReviewCover entity={binge.entity} link={false} className="w-20 rounded-lg" />
                <div className="min-w-0">
                  <p className="text-xs tracking-[0.2em] text-white/60 uppercase">
                    <Trans>Biggest binge</Trans>
                  </p>
                  <EntityTitle
                    entity={binge.entity}
                    language={language}
                    as="p"
                    className="mt-1 line-clamp-2 text-lg leading-tight font-semibold"
                  />
                  <p className="mt-1 text-sm text-white/75">
                    <Plural
                      value={binge.count}
                      one={`# episode on ${bingeDate}`}
                      other={`# episodes on ${bingeDate}`}
                    />
                  </p>
                </div>
              </div>
            ) : null}
          </>
        ),
      });
    }

    const streak = review.longestStreak;
    if (streak && streak.days >= 3) {
      const start = formatDay(streak.start);
      const end = formatDay(streak.end);
      const weekdayPeak = peakIndex(review.weekdays);
      const weekday =
        weekdayPeak !== undefined ? formatWeekday(new Date(2024, 0, 1 + weekdayPeak)) : undefined;
      slides.push({
        id: "streak",
        tone: ["#7a2e00", "#1c0d05"],
        duration: 5500,
        content: (
          <>
            <Eyebrow>
              <Trans>Your longest streak</Trans>
            </Eyebrow>
            <Big at={100} className="mt-3">
              <CountUp value={streak.days} delay={200} duration={900} />
            </Big>
            <Line at={300} className="mt-2 text-2xl font-semibold text-white">
              <Trans>days in a row</Trans>
            </Line>
            <Line at={600} className="mt-6">
              <Trans>
                From {start} to {end}.
              </Trans>
            </Line>
            {weekday ? (
              <Line at={900} className="mt-2 text-white/70">
                <Trans>Your favourite day of the week: {weekday}.</Trans>
              </Line>
            ) : null}
          </>
        ),
      });
    }

    const [first, ...runnersUp] = review.topRated;
    if (first) {
      slides.push({
        id: "top",
        tone: ["#3d1a78", "#0d0820"],
        duration: 7000,
        content: (
          <>
            <Eyebrow>
              <Trans>Your highest rated</Trans>
            </Eyebrow>
            <div className="mt-6 flex items-end gap-4">
              <div className="yir-pop w-36 shrink-0 sm:w-44" style={delay(150)}>
                <ReviewCover
                  entity={first.entity}
                  link={false}
                  className="w-full rounded-xl shadow-2xl"
                />
              </div>
              <div className="yir-rise min-w-0 pb-1" style={delay(450)}>
                <EntityTitle
                  entity={first.entity}
                  language={language}
                  as="p"
                  className="line-clamp-3 text-2xl leading-tight font-bold"
                />
                <RatingScore
                  value={first.rating.value}
                  max={first.rating.max}
                  className="mt-2 text-base [&_svg]:size-4 [&_svg]:fill-[#f2a600] [&_svg]:text-[#f2a600]"
                />
              </div>
            </div>
            {runnersUp.length > 0 ? (
              <ol className="mt-6 flex flex-col gap-2">
                {runnersUp.slice(0, 3).map((item, index) => (
                  <li
                    key={item.entity.id}
                    className="yir-rise flex items-center gap-3"
                    style={delay(800 + index * 150)}
                  >
                    <span className="w-4 text-right text-sm font-bold text-white/60 tabular-nums">
                      {index + 2}
                    </span>
                    <ReviewCover entity={item.entity} link={false} className="w-9 rounded" />
                    <EntityTitle
                      entity={item.entity}
                      language={language}
                      className="min-w-0 flex-1 truncate text-sm font-medium"
                    />
                    <RatingScore
                      value={item.rating.value}
                      max={item.rating.max}
                      className="text-xs"
                    />
                  </li>
                ))}
              </ol>
            ) : null}
          </>
        ),
      });
    }

    const mentioned = review.mostMentioned[0];
    if (mentioned && totals.journalDays > 0) {
      const journalDays = format(totals.journalDays);
      slides.push({
        id: "journal",
        tone: ["#6b1240", "#160814"],
        duration: 6000,
        content: (
          <>
            <Eyebrow>
              <Trans>On your mind</Trans>
            </Eyebrow>
            <div className="yir-pop mt-6 w-32" style={delay(150)}>
              <ReviewCover
                entity={mentioned.entity}
                link={false}
                className="w-full rounded-xl shadow-2xl"
              />
            </div>
            <Line at={450} className="mt-6 text-2xl font-semibold text-white">
              <Trans>
                You wrote about{" "}
                <EntityTitle
                  entity={mentioned.entity}
                  language={language}
                  className="underline decoration-[#ee7fac] decoration-4 underline-offset-4"
                />{" "}
                on <Plural value={mentioned.count} one="# day" other="# days" />.
              </Trans>
            </Line>
            <Line at={800} className="mt-4 text-white/70">
              <Plural
                value={totals.journalDays}
                one={`Your journal mentioned something on ${journalDays} day this year.`}
                other={`Your journal mentioned something on ${journalDays} days this year.`}
              />
            </Line>
          </>
        ),
      });
    }

    const journey = review.longestJourney;
    if (journey && journey.days >= 7) {
      // Spanning a new year, both ends need theirs or the dates read backwards.
      const crossesYear = journey.started.slice(0, 4) !== journey.completed.slice(0, 4);
      const start = crossesYear ? formatDayWithYear(journey.started) : formatDay(journey.started);
      const end = crossesYear ? formatDayWithYear(journey.completed) : formatDay(journey.completed);
      slides.push({
        id: "journey",
        tone: ["#0e4d2a", "#06130c"],
        duration: 6000,
        content: (
          <>
            <Eyebrow>
              <Trans>The long way round</Trans>
            </Eyebrow>
            <div className="mt-6 flex items-center gap-4">
              <div className="yir-pop w-24 shrink-0" style={delay(150)}>
                <ReviewCover entity={journey.entity} link={false} className="w-full rounded-lg" />
              </div>
              <EntityTitle
                entity={journey.entity}
                language={language}
                as="p"
                className="yir-rise line-clamp-3 text-xl leading-tight font-bold"
              />
            </div>
            <Big at={450} className="mt-8">
              <CountUp value={journey.days} delay={500} />
            </Big>
            <Line at={600} className="mt-2 text-2xl font-semibold text-white">
              <Trans>days from start to finish</Trans>
            </Line>
            <Line at={900} className="mt-4 text-white/70">
              <Trans>
                {start} → {end}
              </Trans>
            </Line>
          </>
        ),
      });
    }

    const decades = review.releaseDecades;
    const oldest = review.oldestRelease;
    if (decades.length >= 2 && oldest) {
      const max = Math.max(...decades.map((item) => item.count));
      const oldestYear = oldest.year;
      slides.push({
        id: "decades",
        tone: ["#4a3a07", "#140f04"],
        duration: 6000,
        content: (
          <>
            <Eyebrow>
              <Trans>Through the decades</Trans>
            </Eyebrow>
            <Big at={100} className="mt-3 text-[clamp(2.5rem,12vw,4.25rem)] whitespace-nowrap">
              {oldestYear} → {year}
            </Big>
            <ul className="mt-8 flex flex-col gap-2">
              {decades.map((item, index) => {
                const decade = item.decade;
                return (
                  <li key={decade} className="flex items-center gap-3 text-sm">
                    <span className="w-14 shrink-0 text-white/70 tabular-nums">
                      <Trans>{decade}s</Trans>
                    </span>
                    <span
                      className="yir-rise h-3 origin-left rounded-r-[4px] bg-[#f2a600]"
                      style={{ width: `${(item.count / max) * 70}%`, ...delay(300 + index * 90) }}
                    />
                    <span className="text-white/70 tabular-nums">{format(item.count)}</span>
                  </li>
                );
              })}
            </ul>
            <Line at={900} className="mt-6 text-base">
              <Trans>
                Oldest of all:{" "}
                <EntityTitle entity={oldest.entity} language={language} className="font-semibold" />{" "}
                ({oldestYear}).
              </Trans>
            </Line>
          </>
        ),
      });
    }

    const copy = PERSONA_COPY[persona];
    slides.push({
      id: "persona",
      tone: ["#1d0b4f", "#4b0d2c"],
      duration: 6000,
      content: (
        <>
          <Eyebrow>
            <Trans>Your {year} in one word</Trans>
          </Eyebrow>
          <SparklesIcon className="yir-pop mt-8 size-10 text-[#f7b6d0]" style={delay(150)} />
          <Big
            at={300}
            className="mt-4 bg-gradient-to-br from-white to-[#f7b6d0] bg-clip-text text-[clamp(2.75rem,13vw,4.75rem)] text-transparent"
          >
            {i18n._(copy.title)}
          </Big>
          <Line at={700} className="mt-6">
            {i18n._(copy.line)}
          </Line>
        </>
      ),
    });

    const stats = [
      { value: totals.completed, label: <Trans>finished</Trans> },
      { value: totals.started, label: <Trans>started</Trans> },
      { value: totals.episodes, label: <Trans>episodes</Trans> },
      { value: totals.events, label: <Trans>events</Trans> },
      { value: totals.journalDays, label: <Trans>journal days</Trans> },
      { value: totals.activeDays, label: <Trans>active days</Trans> },
    ].filter((stat) => stat.value > 0);
    const topPick = review.topRated[0]?.entity ?? review.completed[0]?.entity;
    slides.push({
      id: "outro",
      tone: ["#101828", "#05060a"],
      duration: Number.POSITIVE_INFINITY,
      content: (
        <>
          <div
            className="yir-pop rounded-3xl border border-white/10 bg-white/[0.06] p-5 shadow-2xl backdrop-blur"
            style={delay(100)}
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <p className="text-xs tracking-[0.2em] text-white/60 uppercase">
                  <Trans>Year in Review</Trans>
                </p>
                <p className="bg-gradient-to-br from-white via-[#f7b6d0] to-[#f2a600] bg-clip-text text-6xl font-black tracking-tighter text-transparent">
                  {year}
                </p>
                <p className="mt-1 text-sm font-semibold">{i18n._(copy.title)}</p>
              </div>
              {topPick ? (
                <ReviewCover entity={topPick} link={false} className="w-20 rounded-lg shadow-xl" />
              ) : null}
            </div>
            <dl className="mt-5 grid grid-cols-3 gap-x-3 gap-y-4">
              {stats.map((stat, index) => (
                <div key={index}>
                  <dd className="text-2xl font-bold tabular-nums">{format(stat.value)}</dd>
                  <dt className="text-xs text-white/60">{stat.label}</dt>
                </div>
              ))}
            </dl>
          </div>
          <div className="yir-rise mt-6 flex flex-wrap justify-center gap-2" style={delay(400)}>
            <StoryButton onClick={actions.onReplay}>
              <RotateCcwIcon className="size-4" />
              <Trans>Replay</Trans>
            </StoryButton>
            <StoryButton onClick={actions.onCopy}>
              <ClipboardCopyIcon className="size-4" />
              <Trans>Copy summary</Trans>
            </StoryButton>
            <StoryButton onClick={actions.onClose} primary>
              <Trans>See the full review</Trans>
            </StoryButton>
          </div>
        </>
      ),
    });

    return slides;
  }, [
    review,
    persona,
    actions,
    i18n,
    language,
    format,
    formatDay,
    formatDayWithYear,
    formatMonth,
    formatMonthShort,
    formatWeekday,
  ]);
}

function StoryButton({
  onClick,
  primary,
  children,
}: {
  onClick: () => void;
  primary?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      data-story-control
      onClick={onClick}
      className={cn(
        "inline-flex h-10 items-center gap-2 rounded-full px-4 text-sm font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-white/60",
        primary
          ? "bg-white text-black hover:bg-white/90"
          : "bg-white/10 text-white hover:bg-white/20",
      )}
    >
      {children}
    </button>
  );
}

/**
 * The review as a story: full-screen slides that advance on their own, with
 * progress segments on top. Tap the right of the screen (or →) for the next
 * slide, the left (or ←) to go back, press and hold (or Space) to pause, Esc to
 * leave. With reduced motion the slides hold still and wait for you.
 */
export function ReviewStory({
  review,
  persona,
  open,
  onOpenChange,
  onCopy,
}: {
  review: YearInReviewResponse;
  persona: Persona;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCopy: () => void;
}) {
  const { t } = useLingui();
  const reduced = usePrefersReducedMotion();
  const [index, setIndex] = useState(0);
  const [held, setHeld] = useState(false);
  const [pausedByUser, setPausedByUser] = useState(false);
  const pressedAt = useRef(0);

  const close = useCallback(() => onOpenChange(false), [onOpenChange]);
  const replay = useCallback(() => {
    setIndex(0);
    setPausedByUser(false);
  }, []);
  const actions = useMemo(
    () => ({ onReplay: replay, onCopy, onClose: close }),
    [replay, onCopy, close],
  );
  const slides = useSlides(review, persona, actions);
  const last = slides.length - 1;
  const slide = slides[Math.min(index, last)];
  const paused = held || pausedByUser;

  useEffect(() => {
    if (open) {
      setIndex(0);
      setPausedByUser(false);
    }
  }, [open]);

  const next = useCallback(() => setIndex((current) => Math.min(current + 1, last)), [last]);
  const previous = useCallback(() => setIndex((current) => Math.max(current - 1, 0)), []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "ArrowRight") {
      event.preventDefault();
      next();
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      previous();
    } else if (event.key === " " && !(event.target as HTMLElement).closest("button")) {
      event.preventDefault();
      setPausedByUser((value) => !value);
    }
  };

  const isControl = (event: PointerEvent) =>
    Boolean((event.target as HTMLElement).closest("[data-story-control],a,button"));
  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (isControl(event)) return;
    pressedAt.current = performance.now();
    setHeld(true);
  };
  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    if (!held) return;
    setHeld(false);
    // A short press is a tap; a long one was a hold to read, so it doesn't move.
    if (performance.now() - pressedAt.current > 250) return;
    const { left, width } = event.currentTarget.getBoundingClientRect();
    if (event.clientX - left < width / 3) previous();
    else next();
  };

  const autoAdvance = !reduced && Number.isFinite(slide.duration);
  const year = review.year;

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="yir-fade fixed inset-0 z-50 bg-black/90 backdrop-blur-sm" />
        <DialogPrimitive.Content
          onKeyDown={onKeyDown}
          aria-describedby={undefined}
          className="fixed inset-0 z-50 flex items-center justify-center outline-none sm:p-6"
        >
          <DialogPrimitive.Title className="sr-only">
            <Trans>Your {year} in review</Trans>
          </DialogPrimitive.Title>
          <div
            className="relative isolate flex h-dvh w-full max-w-[30rem] flex-col overflow-hidden text-white shadow-2xl transition-[background] duration-700 select-none sm:h-[min(100%,52rem)] sm:rounded-3xl"
            style={{ background: `linear-gradient(160deg, ${slide.tone[0]}, ${slide.tone[1]})` }}
            onPointerDown={onPointerDown}
            onPointerUp={onPointerUp}
            onPointerCancel={() => setHeld(false)}
            onPointerLeave={() => setHeld(false)}
          >
            <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
              <div className="yir-glow absolute -top-24 -right-24 size-80 rounded-full bg-white/10 blur-3xl" />
              <div
                className="yir-glow absolute -bottom-32 -left-20 size-96 rounded-full bg-white/[0.07] blur-3xl"
                style={{ animationDelay: "-5s" }}
              />
            </div>

            <div className="flex gap-1 px-3 pt-3" aria-hidden="true">
              {slides.map((item, position) => (
                <div
                  key={item.id}
                  className="h-[3px] flex-1 overflow-hidden rounded-full bg-white/25"
                >
                  {position < index || (position === index && !autoAdvance) ? (
                    <div className="h-full w-full bg-white" />
                  ) : position === index ? (
                    <div
                      key={`${item.id}-${index}`}
                      className="h-full w-full origin-left bg-white"
                      style={{
                        animation: `yir-progress ${item.duration}ms linear both`,
                        animationPlayState: paused ? "paused" : "running",
                      }}
                      onAnimationEnd={next}
                    />
                  ) : null}
                </div>
              ))}
            </div>

            <div className="flex items-center justify-between px-3 pt-2">
              <span className="text-xs font-medium text-white/70 tabular-nums">
                {index + 1} / {slides.length}
              </span>
              <div className="flex items-center gap-1">
                {autoAdvance ? (
                  <button
                    type="button"
                    data-story-control
                    onClick={() => setPausedByUser((value) => !value)}
                    aria-label={pausedByUser ? t`Resume` : t`Pause`}
                    className="flex size-9 items-center justify-center rounded-full text-white/80 hover:bg-white/10 hover:text-white focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:outline-none"
                  >
                    {pausedByUser ? (
                      <PlayIcon className="size-4" />
                    ) : (
                      <PauseIcon className="size-4" />
                    )}
                  </button>
                ) : null}
                <DialogPrimitive.Close
                  data-story-control
                  aria-label={t`Close`}
                  className="flex size-9 items-center justify-center rounded-full text-white/80 hover:bg-white/10 hover:text-white focus-visible:ring-2 focus-visible:ring-white/60 focus-visible:outline-none"
                >
                  <XIcon className="size-5" />
                </DialogPrimitive.Close>
              </div>
            </div>

            <div
              key={slide.id}
              className="relative isolate flex min-h-0 flex-1 flex-col justify-center overflow-hidden px-7 pb-10"
              aria-live="polite"
            >
              {slide.content}
            </div>
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
