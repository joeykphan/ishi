import { Link } from "react-router";
import { useAccounts, useCategories, useDashboard } from "../api/queries";
import type { Category, Transaction } from "../api/generated";
import { Amount, MerchantAvatar } from "../components/Amount";
import { MonthSwitcher, OwnerSwitch } from "../components/filters";
import { Card, cx, EmptyState, ErrorState, PageHeader, Skeleton, TransferBadge } from "../components/ui";
import { useMonthParam, useOwnerParam } from "../hooks/filters";
import { useHousehold } from "../hooks/household";
import { formatMonth, formatDay } from "../lib/month";
import { CategoryProgress } from "./dashboard/CategoryProgress";
import { KpiRow } from "./dashboard/Kpis";
import { ReviewQueue } from "./dashboard/ReviewQueue";
import { ChartLegend, SpendChart } from "./dashboard/SpendChart";

function RecentTransactions({ recent, categories }: { recent: Transaction[]; categories: Category[] }) {
  const byId = new Map(categories.map((c) => [c.id, c]));
  if (recent.length === 0) {
    return <EmptyState title="No transactions yet">New transactions show up here after each sync.</EmptyState>;
  }
  return (
    <ul className="divide-y divide-border pb-2">
      {recent.map((tx) => {
        const category = tx.category === null ? undefined : byId.get(tx.category);
        const transfer = tx.categorization.kind === "transfer";
        return (
          <li key={tx.id} className="flex items-center gap-3 px-4 py-2.5 sm:px-5">
            <MerchantAvatar name={tx.merchant} color={category?.color} />
            <div className="min-w-0 flex-1">
              <p className="flex min-w-0 items-center gap-2">
                <span className="truncate text-sm font-medium">{tx.merchant}</span>
                {transfer && <TransferBadge />}
              </p>
              <p className="truncate text-xs text-muted">
                {category?.name ?? "Needs review"} · {formatDay(tx.date)}
                {tx.status === "pending" ? " · Pending" : ""}
              </p>
            </div>
            <Amount cents={tx.amount} muted={transfer} className="text-sm" />
          </li>
        );
      })}
    </ul>
  );
}

function DashboardSkeleton() {
  return (
    <div role="status" aria-label="Loading dashboard" className="space-y-4">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {[0, 1, 2, 3].map((i) => (
          <Skeleton key={i} className={cx("h-28 rounded-2xl", i === 0 && "col-span-2 lg:col-span-1")} />
        ))}
      </div>
      <Skeleton className="h-80 rounded-2xl" />
    </div>
  );
}

export function DashboardPage() {
  const [month, setMonth] = useMonthParam();
  const { filter, owner, setFilter } = useOwnerParam();
  const dashboard = useDashboard({ month, owner });
  const categories = useCategories();
  const accounts = useAccounts();
  const { members, spouse } = useHousehold();
  const scope = {
    both: members.map((m) => m.name).join(" and "),
    me: "Just you",
    spouse: `Just ${spouse?.name ?? "your partner"}`,
  }[filter];

  const header = (
    <PageHeader
      title="Overview"
      subtitle={`${scope} · ${formatMonth(month)}`}
      actions={
        <>
          <OwnerSwitch value={filter} onChange={setFilter} />
          <MonthSwitcher month={month} onChange={setMonth} />
        </>
      }
    />
  );

  if (dashboard.isPending || categories.isPending) {
    return (
      <>
        {header}
        <DashboardSkeleton />
      </>
    );
  }
  if (dashboard.isError || categories.isError) {
    return (
      <>
        {header}
        <Card>
          <ErrorState
            error={dashboard.error ?? categories.error}
            onRetry={() => {
              void dashboard.refetch();
              void categories.refetch();
            }}
          />
        </Card>
      </>
    );
  }

  if (accounts.data?.length === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState
            icon="bank"
            title="Link a bank to get started"
            action={
              <Link to="/accounts" className="text-sm font-medium text-accent-ink hover:underline">
                Go to Accounts
              </Link>
            }
          >
            Ishi pulls transactions from your banks through Teller and keeps them up to date.
          </EmptyState>
        </Card>
      </>
    );
  }

  const data = dashboard.data;
  const budget = data.left_to_spend + data.spent;

  return (
    <>
      {header}
      <div className={cx("space-y-4 transition-opacity", dashboard.isPlaceholderData && "opacity-60")}>
        <KpiRow dashboard={data} month={month} />
        <div className="grid gap-4 lg:grid-cols-3">
          <div className="min-w-0 space-y-4 lg:col-span-2">
            <Card title="Spending this month" action={<ChartLegend month={month} budget={budget} />}>
              <div className="px-2 pt-1 pb-3 sm:px-3">
                <SpendChart data={data.cumulative_daily} month={month} budget={budget} />
              </div>
            </Card>
            <Card
              title="Categories"
              action={
                <Link to={`/budget?month=${month}`} className="text-xs font-medium text-accent-ink hover:underline">
                  Edit budget
                </Link>
              }
            >
              <CategoryProgress spending={data.by_category} categories={categories.data} month={month} />
            </Card>
          </div>
          <div className="min-w-0 space-y-4">
            <Card
              title={
                <span id="review" className="flex items-center gap-2 scroll-mt-20">
                  Needs review
                  {data.needs_review_count > 0 && (
                    <span className="rounded-full bg-accent-soft px-1.5 py-px text-xs text-accent-ink tnum">
                      {data.needs_review_count}
                    </span>
                  )}
                </span>
              }
            >
              <ReviewQueue owner={owner} categories={categories.data} />
            </Card>
            <Card
              title="Recent transactions"
              action={
                <Link
                  to={`/transactions?month=${month}`}
                  className="text-xs font-medium text-accent-ink hover:underline"
                >
                  See all
                </Link>
              }
            >
              <RecentTransactions recent={data.recent} categories={categories.data} />
            </Card>
          </div>
        </div>
      </div>
    </>
  );
}
