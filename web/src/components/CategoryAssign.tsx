import { useState } from "react";
import { useCategorize } from "../api/queries";
import type { Category, CategoryId, Transaction } from "../api/generated";
import { CategorySelect } from "./CategorySelect";
import { Button, errorMessage } from "./ui";

export function CategoryAssign({
  transaction,
  categories,
  placeholder,
  compact = false,
}: {
  transaction: Transaction;
  categories: Category[];
  placeholder?: string;
  compact?: boolean;
}) {
  const [pending, setPending] = useState<CategoryId | null>(null);
  const categorize = useCategorize();
  const pendingCategory = categories.find((c) => c.id === pending);

  const save = (createRule: boolean) => {
    if (pending === null) return;
    categorize.mutate(
      { id: transaction.id, category: pending, createRule },
      {
        onSuccess: () => {
          setPending(null);
        },
      },
    );
  };

  return (
    <div className="min-w-0">
      <CategorySelect
        categories={categories}
        value={pending ?? transaction.category}
        label={`Category for ${transaction.merchant}`}
        {...(compact ? { className: "h-8 w-40 text-xs" } : {})}
        {...(placeholder === undefined ? {} : { placeholder })}
        onChange={(value) => {
          setPending(value === transaction.category ? null : value);
        }}
      />
      {pendingCategory && (
        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          <Button
            size="sm"
            variant="primary"
            disabled={categorize.isPending}
            onClick={() => {
              save(false);
            }}
          >
            Just this one
          </Button>
          <Button
            size="sm"
            disabled={categorize.isPending}
            onClick={() => {
              save(true);
            }}
          >
            Always categorize {transaction.merchant} as {pendingCategory.name}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              setPending(null);
            }}
          >
            Cancel
          </Button>
          {categorize.isError && (
            <p role="alert" className="w-full text-xs text-critical-ink">
              {errorMessage(categorize.error)}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
