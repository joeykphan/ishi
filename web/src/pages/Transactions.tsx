import { useEffect, useState } from "react";
import { useSearchParams } from "react-router";
import { useAccounts, useCategories, useTransactionPages } from "../api/queries";
import type { AccountId, TransactionQuery } from "../api/generated";
import { Amount } from "../components/Amount";
import { CategoryAssign } from "../components/CategoryAssign";
import { CategorySelect } from "../components/CategorySelect";
import { MonthSwitcher, OwnerSwitch } from "../components/filters";
import { Icon } from "../components/icons";
import {
  Button,
  Card,
  cx,
  EmptyState,
  ErrorState,
  fieldBase,
  LoadingRows,
  PageHeader,
  TransferBadge,
} from "../components/ui";
import { useMonthParam, useOwnerParam } from "../hooks/filters";
import { categorizationNote } from "../lib/domain";
import { formatDay } from "../lib/month";

function useParam(name: string): [string | null, (value: string | null) => void] {
  const [params, setParams] = useSearchParams();
  return [
    params.get(name),
    (value) => {
      setParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (value === null || value === "") next.delete(name);
          else next.set(name, value);
          return next;
        },
        { replace: true },
      );
    },
  ];
}

function SearchBox({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => {
    if (draft === value) return;
    const timer = setTimeout(() => {
      onChange(draft);
    }, 250);
    return () => {
      clearTimeout(timer);
    };
  }, [draft, value, onChange]);
  return (
    <div className="relative min-w-0 flex-1 basis-full sm:basis-auto sm:max-w-xs">
      <Icon name="search" className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-faint" />
      <input
        type="search"
        aria-label="Search transactions"
        placeholder="Search merchant or description"
        className={cx(fieldBase, "h-9 w-full pr-3 pl-9 text-sm")}
        value={draft}
        onChange={(e) => {
          setDraft(e.target.value);
        }}
      />
    </div>
  );
}

export function TransactionsPage() {
  const [month, setMonth] = useMonthParam();
  const { filter: ownerFilter, owner, setFilter: setOwner } = useOwnerParam();
  const [category, setCategory] = useParam("category");
  const [account, setAccount] = useParam("account");
  const [uncategorized, setUncategorized] = useParam("uncategorized");
  const [q, setQ] = useParam("q");
  const categories = useCategories();
  const accounts = useAccounts();

  const query: Omit<TransactionQuery, "cursor"> = { month };
  if (category !== null) query.category = Number(category);
  if (account !== null) query.account = Number(account);
  if (owner !== undefined) query.owner = owner;
  if (uncategorized === "1") query.uncategorized = true;
  if (q !== null) query.q = q;
  const pages = useTransactionPages(query);

  const allCategories = categories.data ?? [];
  const byCategory = new Map(allCategories.map((c) => [c.id, c]));
  const byAccount = new Map((accounts.data ?? []).map((a) => [a.id, a]));
  const accountLabel = (id: AccountId) => {
    const a = byAccount.get(id);
    return a && `${a.name} ··${a.last4}`;
  };
  const rows = pages.data?.pages.flatMap((p) => p.items) ?? [];
  const filtered = category !== null || account !== null || uncategorized === "1" || (q ?? "") !== "";

  return (
    <>
      <PageHeader
        title="Transactions"
        actions={
          <>
            <OwnerSwitch value={ownerFilter} onChange={setOwner} />
            <MonthSwitcher month={month} onChange={setMonth} />
          </>
        }
      />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchBox value={q ?? ""} onChange={setQ} />
        <CategorySelect
          className="h-9 min-w-40 flex-none text-sm"
          label="Filter by category"
          placeholder="All categories"
          categories={allCategories}
          value={category === null ? null : Number(category)}
          onChange={(value) => {
            setCategory(String(value));
          }}
        />
        <select
          aria-label="Filter by account"
          className={cx(fieldBase, "h-9 min-w-40 flex-none px-3 text-sm")}
          value={account ?? ""}
          onChange={(e) => {
            setAccount(e.target.value);
          }}
        >
          <option value="">All accounts</option>
          {(accounts.data ?? []).map((a) => (
            <option key={a.id} value={a.id}>
              {a.name} ··{a.last4}
            </option>
          ))}
        </select>
        <label className="inline-flex h-9 items-center gap-2 rounded-lg border border-border bg-surface px-3 text-sm">
          <input
            type="checkbox"
            className="accent-[var(--accent)]"
            checked={uncategorized === "1"}
            onChange={(e) => {
              setUncategorized(e.target.checked ? "1" : null);
            }}
          />
          Needs review
        </label>
        {filtered && (
          <Button
            variant="ghost"
            icon="x"
            onClick={() => {
              setCategory(null);
              setAccount(null);
              setUncategorized(null);
              setQ(null);
            }}
          >
            Clear
          </Button>
        )}
      </div>

      <Card className="overflow-hidden">
        {pages.isPending ? (
          <LoadingRows rows={8} label="Loading transactions" />
        ) : pages.isError ? (
          <ErrorState error={pages.error} onRetry={() => void pages.refetch()} />
        ) : rows.length === 0 ? (
          <EmptyState icon="search" title={filtered ? "No matching transactions" : "No transactions this month"}>
            {filtered
              ? "Try a different search or clear the filters."
              : "Transactions appear here after your banks sync."}
          </EmptyState>
        ) : (
          <div className={cx("text-sm transition-opacity", pages.isPlaceholderData && "opacity-60")}>
            <div
              aria-hidden="true"
              className="hidden grid-cols-[4.5rem_minmax(0,1fr)_17rem_7rem] gap-4 border-b border-border bg-surface-2/60 px-5 py-2.5 text-xs font-medium text-muted md:grid"
            >
              <span>Date</span>
              <span>Merchant</span>
              <span>Category</span>
              <span className="text-right">Amount</span>
            </div>
            <ul aria-label="Transactions" className="divide-y divide-border">
              {rows.map((tx) => {
                const cat = tx.category === null ? undefined : byCategory.get(tx.category);
                const acct = byAccount.get(tx.account);
                const transfer = tx.categorization.kind === "transfer";
                return (
                  <li
                    key={tx.id}
                    className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4 gap-y-2 px-4 py-3 md:grid-cols-[4.5rem_minmax(0,1fr)_17rem_7rem] md:px-5"
                  >
                    <span className="hidden pt-0.5 whitespace-nowrap text-muted tnum md:block">
                      {formatDay(tx.date)}
                    </span>
                    <div className="min-w-0">
                      <p className="flex min-w-0 items-center gap-2">
                        <span className="truncate font-medium">{tx.merchant}</span>
                        {transfer && <TransferBadge />}
                      </p>
                      <p className="truncate text-xs text-muted">
                        <span className="md:hidden">{formatDay(tx.date)} · </span>
                        {acct ? `${acct.name} ··${acct.last4}` : tx.description}
                        {tx.status === "pending" ? " · Pending" : ""}
                      </p>
                    </div>
                    <div className="col-span-2 row-start-2 min-w-0 md:col-span-1 md:col-start-3 md:row-start-1">
                      <CategoryAssign transaction={tx} categories={allCategories} />
                      <p className="mt-1 text-[11px] text-faint">
                        {cat ? categorizationNote(tx, accountLabel) : "Needs review"}
                      </p>
                    </div>
                    <Amount
                      cents={tx.amount}
                      muted={transfer}
                      className="text-right font-medium md:col-start-4 md:row-start-1"
                    />
                  </li>
                );
              })}
            </ul>
          </div>
        )}
        {pages.hasNextPage && (
          <div className="border-t border-border p-3 text-center">
            <Button onClick={() => void pages.fetchNextPage()} disabled={pages.isFetchingNextPage}>
              {pages.isFetchingNextPage ? "Loading…" : "Load more"}
            </Button>
          </div>
        )}
      </Card>
    </>
  );
}
