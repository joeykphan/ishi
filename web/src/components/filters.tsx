import type { Month } from "../api/generated";
import type { OwnerFilter } from "../hooks/filters";
import { useHousehold } from "../hooks/household";
import { addMonths, currentMonth, formatMonth } from "../lib/month";
import { Icon } from "./icons";
import { Segmented } from "./ui";

export function MonthSwitcher({ month, onChange }: { month: Month; onChange: (month: Month) => void }) {
  const isCurrent = month >= currentMonth();
  return (
    <div className="inline-flex items-center rounded-lg border border-border bg-surface">
      <button
        type="button"
        aria-label="Previous month"
        className="grid size-9 place-items-center rounded-l-lg text-muted hover:bg-surface-2 hover:text-text"
        onClick={() => {
          onChange(addMonths(month, -1));
        }}
      >
        <Icon name="chevronLeft" />
      </button>
      <span aria-live="polite" className="min-w-28 px-1 text-center text-sm font-medium tnum sm:min-w-32">
        {formatMonth(month)}
      </span>
      <button
        type="button"
        aria-label="Next month"
        disabled={isCurrent}
        className="grid size-9 place-items-center rounded-r-lg text-muted hover:bg-surface-2 hover:text-text disabled:opacity-30 disabled:hover:bg-transparent"
        onClick={() => {
          onChange(addMonths(month, 1));
        }}
      >
        <Icon name="chevronRight" />
      </button>
    </div>
  );
}

export function OwnerSwitch({ value, onChange }: { value: OwnerFilter; onChange: (value: OwnerFilter) => void }) {
  const { spouse } = useHousehold();
  const options: { value: OwnerFilter; label: string }[] = [
    { value: "both", label: "Both" },
    { value: "me", label: "Me" },
  ];
  if (spouse) options.push({ value: "spouse", label: spouse.name });
  return <Segmented label="Whose spending" value={value} options={options} onChange={onChange} />;
}
