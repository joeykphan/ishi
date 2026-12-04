# fake-teller

fake-teller is an axum server that mimics the parts of the [Teller API](https://teller.io/docs/api) that Hearth uses. Rust integration tests and the Playwright end-to-end test run against it, so no test needs a real Teller token.

## Run it

Run the binary on `127.0.0.1:8787`:

```sh
cargo run -p fake-teller
```

Set `FAKE_TELLER_PORT` to use another port. Point the Hearth server at it with `TELLER_BASE_URL=http://127.0.0.1:8787`.

In Rust tests, call `fake_teller::spawn().await?` to serve on an ephemeral port. The returned `Running` has a `base_url` field and stops the server when dropped.

## Fixture access tokens

Authenticate with HTTP basic auth. The access token is the username and the password is empty, for example `curl -u token_alex: http://127.0.0.1:8787/accounts`.

| Access token | Enrollment id | Institution | Accounts |
|---|---|---|---|
| `token_alex` | `enr_alex` | Maple Credit Union | `acc_alex_checking` (checking, last four 1234), `acc_alex_card` (credit card, last four 9876) |
| `token_sam` | `enr_sam` | Harbor Bank | `acc_sam_checking` (checking, last four 5678), `acc_sam_card` (credit card, last four 4321) |

The fixtures cover the 90 days that end today. They include paychecks, rent, utilities, card payments, a monthly transfer from Alex to Sam that lands a day later, Venmo payments, checks, groceries, dining, fuel, rides, subscriptions, and shopping. Card transactions from today and yesterday are pending. Each transaction is keyed by its calendar date, so a given day always produces the same ids and amounts.

## Teller endpoints

- `GET /accounts`
- `GET /accounts/{id}/transactions` with optional `count`, `from_id`, `start_date`, and `end_date` query parameters. Results are newest first. `from_id` returns the transactions after that id.
- `GET /accounts/{id}/balances`

Amounts are decimal strings in Teller's sign convention. On a checking account an outflow is negative. On a credit card a purchase is positive and a payment is negative.

Errors use Teller's body, `{"error": {"code": "...", "message": "..."}}`:

| Case | Status | Code |
|---|---|---|
| No credentials | 401 | `unauthorized` |
| Unknown access token | 403 | `forbidden` |
| Disconnected enrollment | 404 | `enrollment.disconnected.credentials_invalid` |
| Account not in the enrollment | 404 | `not_found` |

## Admin endpoints

These endpoints take no auth.

- `POST /_admin/transactions` adds a transaction and returns it with status 201. The body is `{"account_id", "amount", "description", "date"?, "status"?, "category"?, "counterparty"?}`. `amount` uses Teller's sign for that account, so `"-12.50"` is a purchase on checking and `"12.50"` is a purchase on a card. `date` defaults to today and `status` (`"pending"` or `"posted"`) defaults to `"posted"`.
- `POST /_admin/transactions/{id}/post` replaces a pending transaction with a posted copy under a new id and returns the new transaction with status 201. It returns 409 when the transaction is not pending.
- `POST /_admin/enrollments/{token}/disconnect` makes every later request with that token fail as a disconnected enrollment. It returns 204.
- `POST /_admin/delay` with `{"ms": 500}` makes every later `GET /accounts` wait that long before it answers, so a test can catch a sync in progress. It returns 204.
