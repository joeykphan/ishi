import type { Money } from "../api/generated";

const full = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
const whole = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  maximumFractionDigits: 0,
});
const compact = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  notation: "compact",
  maximumFractionDigits: 1,
});

export type MoneyStyle = "full" | "whole" | "compact";

const formatters: Record<MoneyStyle, Intl.NumberFormat> = { full, whole, compact };

export function formatMoney(cents: Money, style: MoneyStyle = "full"): string {
  return formatters[style].format(cents / 100 || 0);
}

export function parseMoney(input: string): Money | null {
  const cleaned = input.replace(/[$,\s]/g, "");
  if (!/^-?\d*(\.\d{0,2})?$/.test(cleaned) || cleaned === "" || cleaned === "-") return null;
  return Math.round(Number(cleaned) * 100);
}

export function centsToInput(cents: Money): string {
  return (cents / 100).toFixed(2);
}
