import { useDeferredValue, useState, type SyntheticEvent } from "react";
import {
  useAccounts,
  useCategories,
  useDeleteRule,
  useRulePreview,
  useRules,
  useSaveCategory,
  useSaveRule,
} from "../api/queries";
import type { Category, CategoryKind, Rule, RuleInput } from "../api/generated";
import { Amount } from "../components/Amount";
import { CategorySelect, groupCategories } from "../components/CategorySelect";
import { Icon } from "../components/icons";
import {
  Button,
  Card,
  cx,
  EmptyState,
  ErrorState,
  errorMessage,
  Field,
  inputClass,
  LoadingRows,
  PageHeader,
  Swatch,
} from "../components/ui";
import { makeMatch, matchLabel, type MatchKind } from "../lib/domain";
import { centsToInput, formatMoney, parseMoney } from "../lib/money";
import { formatDay } from "../lib/month";

export const PALETTE = ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"];

const kinds: { value: CategoryKind; label: string }[] = [
  { value: "expense", label: "Expense" },
  { value: "income", label: "Income" },
  { value: "transfer", label: "Transfer" },
];

type CategoryDraft = { name: string; group: string; kind: CategoryKind; color: string };

function CategoryForm({
  initial,
  groups,
  submitLabel,
  onSubmit,
  onCancel,
  pending,
  error,
}: {
  initial: CategoryDraft;
  groups: string[];
  submitLabel: string;
  onSubmit: (draft: CategoryDraft) => void;
  onCancel: () => void;
  pending: boolean;
  error: unknown;
}) {
  const [draft, setDraft] = useState(initial);
  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    onSubmit({ ...draft, name: draft.name.trim(), group: draft.group.trim() });
  };
  return (
    <form onSubmit={submit} className="space-y-3 rounded-xl bg-surface-2/60 p-4">
      <div className="grid gap-3 sm:grid-cols-3">
        <Field label="Name">
          <input
            className={inputClass}
            required
            value={draft.name}
            onChange={(e) => {
              setDraft({ ...draft, name: e.target.value });
            }}
          />
        </Field>
        <Field label="Group">
          <input
            className={inputClass}
            required
            list="category-groups"
            value={draft.group}
            onChange={(e) => {
              setDraft({ ...draft, group: e.target.value });
            }}
          />
          <datalist id="category-groups">
            {groups.map((g) => (
              <option key={g} value={g} />
            ))}
          </datalist>
        </Field>
        <Field label="Kind">
          <select
            className={inputClass}
            value={draft.kind}
            onChange={(e) => {
              const kind = kinds.find((k) => k.value === e.target.value)?.value;
              if (kind) setDraft({ ...draft, kind });
            }}
          >
            {kinds.map((k) => (
              <option key={k.value} value={k.value}>
                {k.label}
              </option>
            ))}
          </select>
        </Field>
      </div>
      <fieldset>
        <legend className="mb-1.5 text-xs font-medium text-muted">Color</legend>
        <div className="flex flex-wrap gap-2">
          {PALETTE.map((color) => (
            <label key={color} className="cursor-pointer">
              <input
                type="radio"
                name="color"
                className="peer sr-only"
                value={color}
                checked={draft.color === color}
                onChange={() => {
                  setDraft({ ...draft, color });
                }}
                aria-label={color}
              />
              <span
                className="block size-7 rounded-full ring-offset-2 ring-offset-surface peer-checked:ring-2 peer-checked:ring-text peer-focus-visible:ring-2 peer-focus-visible:ring-accent"
                style={{ background: color }}
              />
            </label>
          ))}
        </div>
      </fieldset>
      {error !== null && (
        <p role="alert" className="text-sm text-critical-ink">
          {errorMessage(error)}
        </p>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" disabled={pending}>
          {submitLabel}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

function CategoriesSection({ categories }: { categories: Category[] }) {
  const save = useSaveCategory();
  const [editing, setEditing] = useState<number | "new" | null>(null);
  const [showArchived, setShowArchived] = useState(false);
  const groups = [...new Set(categories.map((c) => c.group))];
  const archived = categories.filter((c) => c.archived);

  return (
    <Card
      title="Categories"
      action={
        <Button
          size="sm"
          icon="plus"
          onClick={() => {
            save.reset();
            setEditing("new");
          }}
        >
          New category
        </Button>
      }
    >
      <div className="space-y-4 px-4 pb-4 sm:px-5">
        {editing === "new" && (
          <CategoryForm
            initial={{
              name: "",
              group: groups[0] ?? "Essentials",
              kind: "expense",
              color: PALETTE[categories.length % PALETTE.length] ?? "#257de0",
            }}
            groups={groups}
            submitLabel="Create category"
            pending={save.isPending}
            error={save.error}
            onCancel={() => {
              setEditing(null);
            }}
            onSubmit={(draft) => {
              save.mutate(
                { id: null, create: draft },
                {
                  onSuccess: () => {
                    setEditing(null);
                  },
                },
              );
            }}
          />
        )}
        {categories.length === 0 && editing !== "new" && (
          <EmptyState
            icon="tag"
            title="No categories yet"
            action={
              <Button
                variant="primary"
                icon="plus"
                onClick={() => {
                  setEditing("new");
                }}
              >
                Create your first category
              </Button>
            }
          >
            Categories group your spending. Start with the big ones, such as Groceries, Housing, and Dining.
          </EmptyState>
        )}
        {groupCategories(categories).map(([group, list]) => (
          <div key={group}>
            <h3 className="text-[11px] font-semibold tracking-wide text-faint uppercase">{group}</h3>
            <ul className="divide-y divide-border">
              {list.map((category) =>
                editing === category.id ? (
                  <li key={category.id} className="py-2">
                    <CategoryForm
                      initial={category}
                      groups={groups}
                      submitLabel="Save"
                      pending={save.isPending}
                      error={save.error}
                      onCancel={() => {
                        setEditing(null);
                      }}
                      onSubmit={(draft) => {
                        save.mutate(
                          { id: category.id, patch: draft },
                          {
                            onSuccess: () => {
                              setEditing(null);
                            },
                          },
                        );
                      }}
                    />
                  </li>
                ) : (
                  <li key={category.id} className="flex items-center gap-3 py-2.5">
                    <Swatch color={category.color} className="size-3" />
                    <span className="min-w-0 flex-1 truncate text-sm font-medium">{category.name}</span>
                    {category.kind !== "expense" && (
                      <span className="rounded-full bg-surface-2 px-2 py-0.5 text-xs text-muted">
                        {kinds.find((k) => k.value === category.kind)?.label}
                      </span>
                    )}
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        save.reset();
                        setEditing(category.id);
                      }}
                    >
                      Edit
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-label={`Archive ${category.name}`}
                      onClick={() => {
                        save.mutate({ id: category.id, patch: { archived: true } });
                      }}
                    >
                      Archive
                    </Button>
                  </li>
                ),
              )}
            </ul>
          </div>
        ))}
        {archived.length > 0 && (
          <div>
            <button
              type="button"
              className="flex items-center gap-1 text-xs font-medium text-muted hover:text-text"
              aria-expanded={showArchived}
              onClick={() => {
                setShowArchived(!showArchived);
              }}
            >
              <Icon
                name={showArchived ? "chevronLeft" : "chevronRight"}
                width={12}
                height={12}
                className={cx(showArchived && "-rotate-90")}
              />
              {archived.length} archived
            </button>
            {showArchived && (
              <ul className="mt-1 divide-y divide-border">
                {archived.map((category) => (
                  <li key={category.id} className="flex items-center gap-3 py-2 text-sm text-muted">
                    <Swatch color={category.color} className="opacity-50" />
                    <span className="flex-1">{category.name}</span>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        save.mutate({ id: category.id, patch: { archived: false } });
                      }}
                    >
                      Restore
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </Card>
  );
}

type RuleDraft = { kind: MatchKind; value: string; category: number | null; min: string; max: string; account: string };

function toDraft(rule: Rule | null): RuleDraft {
  if (rule === null) return { kind: "merchant_equals", value: "", category: null, min: "", max: "", account: "" };
  return {
    kind: rule.matcher.type,
    value: rule.matcher.value,
    category: rule.category,
    min: rule.amount_min === null ? "" : centsToInput(rule.amount_min),
    max: rule.amount_max === null ? "" : centsToInput(rule.amount_max),
    account: rule.account === null ? "" : String(rule.account),
  };
}

function toRule(draft: RuleDraft): RuleInput | null {
  if (draft.value.trim() === "" || draft.category === null) return null;
  return {
    matcher: makeMatch(draft.kind, draft.value.trim()),
    amount_min: draft.min === "" ? null : parseMoney(draft.min),
    amount_max: draft.max === "" ? null : parseMoney(draft.max),
    account: draft.account === "" ? null : Number(draft.account),
    category: draft.category,
  };
}

const matchKinds: MatchKind[] = ["merchant_equals", "merchant_contains", "description_contains"];

const PREVIEW_LIMIT = 200;

function RulePreview({ rule }: { rule: RuleInput | null }) {
  const preview = useRulePreview(useDeferredValue(rule));
  if (rule === null) return <p className="text-xs text-muted">Fill in a match and a category to preview.</p>;
  if (preview.isPending) return <LoadingRows rows={2} label="Loading preview" />;
  if (preview.isError) return <p className="text-xs text-critical-ink">{errorMessage(preview.error)}</p>;
  const matches = preview.data;
  return (
    <div aria-label="Rule preview" role="region">
      <p className="text-xs font-medium text-muted">
        {matches.length === 0
          ? "No transactions match yet."
          : `Matches ${matches.length}${matches.length >= PREVIEW_LIMIT ? "+" : ""} transaction${matches.length === 1 ? "" : "s"}`}
      </p>
      {matches.length > 0 && (
        <ul className="mt-1.5 max-h-56 divide-y divide-border overflow-auto rounded-lg border border-border bg-surface">
          {matches.slice(0, 20).map((tx) => (
            <li key={tx.id} className="flex items-center gap-3 px-3 py-1.5 text-xs">
              <span className="w-12 shrink-0 text-muted tnum">{formatDay(tx.date)}</span>
              <span className="min-w-0 flex-1 truncate">
                <span className="font-medium">{tx.merchant}</span> <span className="text-muted">{tx.description}</span>
              </span>
              <Amount cents={tx.amount} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function RuleForm({ rule, categories, onDone }: { rule: Rule | null; categories: Category[]; onDone: () => void }) {
  const [draft, setDraft] = useState(() => toDraft(rule));
  const accounts = useAccounts();
  const save = useSaveRule();
  const candidate = toRule(draft);
  const badAmount =
    (draft.min !== "" && parseMoney(draft.min) === null) || (draft.max !== "" && parseMoney(draft.max) === null);

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    if (candidate === null || badAmount) return;
    save.mutate({ id: rule?.id ?? null, rule: candidate }, { onSuccess: onDone });
  };

  return (
    <form onSubmit={submit} className="space-y-3 rounded-xl bg-surface-2/60 p-4">
      <div className="grid gap-3 sm:grid-cols-[11rem_minmax(0,1fr)_12rem]">
        <Field label="When">
          <select
            className={inputClass}
            value={draft.kind}
            onChange={(e) => {
              const kind = matchKinds.find((k) => k === e.target.value);
              if (kind) setDraft({ ...draft, kind });
            }}
          >
            {matchKinds.map((k) => (
              <option key={k} value={k}>
                {matchLabel(k)}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Text">
          <input
            className={inputClass}
            required
            placeholder="Whole Foods"
            value={draft.value}
            onChange={(e) => {
              setDraft({ ...draft, value: e.target.value });
            }}
          />
        </Field>
        <Field label="Categorize as">
          <CategorySelect
            className="h-9 w-full text-sm"
            label="Rule category"
            placeholder="Pick a category"
            categories={categories}
            value={draft.category}
            onChange={(category) => {
              setDraft({ ...draft, category });
            }}
          />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
        <Field label="Min amount">
          <input
            className={inputClass}
            inputMode="decimal"
            placeholder="Any"
            value={draft.min}
            onChange={(e) => {
              setDraft({ ...draft, min: e.target.value });
            }}
          />
        </Field>
        <Field label="Max amount">
          <input
            className={inputClass}
            inputMode="decimal"
            placeholder="Any"
            value={draft.max}
            onChange={(e) => {
              setDraft({ ...draft, max: e.target.value });
            }}
          />
        </Field>
        <Field label="Account">
          <select
            className={inputClass}
            value={draft.account}
            onChange={(e) => {
              setDraft({ ...draft, account: e.target.value });
            }}
          >
            <option value="">Any account</option>
            {(accounts.data ?? []).map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </Field>
      </div>
      {badAmount && <p className="text-xs text-critical-ink">Amounts must be numbers, such as 25 or 12.50.</p>}
      <RulePreview rule={badAmount ? null : candidate} />
      {save.isError && (
        <p role="alert" className="text-sm text-critical-ink">
          {errorMessage(save.error)}
        </p>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" disabled={candidate === null || badAmount || save.isPending}>
          {rule === null ? "Create rule" : "Save rule"}
        </Button>
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

function RulesSection({ categories }: { categories: Category[] }) {
  const rules = useRules();
  const remove = useDeleteRule();
  const accounts = useAccounts();
  const [editing, setEditing] = useState<number | "new" | null>(null);
  const byId = new Map(categories.map((c) => [c.id, c]));

  return (
    <Card
      title="Rules"
      action={
        <Button
          size="sm"
          icon="plus"
          onClick={() => {
            setEditing("new");
          }}
        >
          New rule
        </Button>
      }
    >
      <div className="space-y-3 px-4 pb-4 sm:px-5">
        <p className="text-xs text-muted">Ishi checks rules from top to bottom. The first match sets the category.</p>
        {editing === "new" && (
          <RuleForm
            rule={null}
            categories={categories}
            onDone={() => {
              setEditing(null);
            }}
          />
        )}
        {rules.isPending ? (
          <LoadingRows rows={3} label="Loading rules" />
        ) : rules.isError ? (
          <ErrorState error={rules.error} onRetry={() => void rules.refetch()} />
        ) : rules.data.length === 0 && editing !== "new" ? (
          <EmptyState icon="list" title="No rules yet">
            Pick "Always categorize" when you fix a transaction, or add a rule here.
          </EmptyState>
        ) : (
          <ol className="divide-y divide-border">
            {rules.data.map((rule, index) => {
              if (editing === rule.id) {
                return (
                  <li key={rule.id} className="py-2">
                    <RuleForm
                      rule={rule}
                      categories={categories}
                      onDone={() => {
                        setEditing(null);
                      }}
                    />
                  </li>
                );
              }
              const category = byId.get(rule.category);
              const conditions = [
                rule.amount_min !== null ? `at least ${formatMoney(rule.amount_min)}` : null,
                rule.amount_max !== null ? `at most ${formatMoney(rule.amount_max)}` : null,
                rule.account !== null
                  ? `on ${accounts.data?.find((a) => a.id === rule.account)?.name ?? "one account"}`
                  : null,
              ].filter((c) => c !== null);
              return (
                <li key={rule.id} className="flex items-center gap-3 py-2.5 text-sm">
                  <span className="w-5 shrink-0 text-xs text-faint tnum">{index + 1}</span>
                  <div className="min-w-0 flex-1">
                    <p className="truncate">
                      <span className="text-muted">{matchLabel(rule.matcher.type)}</span>{" "}
                      <span className="font-medium">“{rule.matcher.value}”</span>
                      <span className="mx-1.5 text-faint">→</span>
                      <span className="inline-flex items-center gap-1.5 font-medium">
                        {category && <Swatch color={category.color} />}
                        {category?.name ?? "Unknown category"}
                      </span>
                    </p>
                    {conditions.length > 0 && <p className="text-xs text-muted">{conditions.join(", ")}</p>}
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      setEditing(rule.id);
                    }}
                  >
                    Edit
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={`Delete rule ${rule.matcher.value}`}
                    onClick={() => {
                      remove.mutate(rule.id);
                    }}
                  >
                    Delete
                  </Button>
                </li>
              );
            })}
          </ol>
        )}
      </div>
    </Card>
  );
}

export function CategoriesPage() {
  const categories = useCategories();
  return (
    <>
      <PageHeader
        title="Categories and rules"
        subtitle="Organize spending and teach Ishi how to sort new transactions."
      />
      {categories.isPending ? (
        <Card>
          <LoadingRows rows={6} label="Loading categories" />
        </Card>
      ) : categories.isError ? (
        <Card>
          <ErrorState error={categories.error} onRetry={() => void categories.refetch()} />
        </Card>
      ) : (
        <div className="grid gap-4 lg:grid-cols-2">
          <CategoriesSection categories={categories.data} />
          <RulesSection categories={categories.data} />
        </div>
      )}
    </>
  );
}
