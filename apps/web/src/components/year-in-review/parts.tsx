import type { MessageDescriptor } from "@lingui/core";
import { msg } from "@lingui/core/macro";
import { Trans, useLingui } from "@lingui/react/macro";
import { ArrowDownRightIcon, ArrowUpRightIcon } from "lucide-react";
import { type CSSProperties, type ReactNode, useEffect, useState } from "react";
import { Link } from "react-router-dom";

import { AssetImage } from "@/components/assets/asset-image";
import { CoverFallback } from "@/components/assets/cover-fallback";
import { EntityTitle } from "@/components/entities/entity-title";
import { useTitleLanguage } from "@/lib/language";
import { useNumberFormat } from "@/lib/locale";
import { cn } from "@/lib/utils";
import type { EntitySummary, YearInReviewMonth } from "@/types/api";

/** The five activity kinds, in the palette's validated series order. */
export const SERIES: {
  key: keyof YearInReviewMonth;
  label: MessageDescriptor;
  color: string;
}[] = [
  { key: "completed", label: msg`Finished`, color: "var(--yir-completed)" },
  { key: "started", label: msg`Started`, color: "var(--yir-started)" },
  { key: "episodes", label: msg`Episodes`, color: "var(--yir-episodes)" },
  { key: "events", label: msg`Events`, color: "var(--yir-events)" },
  { key: "journal", label: msg`Journal mentions`, color: "var(--yir-journal)" },
];

export function usePrefersReducedMotion() {
  const [reduced, setReduced] = useState(
    () =>
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches,
  );
  useEffect(() => {
    const query = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    if (!query) return;
    const update = () => setReduced(query.matches);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);
  return reduced;
}

/** A number that counts up to its value once, easing out. The animated text is
 * hidden from assistive tech, which reads the final value instead. */
export function CountUp({
  value,
  duration = 1400,
  delay = 0,
  className,
}: {
  value: number;
  duration?: number;
  delay?: number;
  className?: string;
}) {
  const format = useNumberFormat();
  const reduced = usePrefersReducedMotion();
  const [shown, setShown] = useState(reduced ? value : 0);
  useEffect(() => {
    if (reduced) {
      setShown(value);
      return;
    }
    let frame = 0;
    const start = performance.now() + delay;
    const tick = (now: number) => {
      const progress = Math.min(1, Math.max(0, (now - start) / duration));
      setShown(Math.round(value * (1 - (1 - progress) ** 3)));
      if (progress < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [value, duration, delay, reduced]);
  return (
    <span className={cn("tabular-nums", className)}>
      <span aria-hidden="true">{format(shown)}</span>
      <span className="sr-only">{format(value)}</span>
    </span>
  );
}

/** A cover that falls back to the type's placeholder, optionally a link. */
export function ReviewCover({
  entity,
  className,
  link = true,
  style,
}: {
  entity: EntitySummary;
  className?: string;
  link?: boolean;
  style?: CSSProperties;
}) {
  const language = useTitleLanguage();
  const image = (
    <AssetImage
      src={entity.image}
      className="size-full object-cover"
      fallback={<CoverFallback type={entity.type} className="size-full" />}
    />
  );
  const classes = cn(
    "block aspect-[2/3] shrink-0 overflow-hidden rounded-md bg-muted shadow-sm ring-1 ring-black/5",
    className,
  );
  if (!link) {
    return (
      <span className={classes} style={style}>
        {image}
      </span>
    );
  }
  return (
    <Link
      to={`/entities/${encodeURIComponent(entity.id)}`}
      className={cn(
        classes,
        "transition-transform hover:-translate-y-0.5 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
      )}
      style={style}
    >
      <EntityTitle entity={entity} language={language} className="sr-only" />
      {image}
    </Link>
  );
}

/** A titled card on the review page. */
export function ReviewSection({
  title,
  description,
  action,
  className,
  children,
}: {
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section className={cn("min-w-0 rounded-xl border bg-card p-4 sm:p-5", className)}>
      <header className="mb-4 flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-base font-semibold tracking-tight">{title}</h2>
          {description ? (
            <p className="mt-0.5 text-xs text-muted-foreground">{description}</p>
          ) : null}
        </div>
        {action}
      </header>
      {children}
    </section>
  );
}

/** "▲ 12% vs 2025" — only when last year gives a base to compare against. */
export function Delta({ change, previousYear }: { change?: number; previousYear: number }) {
  const { t } = useLingui();
  const format = useNumberFormat();
  if (change === undefined) return null;
  if (change === 0) {
    return (
      <span className="text-xs text-muted-foreground">
        <Trans>same as {previousYear}</Trans>
      </span>
    );
  }
  const up = change > 0;
  const amount = format(Math.abs(change));
  const Icon = up ? ArrowUpRightIcon : ArrowDownRightIcon;
  return (
    <span
      className="inline-flex items-center gap-0.5 text-xs text-muted-foreground"
      title={up ? t`${amount}% more than ${previousYear}` : t`${amount}% less than ${previousYear}`}
    >
      <Icon className={cn("size-3", up ? "text-foreground" : "text-muted-foreground")} />
      <span className="tabular-nums">
        {up ? (
          <Trans>
            {amount}% vs {previousYear}
          </Trans>
        ) : (
          <Trans>
            −{amount}% vs {previousYear}
          </Trans>
        )}
      </span>
    </span>
  );
}

/** A small color key: the swatch carries identity, the text stays in text ink. */
export function Swatch({ color, className }: { color: string; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn("inline-block size-2.5 shrink-0 rounded-[3px]", className)}
      style={{ background: color }}
    />
  );
}
