import { useState, type SyntheticEvent } from "react";
import { useNavigate } from "react-router";
import { useCreateUser, useLogout, useUsers } from "../api/queries";
import { Icon } from "../components/icons";
import { Button, Card, ErrorState, errorMessage, Field, inputClass, LoadingRows, PageHeader } from "../components/ui";
import { useHousehold } from "../hooks/household";

function AddPartnerForm() {
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const create = useCreateUser();

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    create.mutate(
      { name, email, password },
      {
        onSuccess: () => {
          setName("");
          setEmail("");
          setPassword("");
        },
      },
    );
  };

  return (
    <form onSubmit={submit} className="space-y-3 border-t border-border px-4 py-4 sm:px-5">
      <div>
        <h3 className="text-sm font-medium">Add your partner</h3>
        <p className="text-xs text-muted">They sign in with their own email and link their own banks.</p>
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        <Field label="Name">
          <input
            className={inputClass}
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
            required
            value={email}
            onChange={(e) => {
              setEmail(e.target.value);
            }}
          />
        </Field>
        <Field label="Temporary password">
          <input
            className={inputClass}
            type="password"
            minLength={8}
            required
            autoComplete="new-password"
            value={password}
            onChange={(e) => {
              setPassword(e.target.value);
            }}
          />
        </Field>
      </div>
      {create.isError && (
        <p role="alert" className="text-sm text-critical-ink">
          {errorMessage(create.error)}
        </p>
      )}
      {create.isSuccess && (
        <p role="status" className="flex items-center gap-1.5 text-sm text-good-ink">
          <Icon name="check" /> Added {create.data.name}.
        </p>
      )}
      <Button type="submit" variant="primary" disabled={create.isPending}>
        Add partner
      </Button>
    </form>
  );
}

export function SettingsPage() {
  const users = useUsers();
  const { me } = useHousehold();
  const logout = useLogout();
  const navigate = useNavigate();

  return (
    <>
      <PageHeader title="Settings" />
      <div className="max-w-3xl space-y-4">
        <Card title="Household">
          {users.isPending ? (
            <LoadingRows rows={2} label="Loading household" />
          ) : users.isError ? (
            <ErrorState error={users.error} onRetry={() => void users.refetch()} />
          ) : (
            <>
              <ul className="divide-y divide-border px-4 pb-2 sm:px-5">
                {users.data.map((user) => (
                  <li key={user.id} className="flex items-center gap-3 py-3">
                    <span className="grid size-9 place-items-center rounded-full bg-surface-3 text-sm font-semibold">
                      {user.name.slice(0, 1).toUpperCase()}
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-medium">
                        {user.name}
                        {user.id === me?.id && <span className="ml-1.5 text-xs font-normal text-muted">You</span>}
                      </p>
                      <p className="truncate text-xs text-muted">{user.email}</p>
                    </div>
                  </li>
                ))}
              </ul>
              {users.data.length < 2 && <AddPartnerForm />}
            </>
          )}
        </Card>
        <Card title="Session">
          <div className="flex flex-wrap items-center justify-between gap-3 px-4 pb-4 sm:px-5">
            <p className="text-sm text-muted">Signed in as {me?.email}</p>
            <Button
              variant="danger"
              icon="logout"
              disabled={logout.isPending}
              onClick={() => {
                logout.mutate(undefined, {
                  onSuccess: () => {
                    void navigate("/login", { replace: true });
                  },
                });
              }}
            >
              Log out
            </Button>
          </div>
          {logout.isError && (
            <p role="alert" className="px-4 pb-4 text-sm text-critical-ink sm:px-5">
              {errorMessage(logout.error)}
            </p>
          )}
        </Card>
      </div>
    </>
  );
}
