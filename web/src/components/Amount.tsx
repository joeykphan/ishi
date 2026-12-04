import type { Money } from "../api/generated";
import { formatMoney, type MoneyStyle } from "../lib/money";
import { cx } from "./ui";

export function Amount({ cents, style = "full", className }: { cents: Money; style?: MoneyStyle; className?: string }) {
  const inflow = cents > 0;
  return (
    <span className={cx("tnum whitespace-nowrap", inflow ? "text-good-ink" : "text-text", className)}>
      {inflow ? "+" : ""}
      {formatMoney(Math.abs(cents), style)}
    </span>
  );
}

export function MerchantAvatar({ name, color }: { name: string; color: string | undefined }) {
  return (
    <span
      aria-hidden="true"
      className="grid size-8 shrink-0 place-items-center rounded-full text-xs font-semibold text-text"
      style={{ background: color ? `color-mix(in oklab, ${color} 18%, var(--surface))` : "var(--surface-2)" }}
    >
      {name.slice(0, 1).toUpperCase()}
    </span>
  );
}
