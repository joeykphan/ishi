import { NavLink, Outlet } from "react-router";
import { useHousehold } from "../hooks/household";
import { Icon, type IconName } from "./icons";
import { cx } from "./ui";

const nav: { to: string; label: string; icon: IconName }[] = [
  { to: "/", label: "Dashboard", icon: "home" },
  { to: "/transactions", label: "Transactions", icon: "list" },
  { to: "/budget", label: "Budget", icon: "wallet" },
  { to: "/categories", label: "Categories", icon: "tag" },
  { to: "/accounts", label: "Accounts", icon: "bank" },
  { to: "/settings", label: "Settings", icon: "settings" },
];

function Logo() {
  return (
    <span className="flex items-center gap-2 text-base font-semibold tracking-tight">
      <span className="grid size-7 place-items-center rounded-lg bg-accent text-on-accent">
        <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true">
          <ellipse cx="12" cy="18" rx="7" ry="2.7" />
          <ellipse cx="12.4" cy="12.4" rx="5" ry="2.3" />
          <ellipse cx="11.8" cy="7.6" rx="3.2" ry="2" />
        </svg>
      </span>
      Ishi
    </span>
  );
}

export function AppShell() {
  const { members } = useHousehold();
  return (
    <div className="min-h-dvh md:flex">
      <aside className="hidden w-56 shrink-0 border-r border-border bg-surface md:block">
        <div className="sticky top-0 flex h-dvh flex-col px-3 py-5">
          <div className="px-2">
            <Logo />
          </div>
          <nav aria-label="Main" className="mt-7 flex flex-col gap-0.5">
            {nav.map((item) => (
              <NavLink
                key={item.to}
                to={item.to}
                end={item.to === "/"}
                className={({ isActive }) =>
                  cx(
                    "flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-sm transition",
                    isActive
                      ? "bg-accent-soft font-medium text-accent-ink"
                      : "text-muted hover:bg-surface-2 hover:text-text",
                  )
                }
              >
                <Icon name={item.icon} />
                {item.label}
              </NavLink>
            ))}
          </nav>
          <div className="mt-auto flex items-center gap-2 px-2 text-xs text-muted">
            <div className="flex -space-x-1.5">
              {members.map((m) => (
                <span
                  key={m.id}
                  className="grid size-6 place-items-center rounded-full border-2 border-surface bg-surface-3 text-[10px] font-semibold text-text"
                >
                  {m.name.slice(0, 1).toUpperCase()}
                </span>
              ))}
            </div>
            {members.map((m) => m.name).join(" & ")}
          </div>
        </div>
      </aside>

      <header className="sticky top-0 z-20 flex h-14 items-center border-b border-border bg-surface/90 px-4 backdrop-blur md:hidden">
        <Logo />
      </header>

      <main className="mx-auto w-full max-w-6xl min-w-0 flex-1 px-4 pt-5 pb-28 sm:px-6 md:px-8 md:pt-8 md:pb-12">
        <Outlet />
      </main>

      <nav
        aria-label="Main"
        className="fixed inset-x-0 bottom-0 z-20 grid grid-cols-6 border-t border-border bg-surface/95 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden"
      >
        {nav.map((item) => (
          <NavLink
            key={item.to}
            to={item.to}
            end={item.to === "/"}
            className={({ isActive }) =>
              cx(
                "flex h-14 flex-col items-center justify-center gap-0.5 text-[10px]",
                isActive ? "font-medium text-accent-ink" : "text-muted",
              )
            }
          >
            <Icon name={item.icon} width={20} height={20} />
            {item.label === "Transactions" ? "Activity" : item.label}
          </NavLink>
        ))}
      </nav>
    </div>
  );
}
