import { Plural, Trans } from "@lingui/react/macro";
import { useQuery } from "@tanstack/react-query";
import { ArrowRightIcon, SparklesIcon } from "lucide-react";
import { useMemo } from "react";
import { Link } from "react-router-dom";

import { yearInReviewQuery } from "@/api/queries";
import { hasActivity } from "@/lib/year-in-review";

import { ReviewCover } from "./parts";
import { yearCovers } from "./review-hero";

/** The way in from Statistics: the default year's review, teased with its
 * covers. Renders nothing until that year has something to show. */
export function YearInReviewBanner() {
  const review = useQuery(yearInReviewQuery(undefined)).data;
  const covers = useMemo(() => (review ? yearCovers(review, 5) : []), [review]);
  if (!review || !hasActivity(review)) return null;
  const year = review.year;
  const { completed, activeDays } = review.totals;

  return (
    <Link
      to={`/statistics/year-in-review/${year}`}
      className="group relative isolate flex items-center gap-4 overflow-hidden rounded-xl bg-[#07080c] p-4 text-white shadow-md transition-shadow hover:shadow-lg focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none sm:p-5"
    >
      <div
        aria-hidden="true"
        className="absolute inset-0 -z-10 bg-[radial-gradient(ellipse_at_top_left,rgba(37,125,224,0.45),transparent_60%),radial-gradient(ellipse_at_bottom_right,rgba(226,77,139,0.4),transparent_55%)]"
      />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="flex items-center gap-1.5 text-xs font-semibold tracking-[0.2em] text-white/70 uppercase">
          <SparklesIcon className="size-3.5" aria-hidden="true" />
          <Trans>Year in Review</Trans>
        </span>
        <span className="text-xl font-bold tracking-tight sm:text-2xl">
          <Trans>Your {year}, retold</Trans>
        </span>
        <span className="text-sm text-white/75">
          {completed > 0 ? (
            <Plural
              value={completed}
              one="# finished, plus the days, streaks and favourites behind it."
              other="# finished, plus the days, streaks and favourites behind them."
            />
          ) : (
            <Plural
              value={activeDays}
              one="# active day, and the streaks and favourites behind it."
              other="# active days, and the streaks and favourites behind them."
            />
          )}
        </span>
      </div>
      {covers.length > 0 ? (
        <div aria-hidden="true" className="hidden shrink-0 -space-x-6 sm:flex">
          {covers.map((cover, index) => (
            <ReviewCover
              key={cover.id}
              entity={cover}
              link={false}
              className="w-14 rounded-md shadow-lg ring-2 ring-[#07080c] transition-transform duration-300 group-hover:-translate-y-1"
              style={{ rotate: `${(index - (covers.length - 1) / 2) * 5}deg` }}
            />
          ))}
        </div>
      ) : null}
      <ArrowRightIcon className="size-5 shrink-0 transition-transform group-hover:translate-x-0.5" />
    </Link>
  );
}
