import type { Alert, Category, CategorySpend, Month } from "../../api/types";
import { EmptyState, StatusBadge, Swatch } from "../../components/ui";
import { paceFor, paceLabel, paceTone, type Tone } from "../../lib/domain";
import { formatMoney } from "../../lib/money";
import { elapsedFraction } from "../../lib/month";

const barColor: Record<Tone, string> = {
  neutral: "var(--faint)",
  good: "var(--accent)",
  warning: "var(--warning)",
  critical: "var(--critical)",
};

type Row = CategorySpend & { info: Category };

function ProgressRow({ row, alerts, fraction }: { row: Row; alerts: Alert[]; fraction: number }) {
  const pace = paceFor({ category: row.category, alerts, assigned: row.assigned });
  const tone = paceTone(pace);
  const ratio = row.assigned > 0 ? Math.min(row.spent / row.assigned, 1) : row.spent > 0 ? 1 : 0;
  const left = row.assigned - row.spent;
  const showTick = row.assigned > 0 && fraction > 0 && fraction < 1;

  return (
    <li className="py-2.5">
      <div className="flex items-center gap-2 text-sm">
        <Swatch color={row.info.color} />
        <span className="min-w-0 flex-1 truncate font-medium">{row.info.name}</span>
        {tone === "warning" || tone === "critical" ? <StatusBadge tone={tone}>{paceLabel(pace)}</StatusBadge> : null}
        <span className="text-muted tnum">
          <span className="font-medium text-text">{formatMoney(row.spent, "whole")}</span>
          {row.assigned > 0 && <> / {formatMoney(row.assigned, "whole")}</>}
        </span>
      </div>
      <div className="mt-1.5 flex items-center gap-3">
        <div
          role="progressbar"
          aria-label={`${row.info.name} spending`}
          aria-valuemin={0}
          aria-valuemax={row.assigned}
          aria-valuenow={row.spent}
          aria-valuetext={`${formatMoney(row.spent)} of ${formatMoney(row.assigned)}, ${paceLabel(pace)}`}
          className="relative h-1.5 flex-1 rounded-full bg-surface-2"
        >
          <div
            className="h-full rounded-full transition-[width] duration-500"
            style={{ width: `${ratio * 100}%`, background: barColor[tone] }}
          />
          {showTick && (
            <span
              title="Where spending would be at an even pace"
              className="absolute -top-1 h-3.5 w-0.5 -translate-x-1/2 rounded-full bg-text/45"
              style={{ left: `${fraction * 100}%` }}
            />
          )}
        </div>
        <span className="w-24 text-right text-xs text-muted tnum">
          {row.assigned === 0
            ? "No budget"
            : left >= 0
              ? `${formatMoney(left, "whole")} left`
              : `${formatMoney(-left, "whole")} over`}
        </span>
      </div>
    </li>
  );
}

export function CategoryProgress({
  spending,
  categories,
  alerts,
  month,
}: {
  spending: CategorySpend[];
  categories: Category[];
  alerts: Alert[];
  month: Month;
}) {
  const byId = new Map(categories.map((c) => [c.id, c]));
  const groups = new Map<string, Row[]>();
  for (const spend of spending) {
    const info = byId.get(spend.category);
    if (!info || (spend.spent === 0 && spend.assigned === 0)) continue;
    const list = groups.get(info.group) ?? [];
    list.push({ ...spend, info });
    groups.set(info.group, list);
  }
  const fraction = elapsedFraction(month);

  if (groups.size === 0) {
    return (
      <EmptyState icon="wallet" title="Nothing budgeted yet">
        Assign amounts on the Budget page to track each category here.
      </EmptyState>
    );
  }

  return (
    <div className="px-4 pb-3 sm:px-5">
      {[...groups].map(([group, rows]) => (
        <div key={group} className="mt-2 first:mt-0">
          <h3 className="pt-2 text-[11px] font-semibold tracking-wide text-faint uppercase">{group}</h3>
          <ul className="divide-y divide-border">
            {rows
              .sort((a, b) => b.spent - a.spent)
              .map((row) => (
                <ProgressRow key={row.category} row={row} alerts={alerts} fraction={fraction} />
              ))}
          </ul>
        </div>
      ))}
    </div>
  );
}
