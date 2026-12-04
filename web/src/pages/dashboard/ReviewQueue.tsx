import { useState } from "react";
import { Link } from "react-router";
import { useAccounts, useCategorize, useTransactions } from "../../api/queries";
import type { Category, Month, TransactionId, UserId } from "../../api/types";
import { Amount, MerchantAvatar } from "../../components/Amount";
import { CategoryAssign } from "../../components/CategoryAssign";
import { Icon } from "../../components/icons";
import { Button, EmptyState, ErrorState, errorMessage, LoadingRows } from "../../components/ui";
import { suggestCategory } from "../../lib/domain";
import { addMonths, formatDay } from "../../lib/month";

const VISIBLE = 5;

export function ReviewQueue({
  month,
  owner,
  categories,
}: {
  month: Month;
  owner: UserId | undefined;
  categories: Category[];
}) {
  const ownerFilter = owner === undefined ? {} : { owner };
  const queue = useTransactions({ month, uncategorized: true, ...ownerFilter });
  const thisMonth = useTransactions({ month });
  const lastMonth = useTransactions({ month: addMonths(month, -1) });
  const accounts = useAccounts();
  const categorize = useCategorize();
  const [accepted, setAccepted] = useState<ReadonlySet<TransactionId>>(new Set());

  if (queue.isPending) return <LoadingRows rows={3} label="Loading review queue" />;
  if (queue.isError) return <ErrorState error={queue.error} onRetry={() => void queue.refetch()} />;

  const history = [...(thisMonth.data?.transactions ?? []), ...(lastMonth.data?.transactions ?? [])];
  const items = queue.data.transactions.filter((tx) => !accepted.has(tx.id));
  const byId = new Map(categories.map((c) => [c.id, c]));

  if (items.length === 0) {
    return (
      <EmptyState icon="check" title="All caught up">
        Every transaction this month has a category.
      </EmptyState>
    );
  }

  const accept = (id: TransactionId, category: number) => {
    setAccepted((prev) => new Set(prev).add(id));
    categorize.mutate(
      { id, category, createRule: false },
      {
        onError: () => {
          setAccepted((prev) => {
            const next = new Set(prev);
            next.delete(id);
            return next;
          });
        },
      },
    );
  };

  return (
    <div className="pb-2">
      {categorize.isError && (
        <p role="alert" className="mx-4 mb-2 rounded-lg bg-critical-soft px-3 py-2 text-xs text-critical-ink sm:mx-5">
          {errorMessage(categorize.error)}
        </p>
      )}
      <ul aria-label="Needs review" className="divide-y divide-border">
        {items.slice(0, VISIBLE).map((tx) => {
          const suggestion = suggestCategory({ transaction: tx, history, categories });
          const suggested = suggestion === null ? undefined : byId.get(suggestion);
          const account = accounts.data?.find((a) => a.id === tx.account);
          return (
            <li key={tx.id} className="px-4 py-3 sm:px-5">
              <div className="flex items-center gap-3">
                <MerchantAvatar name={tx.merchant} color={suggested?.color} />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm font-medium">{tx.merchant}</p>
                  <p className="truncate text-xs text-muted">
                    {formatDay(tx.date)}
                    {account ? ` · ${account.name}` : ""}
                  </p>
                </div>
                <Amount cents={tx.amount} className="text-sm font-medium" />
              </div>
              <div className="mt-2.5 flex flex-wrap items-start gap-2 pl-11">
                {suggested && (
                  <Button
                    size="sm"
                    className="border-accent/30 bg-accent-soft text-accent-ink hover:bg-accent-soft hover:brightness-95"
                    aria-label={`Accept ${suggested.name} for ${tx.merchant}`}
                    onClick={() => {
                      accept(tx.id, suggested.id);
                    }}
                  >
                    <Icon name="check" width={14} height={14} />
                    {suggested.name}
                  </Button>
                )}
                <CategoryAssign
                  transaction={tx}
                  categories={categories}
                  compact
                  placeholder={suggested ? "Something else…" : "Pick a category…"}
                />
              </div>
            </li>
          );
        })}
      </ul>
      {items.length > VISIBLE && (
        <Link
          to={`/transactions?month=${month}&uncategorized=1`}
          className="block px-4 pt-2 pb-1 text-xs font-medium text-accent-ink hover:underline sm:px-5"
        >
          See all {items.length} in Transactions
        </Link>
      )}
    </div>
  );
}
