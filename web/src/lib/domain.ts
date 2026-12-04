import type { Alert, Categorization, Pace, RuleMatch } from "../api/generated";

export type Tone = "neutral" | "good" | "warning" | "critical";

export function paceTone(pace: Pace): Tone {
  switch (pace.kind) {
    case "no_budget":
      return "neutral";
    case "on_track":
      return "good";
    case "at_risk":
      return "warning";
    case "over":
      return "critical";
    default: {
      const exhaustive: never = pace;
      return exhaustive;
    }
  }
}

export function paceLabel(pace: Pace): string {
  switch (pace.kind) {
    case "no_budget":
      return "No budget";
    case "on_track":
      return "On track";
    case "at_risk":
      return "At risk";
    case "over":
      return "Over";
    default: {
      const exhaustive: never = pace;
      return exhaustive;
    }
  }
}

export function alertTone(alert: Alert): Tone {
  return alert.kind === "over" ? "critical" : "warning";
}

export function categorizationLabel(categorization: Categorization): string {
  switch (categorization.kind) {
    case "uncategorized":
      return "Needs review";
    case "manual":
      return "Set by hand";
    case "rule":
      return "Rule";
    case "model":
      return `Auto, ${Math.round(categorization.confidence * 100)}% sure`;
    case "provider":
      return "From bank category";
    case "transfer":
      return "Transfer between your accounts";
    default: {
      const exhaustive: never = categorization;
      return exhaustive;
    }
  }
}

export type MatchKind = RuleMatch["type"];

const matchLabels: Record<MatchKind, string> = {
  merchant_equals: "Merchant is",
  merchant_contains: "Merchant contains",
  description_contains: "Description contains",
};

export function matchLabel(kind: MatchKind): string {
  return matchLabels[kind];
}

export function makeMatch(type: MatchKind, value: string): RuleMatch {
  return { type, value };
}
