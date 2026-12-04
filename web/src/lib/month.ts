import type { IsoDate, Month } from "../api/types";

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

export function monthOf(date: Date): Month {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}`;
}

export function currentMonth(): Month {
  return monthOf(new Date());
}

export function isMonth(value: string): boolean {
  return /^\d{4}-(0[1-9]|1[0-2])$/.test(value);
}

function parts(month: Month): { year: number; month: number } {
  const [y, m] = month.split("-");
  return { year: Number(y), month: Number(m) };
}

export function addMonths(month: Month, delta: number): Month {
  const { year, month: m } = parts(month);
  return monthOf(new Date(year, m - 1 + delta, 1));
}

export function daysInMonth(month: Month): number {
  const { year, month: m } = parts(month);
  return new Date(year, m, 0).getDate();
}

export function formatMonth(month: Month): string {
  const { year, month: m } = parts(month);
  return new Date(year, m - 1, 1).toLocaleDateString("en-US", { month: "long", year: "numeric" });
}

export function shortMonth(month: Month): string {
  const { year, month: m } = parts(month);
  return new Date(year, m - 1, 1).toLocaleDateString("en-US", { month: "short" });
}

export function elapsedFraction(month: Month, today: Date = new Date()): number {
  const now = monthOf(today);
  if (month < now) return 1;
  if (month > now) return 0;
  return today.getDate() / daysInMonth(month);
}

export function todayInMonth(month: Month, today: Date = new Date()): number | null {
  return monthOf(today) === month ? today.getDate() : null;
}

export function formatDay(date: IsoDate): string {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y ?? 0, (m ?? 1) - 1, d ?? 1).toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
  });
}

export function formatDateTime(iso: string): string {
  return new Date(iso).toLocaleString("en-US", {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}
