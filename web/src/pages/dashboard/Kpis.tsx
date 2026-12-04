import type { ReactNode } from "react";
import type { Dashboard, Month } from "../../api/types";
import { cx } from "../../components/ui";
import { formatMoney } from "../../lib/money";
import { daysInMonth, todayInMonth } from "../../lib/month";

function Tile({
  label,
  value,
  detail,
  hero = false,
  tone = "default",
}: {
  label: string;
  value: string;
  detail: ReactNode;
  hero?: boolean;
  tone?: "default" | "critical";
}) {
  return (
    <div
      className={cx(
        "flex min-w-0 flex-col rounded-2xl border border-border bg-surface p-4 shadow-[0_1px_2px_rgba(0,0,0,0.04)] sm:p-5",
      )}
    >
      <dt className="text-xs font-medium text-muted">{label}</dt>
      <dd
        className={cx(
          "mt-1 truncate font-semibold tracking-tight",
          hero ? "text-3xl sm:text-4xl" : "text-2xl",
          tone === "critical" ? "text-critical-ink" : "text-text",
        )}
      >
        {value}
      </dd>
      <dd className="mt-1 text-xs text-muted">{detail}</dd>
    </div>
  );
}

export function KpiRow({ dashboard, month }: { dashboard: Dashboard; month: Month }) {
  const budgeted = dashboard.by_category.reduce((sum, c) => sum + c.assigned, 0);
  const today = todayInMonth(month);
  const asOfDay = today ?? daysInMonth(month);
  const lastMonthByNow = dashboard.cumulative_daily.find((d) => d.day === asOfDay)?.last_month ?? null;
  const daysLeft = today === null ? 0 : daysInMonth(month) - today + 1;
  const over = dashboard.left_to_spend < 0;
  const net = dashboard.income - dashboard.spent;

  let leftDetail: ReactNode = `of ${formatMoney(budgeted, "whole")} budgeted`;
  if (over) leftDetail = `Over the ${formatMoney(budgeted, "whole")} budget`;
  else if (daysLeft > 0)
    leftDetail = `About ${formatMoney(Math.floor(dashboard.left_to_spend / daysLeft), "whole")} a day for ${daysLeft} days`;

  let spentDetail: ReactNode = "No spending last month to compare";
  if (lastMonthByNow !== null) {
    const diff = dashboard.spent - lastMonthByNow;
    const word = diff > 0 ? "more" : "less";
    spentDetail = (
      <>
        <span className={diff > 0 ? "text-critical-ink" : "text-good-ink"}>
          {diff > 0 ? "▲" : "▼"} {formatMoney(Math.abs(diff), "whole")} {word}
        </span>{" "}
        than last month {today === null ? "" : "by today"}
      </>
    );
  }

  return (
    <dl className="grid grid-cols-2 gap-3 lg:grid-cols-4">
      <Tile
        hero
        label={over ? "Over budget" : "Left to spend"}
        value={formatMoney(Math.abs(dashboard.left_to_spend), "whole")}
        detail={leftDetail}
        tone={over ? "critical" : "default"}
      />
      <Tile label="Spent" value={formatMoney(dashboard.spent, "whole")} detail={spentDetail} />
      <Tile
        label="Income"
        value={formatMoney(dashboard.income, "whole")}
        detail={`${net >= 0 ? "Saved" : "Short"} ${formatMoney(Math.abs(net), "whole")} so far`}
      />
      <Tile
        label="Needs review"
        value={String(dashboard.needs_review_count)}
        detail={
          dashboard.needs_review_count === 0 ? (
            "All caught up"
          ) : (
            <a href="#review" className="font-medium text-accent-ink hover:underline">
              Review transactions
            </a>
          )
        }
      />
    </dl>
  );
}
