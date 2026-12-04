import type { Money } from "../api/generated";
import { formatMoney, type MoneyStyle } from "../lib/money";
import { cx } from "./ui";

/** A signed amount. `muted` greys out money that only moved between the household's own accounts. */
export function Amount({
  cents,
  style = "full",
  className,
  muted = false,
}: {
  cents: Money;
  style?: MoneyStyle;
  className?: string;
  muted?: boolean;
}) {
  const inflow = cents > 0;
  const color = muted ? "text-muted" : inflow ? "text-good-ink" : "text-text";
  return (
    <span className={cx("tnum whitespace-nowrap", color, className)}>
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
