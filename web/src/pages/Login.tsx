import { useState, type SyntheticEvent, type ReactNode } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { useCreateUser, useLogin } from "../api/queries";
import { Button, errorMessage, Field, inputClass } from "../components/ui";

function AuthLayout({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
  return (
    <div className="grid min-h-dvh place-items-center px-4 py-10">
      <div className="w-full max-w-sm">
        <div className="mb-6 flex flex-col items-center text-center">
          <span className="mb-4 grid size-11 place-items-center rounded-xl bg-accent text-on-accent shadow-sm">
            <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor" aria-hidden="true">
              <path d="M12 3c1.8 3.2 5 5.4 5 9.5A5 5 0 0 1 12 18a5 5 0 0 1-5-5.5c0-2 1-3.4 2-4.5.3 1.5 1 2.5 2 3 0-3 .3-5.5 1-8z" />
            </svg>
          </span>
          <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
          <p className="mt-1 text-sm text-muted">{subtitle}</p>
        </div>
        <div className="rounded-2xl border border-border bg-surface p-5 shadow-sm sm:p-6">{children}</div>
      </div>
    </div>
  );
}

function redirectTarget(state: unknown): string {
  if (typeof state === "object" && state !== null && "from" in state && typeof state.from === "string") {
    return state.from;
  }
  return "/";
}

export function LoginPage() {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const login = useLogin();
  const navigate = useNavigate();
  const location = useLocation();

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    login.mutate(
      { email, password },
      {
        onSuccess: () => {
          void navigate(redirectTarget(location.state), { replace: true });
        },
      },
    );
  };

  return (
    <AuthLayout title="Welcome back" subtitle="Sign in to your household budget.">
      <form onSubmit={submit} className="space-y-4">
        <Field label="Email">
          <input
            className={inputClass}
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(e) => {
              setEmail(e.target.value);
            }}
          />
        </Field>
        <Field label="Password">
          <input
            className={inputClass}
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(e) => {
              setPassword(e.target.value);
            }}
          />
        </Field>
        {login.isError && (
          <p role="alert" className="rounded-lg bg-critical-soft px-3 py-2 text-sm text-critical-ink">
            {errorMessage(login.error)}
          </p>
        )}
        <Button type="submit" variant="primary" className="w-full" disabled={login.isPending}>
          {login.isPending ? "Signing in…" : "Sign in"}
        </Button>
      </form>
      <p className="mt-5 text-center text-xs text-muted">
        Setting up Hearth for the first time?{" "}
        <Link to="/setup" className="font-medium text-accent-ink hover:underline">
          Create your household
        </Link>
      </p>
    </AuthLayout>
  );
}

export function SetupPage() {
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const createUser = useCreateUser();
  const login = useLogin();
  const navigate = useNavigate();

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    createUser.mutate(
      { name, email, password },
      {
        onSuccess: () => {
          login.mutate(
            { email, password },
            {
              onSuccess: () => {
                void navigate("/accounts", { replace: true });
              },
            },
          );
        },
      },
    );
  };

  const error = createUser.error ?? login.error;
  return (
    <AuthLayout title="Create your household" subtitle="You'll add your partner from Settings once you're in.">
      <form onSubmit={submit} className="space-y-4">
        <Field label="Your name">
          <input
            className={inputClass}
            autoComplete="given-name"
            required
            value={name}
            onChange={(e) => {
              setName(e.target.value);
            }}
          />
        </Field>
        <Field label="Email">
          <input
            className={inputClass}
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(e) => {
              setEmail(e.target.value);
            }}
          />
        </Field>
        <Field label="Password" hint="At least 8 characters.">
          <input
            className={inputClass}
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={password}
            onChange={(e) => {
              setPassword(e.target.value);
            }}
          />
        </Field>
        {error && (
          <p role="alert" className="rounded-lg bg-critical-soft px-3 py-2 text-sm text-critical-ink">
            {errorMessage(error)}
          </p>
        )}
        <Button
          type="submit"
          variant="primary"
          className="w-full"
          disabled={createUser.isPending || login.isPending}
        >
          Create household
        </Button>
      </form>
      <p className="mt-5 text-center text-xs text-muted">
        Already set up?{" "}
        <Link to="/login" className="font-medium text-accent-ink hover:underline">
          Sign in
        </Link>
      </p>
    </AuthLayout>
  );
}

