import { EntityTitle } from "@/components/entities/entity-title";
import { Badge } from "@/components/ui/badge";
import { useTitleLanguage } from "@/lib/language";
import { cn } from "@/lib/utils";
import type { CalendarDay } from "@/types/api";

export function CalendarDayCell({
  day,
  selected,
  today,
  onSelect,
}: {
  day: CalendarDay;
  selected: boolean;
  today: boolean;
  onSelect: (date: string) => void;
}) {
  const dayNumber = Number(day.date.slice(8, 10));
  const language = useTitleLanguage();

  // `day.items` is already one entry per entity (the core merges same-entity,
  // same-day facets), so no client-side dedup is needed.
  const items = day.items;

  return (
    <button
      type="button"
      onClick={() => onSelect(day.date)}
      aria-pressed={selected}
      aria-current={today ? "date" : undefined}
      className={cn(
        "flex min-h-14 min-w-0 flex-col gap-2 border-r border-b p-1 text-left hover:bg-accent sm:min-h-28 sm:p-2",
        selected && "bg-accent",
      )}
    >
      {/* Top-align so the day number sits at the same height whether or not a
          (taller) count badge is present — `items-center` dropped badged numbers
          a couple px below their badge-less neighbors. A phone's cell is too
          narrow for the two side by side, so there the count goes underneath. */}
      <div className="flex flex-col items-center gap-0.5 sm:flex-row sm:items-start sm:justify-between sm:gap-2">
        <span
          className={cn(
            "text-xs leading-5 font-medium",
            today &&
              "min-w-5 rounded-full bg-primary px-1 text-center text-primary-foreground tabular-nums",
          )}
        >
          {dayNumber}
        </span>
        {items.length > 0 ? (
          <Badge variant="secondary" className={cn("px-1 sm:px-2", selected && "bg-background")}>
            {items.length}
          </Badge>
        ) : null}
      </div>

      <div className="hidden min-w-0 flex-col gap-1 sm:flex">
        {items.slice(0, 3).map((item) => (
          <EntityTitle
            key={`${item.date}-${item.entity.id}`}
            as="span"
            entity={item.entity}
            language={language}
            className="truncate text-xs text-muted-foreground"
          />
        ))}
        {items.length > 3 ? (
          <span className="text-xs text-muted-foreground">+{items.length - 3}</span>
        ) : null}
      </div>
    </button>
  );
}
