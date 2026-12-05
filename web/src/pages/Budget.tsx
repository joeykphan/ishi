import { useState } from "react";
import { flushSync } from "react-dom";
import { useApplySuggestions, useBudget, useCategories, useSetAssigned } from "../api/queries";
import type { Alert, BudgetLineView, Category, Month } from "../api/generated";
import { MonthSwitcher } from "../components/filters";
import { Icon } from "../components/icons";
import {
  Button,
  Card,
  cx,
  EmptyState,
  ErrorState,
  errorMessage,
  LoadingRows,
  PageHeader,
  StatusBadge,
  Swatch,
} from "../components/ui";
import { alertTone, paceLabel, paceTone } from "../lib/domain";
import { centsToInput, formatMoney, parseMoney } from "../lib/money";
import { formatMonth } from "../lib/month";
import { useMonthParam } from "../hooks/filters";

function AssignedInput({ line, name, month }: { line: BudgetLineView; name: string; month: Month }) {
  const [draft, setDraft] = useState<string | null>(null);
  const setAssigned = useSetAssigned(month);
  const invalid = draft !== null && parseMoney(draft) === null;

  const commit = () => {
    if (draft === null) return;
    const cents = parseMoney(draft);
    if (cents === null) return;
    setDraft(null);
    if (cents !== line.assigned) setAssigned.mutate({ category: line.category, assigned: cents });
  };

  return (
    <div className="relative">
      <input
        aria-label={`Assigned to ${name}`}
        inputMode="decimal"
        aria-invalid={invalid}
        className={cx(
          "h-8 w-full rounded-md border bg-transparent px-2 text-right text-sm tnum transition hover:border-border focus:border-accent focus:bg-surface focus:outline-none",
          invalid ? "border-critical" : "border-transparent",
          setAssigned.isPending && "opacity-60",
        )}
        value={draft ?? formatMoney(line.assigned)}
        onFocus={(e) => {
          // Render the raw amount before selecting it, or the re-render drops the selection.
          flushSync(() => {
            setDraft(centsToInput(line.assigned));
          });
          e.target.select();
        }}
        onChange={(e) => {
          setDraft(e.target.value);
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setDraft(null);
            e.currentTarget.blur();
          }
        }}
      />
      {setAssigned.isError && (
        <p role="alert" className="absolute right-0 text-[11px] text-critical-ink">
          {errorMessage(setAssigned.error)}
        </p>
      )}
    </div>
  );
}

function AvailablePill({ cents }: { cents: number }) {
  return (
    <span
      className={cx(
        "inline-block rounded-full px-2 py-0.5 text-sm font-medium tnum",
        cents > 0 && "bg-good-soft text-good-ink",
        cents === 0 && "bg-surface-2 text-muted",
        cents < 0 && "bg-critical-soft text-critical-ink",
      )}
    >
      {formatMoney(cents)}
    </span>
  );
}

function AlertList({ alerts, categories }: { alerts: Alert[]; categories: Map<number, Category> }) {
  if (alerts.length === 0) return null;
  return (
    <Card className="mb-4">
      <ul aria-label="Alerts" className="divide-y divide-border">
        {alerts.map((alert) => {
          const name = categories.get(alert.category)?.name ?? "A category";
          const message =
            alert.kind === "over"
              ? `${name} is ${formatMoney(alert.overspent, "whole")} over budget. Move money from another category to cover it.`
              : `${name} is on pace to overspend by ${formatMoney(alert.projected_overspend, "whole")} this month.`;
          return (
            <li key={alert.category} className="flex items-center gap-3 px-4 py-3 text-sm sm:px-5">
              <StatusBadge tone={alertTone(alert)}>{alert.kind === "over" ? "Over" : "At risk"}</StatusBadge>
              <span className="min-w-0">{message}</span>
            </li>
          );
        })}
      </ul>
    </Card>
  );
}

const grid =
  "grid grid-cols-[minmax(0,1fr)_6rem_6.5rem] items-center gap-2 sm:gap-3 sm:grid-cols-[minmax(0,1fr)_8rem_7rem_7rem_8rem]";

export function BudgetPage() {
  const [month, setMonth] = useMonthParam();
  const budget = useBudget(month);
  const categories = useCategories();
  const apply = useApplySuggestions(month);

  const header = (
    <PageHeader
      title="Budget"
      subtitle={formatMonth(month)}
      actions={
        <>
          <Button
            icon="sparkle"
            onClick={() => {
              apply.mutate();
            }}
            disabled={apply.isPending || !budget.isSuccess}
          >
            {apply.isPending ? "Applying…" : "Apply suggestions"}
          </Button>
          <MonthSwitcher month={month} onChange={setMonth} />
        </>
      }
    />
  );

  if (budget.isPending || categories.isPending) {
    return (
      <>
        {header}
        <Card>
          <LoadingRows rows={8} label="Loading budget" />
        </Card>
      </>
    );
  }
  if (budget.isError || categories.isError) {
    return (
      <>
        {header}
        <Card>
          <ErrorState
            error={budget.error ?? categories.error}
            onRetry={() => {
              void budget.refetch();
              void categories.refetch();
            }}
          />
        </Card>
      </>
    );
  }

  const byId = new Map(categories.data.map((c) => [c.id, c]));
  const groups = new Map<string, { line: BudgetLineView; category: Category }[]>();
  for (const line of budget.data.lines) {
    const category = byId.get(line.category);
    if (!category || category.archived) continue;
    const list = groups.get(category.group) ?? [];
    list.push({ line, category });
    groups.set(category.group, list);
  }
  const { totals } = budget.data;

  return (
    <>
      {header}
      {apply.isSuccess && (
        <p
          role="status"
          className="mb-4 flex items-center gap-2 rounded-xl bg-good-soft px-4 py-2.5 text-sm text-good-ink"
        >
          <Icon name="check" /> Applied suggested amounts from your last six months of spending.
        </p>
      )}
      {apply.isError && (
        <p role="alert" className="mb-4 rounded-xl bg-critical-soft px-4 py-2.5 text-sm text-critical-ink">
          {errorMessage(apply.error)}
        </p>
      )}
      <AlertList alerts={budget.data.alerts} categories={byId} />

      <dl className="mb-4 grid grid-cols-3 gap-3">
        {[
          { label: "Assigned", value: totals.assigned },
          { label: "Spent", value: -totals.activity },
          { label: "Available", value: totals.available },
        ].map((item) => (
          <div key={item.label} className="rounded-2xl border border-border bg-surface px-4 py-3">
            <dt className="text-xs text-muted">{item.label}</dt>
            <dd
              className={cx(
                "mt-0.5 text-lg font-semibold tracking-tight sm:text-xl",
                item.label === "Available" && item.value < 0 && "text-critical-ink",
              )}
            >
              {formatMoney(item.value, "whole")}
            </dd>
          </div>
        ))}
      </dl>

      <Card className="overflow-hidden">
        {groups.size === 0 ? (
          <EmptyState icon="tag" title="No expense categories">
            Create categories on the Categories page, then assign money to them here.
          </EmptyState>
        ) : (
          <div className="text-sm">
            <div
              aria-hidden="true"
              className={cx(
                grid,
                "border-b border-border bg-surface-2/60 px-4 py-2.5 text-xs font-medium text-muted sm:px-5",
              )}
            >
              <span>Category</span>
              <span className="text-right">Assigned</span>
              <span className="hidden text-right sm:block">Activity</span>
              <span className="hidden text-right sm:block">Rollover</span>
              <span className="text-right">Available</span>
            </div>
            {[...groups].map(([group, rows]) => (
              <section key={group} aria-label={group}>
                <h2 className="border-b border-border bg-surface-2/30 px-4 py-1.5 text-[11px] font-semibold tracking-wide text-faint uppercase sm:px-5">
                  {group}
                </h2>
                <ul className="divide-y divide-border">
                  {rows.map(({ line, category }) => {
                    const tone = paceTone(line.pace);
                    return (
                      <li key={line.category} className={cx(grid, "px-4 py-2 sm:px-5")} aria-label={category.name}>
                        <div className="flex min-w-0 items-center gap-2">
                          <Swatch color={category.color} />
                          <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                            <p className="font-medium sm:truncate">{category.name}</p>
                            {tone === "warning" && <StatusBadge tone={tone}>{paceLabel(line.pace)}</StatusBadge>}
                            <p className="w-full text-xs text-muted tnum sm:hidden">
                              {formatMoney(-line.activity, "whole")} spent
                            </p>
                          </div>
                        </div>
                        <AssignedInput line={line} name={category.name} month={month} />
                        <span className="hidden text-right text-muted tnum sm:block">{formatMoney(line.activity)}</span>
                        <span className="hidden text-right text-muted tnum sm:block">{formatMoney(line.rollover)}</span>
                        <span className="text-right">
                          <AvailablePill cents={line.available} />
                        </span>
                      </li>
                    );
                  })}
                </ul>
              </section>
            ))}
          </div>
        )}
      </Card>
    </>
  );
}
