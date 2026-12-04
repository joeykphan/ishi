import type { Category, CategoryId } from "../api/generated";
import { cx, fieldBase } from "./ui";

export function groupCategories(categories: Category[]): [string, Category[]][] {
  const groups = new Map<string, Category[]>();
  for (const category of categories) {
    if (category.archived) continue;
    const list = groups.get(category.group) ?? [];
    list.push(category);
    groups.set(category.group, list);
  }
  return [...groups];
}

export function CategorySelect({
  categories,
  value,
  onChange,
  label,
  placeholder = "Uncategorized",
  className,
}: {
  categories: Category[];
  value: CategoryId | null;
  onChange: (value: CategoryId) => void;
  label: string;
  placeholder?: string;
  className?: string;
}) {
  return (
    <select
      aria-label={label}
      className={cx(fieldBase, "pr-7 pl-3", className ?? "h-8 w-full text-sm")}
      value={value ?? ""}
      onChange={(event) => {
        if (event.target.value !== "") onChange(Number(event.target.value));
      }}
    >
      {value === null && (
        <option value="" disabled>
          {placeholder}
        </option>
      )}
      {groupCategories(categories).map(([group, list]) => (
        <optgroup key={group} label={group}>
          {list.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </optgroup>
      ))}
    </select>
  );
}
