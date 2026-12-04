import type {
  Alert,
  Categorization,
  Category,
  CategoryId,
  Pace,
  RuleMatch,
  Transaction,
} from "../api/types";

export type Tone = "neutral" | "good" | "warning" | "critical";

export function paceTone(pace: Pace): Tone {
  if (pace === "NoBudget") return "neutral";
  if (pace === "OnTrack") return "good";
  if (pace === "Over") return "critical";
  return "warning";
}

export function paceLabel(pace: Pace): string {
  if (pace === "NoBudget") return "No budget";
  if (pace === "OnTrack") return "On track";
  if (pace === "Over") return "Over";
  return "At risk";
}

export function paceFor({
  category,
  alerts,
  assigned,
}: {
  category: CategoryId;
  alerts: Alert[];
  assigned: number;
}): Pace {
  const alert = alerts.find((a) => a.category === category);
  if (alert) return alert.pace;
  return assigned > 0 ? "OnTrack" : "NoBudget";
}

export function categorizationLabel(categorization: Categorization): string {
  if (categorization === "Uncategorized") return "Needs review";
  if ("Manual" in categorization) return "Set by hand";
  if ("Rule" in categorization) return "Rule";
  return `Auto, ${Math.round(categorization.Model.confidence * 100)}% sure`;
}

export function describeMatch(matcher: RuleMatch): { kind: string; value: string } {
  if ("MerchantEquals" in matcher) return { kind: "Merchant is", value: matcher.MerchantEquals };
  if ("MerchantContains" in matcher)
    return { kind: "Merchant contains", value: matcher.MerchantContains };
  return { kind: "Description contains", value: matcher.DescriptionContains };
}

export type MatchKind = "MerchantEquals" | "MerchantContains" | "DescriptionContains";

export function matchKind(matcher: RuleMatch): MatchKind {
  if ("MerchantEquals" in matcher) return "MerchantEquals";
  if ("MerchantContains" in matcher) return "MerchantContains";
  return "DescriptionContains";
}

export function makeMatch(kind: MatchKind, value: string): RuleMatch {
  switch (kind) {
    case "MerchantEquals":
      return { MerchantEquals: value };
    case "MerchantContains":
      return { MerchantContains: value };
    case "DescriptionContains":
      return { DescriptionContains: value };
    default: {
      const exhaustive: never = kind;
      return exhaustive;
    }
  }
}

export function suggestCategory({
  transaction,
  history,
  categories,
}: {
  transaction: Transaction;
  history: Transaction[];
  categories: Category[];
}): CategoryId | null {
  const active = new Set(categories.filter((c) => !c.archived).map((c) => c.id));
  const counts = new Map<CategoryId, number>();
  for (const tx of history) {
    if (tx.merchant !== transaction.merchant || tx.category === null || !active.has(tx.category))
      continue;
    counts.set(tx.category, (counts.get(tx.category) ?? 0) + 1);
  }
  let best: CategoryId | null = null;
  let bestCount = 0;
  for (const [id, count] of counts) {
    if (count > bestCount) {
      best = id;
      bestCount = count;
    }
  }
  if (best !== null) return best;

  const providerCategory = transaction.provider_category?.toLowerCase();
  if (providerCategory === undefined) return null;
  const byName = categories.find(
    (c) => !c.archived && c.name.toLowerCase().includes(providerCategory),
  );
  return byName?.id ?? null;
}

export function categoryIndex(categories: Category[]): Map<CategoryId, Category> {
  return new Map(categories.map((c) => [c.id, c]));
}
