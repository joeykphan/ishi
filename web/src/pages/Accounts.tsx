import { useMutation } from "@tanstack/react-query";
import { useAccounts, useEnrollments, useLinkEnrollment, useSync } from "../api/queries";
import type { Account, Enrollment, SyncRun, UserId } from "../api/generated";
import { Icon } from "../components/icons";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  errorMessage,
  LoadingRows,
  PageHeader,
  StatusBadge,
} from "../components/ui";
import { useHousehold } from "../hooks/household";
import { formatMoney } from "../lib/money";
import { formatDateTime } from "../lib/month";
import { useBankConnector } from "../teller/context";

function relativeTime(iso: string): string {
  const minutes = Math.round((Date.now() - new Date(iso).getTime()) / 60000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} hr ago`;
  return formatDateTime(iso);
}

function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function SyncResult({ run }: { run: SyncRun }) {
  const counts = `${plural(run.added, "new transaction")}, ${run.updated} updated, ${run.removed} removed.`;
  switch (run.outcome) {
    case "ok":
      return (
        <p
          role="status"
          className="mb-4 flex items-center gap-2 rounded-xl bg-good-soft px-4 py-2.5 text-sm text-good-ink"
        >
          <Icon name="check" /> Sync finished. {counts}
        </p>
      );
    case "running":
      return (
        <p role="status" className="mb-4 rounded-xl bg-surface-2 px-4 py-2.5 text-sm text-muted">
          A sync is already running. Check back in a minute.
        </p>
      );
    case "partial":
    case "failed":
    case "interrupted":
      return (
        <div role="alert" className="mb-4 rounded-xl bg-critical-soft px-4 py-2.5 text-sm text-critical-ink">
          <p>{run.outcome === "partial" ? `Some banks didn't sync. ${counts}` : "Sync failed."}</p>
          {run.errors.length > 0 && (
            <ul className="mt-1 list-disc pl-5 text-xs">
              {run.errors.map((e) => (
                <li key={e.enrollment}>{e.message}</li>
              ))}
            </ul>
          )}
        </div>
      );
    default: {
      const exhaustive: never = run.outcome;
      return exhaustive;
    }
  }
}

function useConnectBank() {
  const connector = useBankConnector();
  const link = useLinkEnrollment();
  const connect = useMutation({
    mutationFn: async () => {
      const result = await connector.open();
      if (result === null) return null;
      return link.mutateAsync(result);
    },
  });
  return connect;
}

function EnrollmentRow({
  enrollment,
  ownerName,
  canReconnect,
  onReconnect,
  busy,
}: {
  enrollment: Enrollment;
  ownerName: string;
  canReconnect: boolean;
  onReconnect: () => void;
  busy: boolean;
}) {
  const disconnected = enrollment.status === "disconnected";
  return (
    <li className="flex flex-wrap items-center gap-3 py-3">
      <span className="grid size-9 place-items-center rounded-lg bg-surface-2 text-muted">
        <Icon name="bank" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-medium">{enrollment.institution}</p>
        <p className="text-xs text-muted">
          {enrollment.last_synced_at === null ? "Not synced yet" : `Synced ${relativeTime(enrollment.last_synced_at)}`}
        </p>
        {enrollment.last_error !== null && <p className="text-xs text-critical-ink">{enrollment.last_error}</p>}
      </div>
      {disconnected ? (
        <StatusBadge tone="critical">Disconnected</StatusBadge>
      ) : (
        <StatusBadge tone="good">Connected</StatusBadge>
      )}
      {disconnected &&
        (canReconnect ? (
          <Button size="sm" variant="primary" icon="link" onClick={onReconnect} disabled={busy}>
            Reconnect
          </Button>
        ) : (
          <span className="text-xs text-muted">{ownerName} needs to reconnect</span>
        ))}
    </li>
  );
}

function AccountRow({ account }: { account: Account }) {
  return (
    <li className="flex items-center gap-3 py-2 pl-12 text-sm">
      <div className="min-w-0 flex-1">
        <p className="truncate">{account.name}</p>
        <p className="text-xs text-muted">
          {account.type === "credit" ? "Credit card" : "Bank account"} ··{account.last4}
        </p>
      </div>
      <span className="tnum">{account.balance === null ? "—" : formatMoney(account.balance)}</span>
    </li>
  );
}

export function AccountsPage() {
  const enrollments = useEnrollments();
  const accounts = useAccounts();
  const sync = useSync();
  const connect = useConnectBank();
  const { me, members, nameOf } = useHousehold();

  const owners: UserId[] = [
    ...new Set([
      ...(me ? [me.id] : []),
      ...members.map((m) => m.id),
      ...(enrollments.data ?? []).map((e) => e.owner.id),
    ]),
  ];

  const actions = (
    <>
      <Button
        icon="refresh"
        onClick={() => {
          sync.mutate();
        }}
        disabled={sync.isPending}
      >
        {sync.isPending ? "Syncing…" : "Sync now"}
      </Button>
      <Button
        variant="primary"
        icon="plus"
        onClick={() => {
          connect.mutate();
        }}
        disabled={connect.isPending}
      >
        Link account
      </Button>
    </>
  );

  return (
    <>
      <PageHeader
        title="Accounts"
        subtitle="Each of you links your own banks. Ishi syncs them every hour."
        actions={actions}
      />
      {(connect.isError || sync.isError) && (
        <p role="alert" className="mb-4 rounded-xl bg-critical-soft px-4 py-2.5 text-sm text-critical-ink">
          {errorMessage(connect.error ?? sync.error)}
        </p>
      )}
      {sync.isSuccess && <SyncResult run={sync.data} />}
      {enrollments.isPending || accounts.isPending ? (
        <Card>
          <LoadingRows rows={4} label="Loading accounts" />
        </Card>
      ) : enrollments.isError || accounts.isError ? (
        <Card>
          <ErrorState
            error={enrollments.error ?? accounts.error}
            onRetry={() => {
              void enrollments.refetch();
              void accounts.refetch();
            }}
          />
        </Card>
      ) : enrollments.data.length === 0 ? (
        <Card>
          <EmptyState
            icon="bank"
            title="No banks linked"
            action={
              <Button
                variant="primary"
                icon="plus"
                onClick={() => {
                  connect.mutate();
                }}
              >
                Link your first bank
              </Button>
            }
          >
            Link a bank through Teller. Ishi reads transactions and balances. It can't move money.
          </EmptyState>
        </Card>
      ) : (
        <div className="grid gap-4 lg:grid-cols-2">
          {owners.map((owner) => {
            const own = enrollments.data.filter((e) => e.owner.id === owner);
            const ownAccounts = accounts.data.filter((a) => a.owner.id === owner);
            const name = nameOf(owner);
            const title = owner === me?.id ? "Your banks" : `${name}'s banks`;
            return (
              <Card key={owner} title={title}>
                <div className="px-4 pb-3 sm:px-5">
                  {own.length === 0 ? (
                    <p className="py-4 text-sm text-muted">
                      {owner === me?.id ? "You haven't linked a bank yet." : `${name} hasn't linked a bank yet.`}
                    </p>
                  ) : (
                    <ul aria-label={title} className="divide-y divide-border">
                      {own.map((enrollment) => (
                        <EnrollmentRow
                          key={enrollment.id}
                          enrollment={enrollment}
                          ownerName={name}
                          canReconnect={owner === me?.id}
                          busy={connect.isPending}
                          onReconnect={() => {
                            connect.mutate();
                          }}
                        />
                      ))}
                    </ul>
                  )}
                  {ownAccounts.length > 0 && (
                    <>
                      <h3 className="mt-2 border-t border-border pt-3 text-[11px] font-semibold tracking-wide text-faint uppercase">
                        Accounts
                      </h3>
                      <ul className="divide-y divide-border">
                        {ownAccounts.map((account) => (
                          <AccountRow key={account.id} account={account} />
                        ))}
                      </ul>
                    </>
                  )}
                </div>
              </Card>
            );
          })}
        </div>
      )}
    </>
  );
}
