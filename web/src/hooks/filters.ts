import { useSearchParams } from "react-router";
import type { Month, UserId } from "../api/generated";
import { currentMonth, isMonth } from "../lib/month";
import { useHousehold } from "./household";

export type OwnerFilter = "both" | "me" | "spouse";

function isOwnerFilter(value: string | null): value is OwnerFilter {
  return value === "both" || value === "me" || value === "spouse";
}

export function useMonthParam(): [Month, (month: Month) => void] {
  const [params, setParams] = useSearchParams();
  const raw = params.get("month");
  const month = raw !== null && isMonth(raw) ? raw : currentMonth();
  return [
    month,
    (next) => {
      setParams(
        (prev) => {
          const copy = new URLSearchParams(prev);
          copy.set("month", next);
          return copy;
        },
        { replace: true },
      );
    },
  ];
}

export function useOwnerParam(): {
  filter: OwnerFilter;
  owner: UserId | undefined;
  setFilter: (filter: OwnerFilter) => void;
} {
  const [params, setParams] = useSearchParams();
  const { me, spouse } = useHousehold();
  const raw = params.get("owner");
  const filter = isOwnerFilter(raw) ? raw : "both";
  const owner = filter === "me" ? me?.id : filter === "spouse" ? spouse?.id : undefined;
  return {
    filter,
    owner,
    setFilter: (next) => {
      setParams(
        (prev) => {
          const copy = new URLSearchParams(prev);
          if (next === "both") copy.delete("owner");
          else copy.set("owner", next);
          return copy;
        },
        { replace: true },
      );
    },
  };
}
