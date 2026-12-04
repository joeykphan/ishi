//! End-to-end API tests: the real server on a temp SQLite file, with fake-teller
//! in the same process. Assertions use only HTTP responses.

use std::collections::BTreeMap;

use chrono::{Datelike, Local, NaiveDate};
use hearth_server::config::Config;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

struct Harness {
    api: String,
    root: String,
    client: reqwest::Client,
    fake: fake_teller::Running,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    server: tokio::task::JoinHandle<anyhow::Result<()>>,
    _dir: tempfile::TempDir,
}

fn new_client() -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap()
}

impl Harness {
    async fn start() -> Harness {
        let fake = fake_teller::spawn().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        std::fs::create_dir(&dist).unwrap();
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><title>Hearth</title>",
        )
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let config = Config {
            bind: addr,
            database_path: dir.path().join("hearth.db"),
            web_dist: dist,
            teller_base_url: fake.base_url.clone(),
            teller_identity: None,
            sync_interval: None,
        };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            hearth_server::serve(&config, listener, async move {
                stopped.await.ok();
            })
            .await
        });
        Harness {
            api: format!("http://{addr}/api"),
            root: format!("http://{addr}"),
            client: new_client(),
            fake,
            stop: Some(stop),
            server,
            _dir: dir,
        }
    }

    /// Sends the shutdown signal and waits for `serve` to return.
    async fn shut_down(&mut self) -> std::time::Duration {
        let started = std::time::Instant::now();
        self.stop.take().unwrap().send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(20), &mut self.server)
            .await
            .expect("serve returns after shutdown")
            .unwrap()
            .unwrap();
        started.elapsed()
    }

    /// Starts a sync whose first Teller call waits `delay_ms`, and returns once
    /// the server reports that sync running.
    async fn start_slow_sync(&self, delay_ms: u64) -> tokio::task::JoinHandle<Value> {
        self.admin("/_admin/delay", json!({"ms": delay_ms})).await;
        let client = self.client.clone();
        let url = format!("{}/sync", self.api);
        let first = tokio::spawn(async move {
            client
                .post(url)
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()
        });
        // Give the first request time to start the sync, so the check below
        // finds it running instead of starting a second one.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let run = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            self.call(Method::POST, "/sync", None),
        )
        .await
        .expect("a running sync answers at once")
        .1;
        assert_eq!(run["outcome"], "running", "{run}");
        first
    }

    async fn call_with(
        &self,
        client: &reqwest::Client,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = client.request(method, format!("{}{path}", self.api));
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        (
            status,
            if text.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&text).unwrap()
            },
        )
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call_with(&self.client, method, path, body).await
    }

    async fn ok(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, value) = self.call(method.clone(), path, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {value}");
        value
    }

    async fn get(&self, path: &str) -> Value {
        self.ok(Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        self.ok(Method::POST, path, Some(body)).await
    }

    /// Creates the first user and logs in as them.
    async fn setup(&self) -> Value {
        self.post(
            "/users",
            json!({"name": "Alex", "email": "alex@home.test", "password": "correct horse"}),
        )
        .await;
        self.post(
            "/auth/login",
            json!({"email": "alex@home.test", "password": "correct horse"}),
        )
        .await
    }

    async fn link(&self, token: &str, enrollment: &str, institution: &str) -> Value {
        self.post(
            "/enrollments",
            json!({"access_token": token, "enrollment_id": enrollment, "institution": institution}),
        )
        .await
    }

    async fn sync(&self) -> Value {
        self.post("/sync", json!(null)).await
    }

    /// Every transaction matching `query`, following cursors.
    async fn all_transactions(&self, query: &str) -> Vec<Value> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let sep = if query.is_empty() { "" } else { "&" };
            let path = match &cursor {
                Some(c) => format!("/transactions?{query}{sep}cursor={c}"),
                None => format!("/transactions?{query}"),
            };
            let page = self.get(&path).await;
            out.extend(page["items"].as_array().unwrap().iter().cloned());
            match page["next_cursor"].as_str() {
                Some(c) => cursor = Some(c.to_owned()),
                None => return out,
            }
        }
    }

    async fn category_id(&self, name: &str) -> i64 {
        let cats = self.get("/categories").await;
        cats.as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap()["id"]
            .as_i64()
            .unwrap()
    }

    async fn admin(&self, path: &str, body: Value) -> Value {
        let resp = self
            .client
            .post(format!("{}{path}", self.fake.base_url))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success(), "{path}: {}", resp.status());
        resp.json().await.unwrap_or(Value::Null)
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn month_of(d: NaiveDate) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap()
}

fn prev_month(d: NaiveDate) -> NaiveDate {
    first_of_month(first_of_month(d).pred_opt().unwrap())
}

fn amount(tx: &Value) -> i64 {
    tx["amount"].as_i64().unwrap()
}

fn date(tx: &Value) -> NaiveDate {
    tx["date"].as_str().unwrap().parse().unwrap()
}

#[tokio::test]
async fn login_and_session() {
    let h = Harness::start().await;
    let (status, body) = h.call(Method::GET, "/me", None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("setup_required"))
    );

    let (status, me) = h
        .call(
            Method::POST,
            "/users",
            Some(json!({"name": "Alex", "email": "alex@home.test", "password": "correct horse"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(me["email"], "alex@home.test");

    let (status, body) = h.call(Method::GET, "/me", None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("unauthenticated"))
    );

    let (status, body) = h
        .call(
            Method::POST,
            "/auth/login",
            Some(json!({"email": "alex@home.test", "password": "wrong pass"})),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_credentials"))
    );

    let me = h
        .post(
            "/auth/login",
            json!({"email": "ALEX@home.test", "password": "correct horse"}),
        )
        .await;
    assert_eq!(me["name"], "Alex");
    assert_eq!(h.get("/me").await, me);

    let (status, _) = h.call(Method::POST, "/auth/logout", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h.call(Method::GET, "/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn adding_second_user() {
    let h = Harness::start().await;
    h.post(
        "/users",
        json!({"name": "Alex", "email": "alex@home.test", "password": "correct horse"}),
    )
    .await;

    let stranger = new_client();
    let sam = json!({"name": "Sam", "email": "sam@home.test", "password": "battery staple"});
    let (status, _) = h
        .call_with(&stranger, Method::POST, "/users", Some(sam.clone()))
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "only the first user may sign up without a session"
    );

    h.post(
        "/auth/login",
        json!({"email": "alex@home.test", "password": "correct horse"}),
    )
    .await;
    let (status, created) = h.call(Method::POST, "/users", Some(sam.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["name"], "Sam");

    let (status, body) = h.call(Method::POST, "/users", Some(sam)).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("conflict"))
    );

    let users = h.get("/users").await;
    let names: Vec<_> = users
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Alex", "Sam"]);

    let sam_client = new_client();
    let (status, me) = h
        .call_with(
            &sam_client,
            Method::POST,
            "/auth/login",
            Some(json!({"email": "sam@home.test", "password": "battery staple"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        h.call_with(&sam_client, Method::GET, "/me", None).await.1,
        me
    );
}

#[tokio::test]
async fn link_enrollment_and_first_sync() {
    let h = Harness::start().await;
    let me = h.setup().await;
    let enrollment = h
        .link(
            fake_teller::ALEX_TOKEN,
            fake_teller::ALEX_ENROLLMENT,
            "Maple Credit Union",
        )
        .await;
    assert_eq!(enrollment["status"], "active");
    assert_eq!(enrollment["owner"]["id"], me["id"]);
    assert_eq!(enrollment["last_synced_at"], Value::Null);

    let run = h.sync().await;
    assert_eq!(run["outcome"], "ok");
    assert!(run["added"].as_u64().unwrap() > 50, "{run}");
    assert_eq!(run["removed"], 0);

    let enrollments = h.get("/enrollments").await;
    assert!(enrollments[0]["last_synced_at"].is_string());

    let accounts = h.get("/accounts").await;
    let by_name = |n: &str| {
        accounts
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == n)
            .unwrap()
            .clone()
    };
    let checking = by_name("Everyday Checking");
    let card = by_name("Cash Rewards Visa");
    assert_eq!(
        (checking["type"].as_str(), checking["subtype"].as_str()),
        (Some("depository"), Some("checking"))
    );
    assert_eq!(checking["balance"], 421_055);
    assert_eq!(card["balance"], -134_218, "a card balance owed is negative");
    assert_eq!(card["owner"]["name"], "Alex");

    let txs = h.all_transactions("").await;
    assert_eq!(txs.len() as u64, run["added"].as_u64().unwrap());
    let card_id = &card["id"];
    let safeway: Vec<_> = txs.iter().filter(|t| t["merchant"] == "Safeway").collect();
    assert!(!safeway.is_empty());
    assert!(
        safeway
            .iter()
            .all(|t| &t["account"] == card_id && amount(t) < 0),
        "card purchases are outflows"
    );
    let card_payments: Vec<_> = txs
        .iter()
        .filter(|t| t["merchant"] == "PAYMENT THANK YOU")
        .collect();
    assert!(
        card_payments.iter().all(|t| amount(t) > 0),
        "a card payment is an inflow to the card"
    );
    let paychecks: Vec<_> = txs
        .iter()
        .filter(|t| t["merchant"] == "Acme Corp")
        .collect();
    assert!(!paychecks.is_empty() && paychecks.iter().all(|t| amount(t) == 325_000));
    assert!(
        txs.windows(2)
            .all(|w| (date(&w[0]), w[0]["id"].as_i64()) > (date(&w[1]), w[1]["id"].as_i64()))
    );
}

#[tokio::test]
async fn first_sync_fills_in_bank_categories_and_queues_only_ambiguous_rows() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;

    let txs = h.all_transactions("").await;
    let groceries = h.category_id("Groceries").await;
    let rent = h.category_id("Rent & Mortgage").await;
    let by_merchant =
        |m: &str| -> Vec<&Value> { txs.iter().filter(|t| t["merchant"] == m).collect() };
    assert!(
        by_merchant("Safeway")
            .iter()
            .all(|t| t["categorization"] == json!({"kind": "provider", "category": groceries}))
    );
    assert!(
        by_merchant("Parkside Apartments")
            .iter()
            .all(|t| t["category"] == rent)
    );

    let review = h.all_transactions("uncategorized=true").await;
    let dash = h
        .get(&format!("/dashboard?month={}", month_of(today())))
        .await;
    assert_eq!(dash["needs_review_count"], review.len());
    let window_start = today() - chrono::Days::new(fake_teller::HISTORY_DAYS - 1);
    for t in &review {
        let description = t["description"].as_str().unwrap();
        let near_edge =
            (date(t) - window_start).num_days() < 4 || (today() - date(t)).num_days() < 4;
        match description {
            "VENMO *JORDAN LEE" | "CHECK PAID" => {}
            "ONLINE TRANSFER TO HARBOR BANK XXXX5678" | "TRANSFER FROM MAPLE CREDIT UNION" => {
                assert!(
                    near_edge,
                    "a transfer half waits for review only when its partner is outside the fetched window: {t}"
                )
            }
            other => panic!("{other} should not need review"),
        }
    }
    assert!(
        review.len() * 10 < txs.len(),
        "{} of {} need review",
        review.len(),
        txs.len()
    );
}

/// Links both fixture households and runs the first sync.
async fn linked_household() -> Harness {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;
    h
}

fn by_id(txs: &[Value], id: &Value) -> Value {
    txs.iter().find(|t| &t["id"] == id).unwrap().clone()
}

#[tokio::test]
async fn card_payments_and_moves_between_spouses_are_transfers() {
    let h = linked_household().await;
    let txs = h.all_transactions("").await;
    let card_payment = h.category_id("Credit Card Payment").await;
    let transfer = h.category_id("Transfer").await;

    let payments: Vec<&Value> = txs
        .iter()
        .filter(|t| t["description"].as_str().unwrap().starts_with("PAYMENT"))
        .collect();
    assert!(payments.len() >= 4, "{payments:?}");
    for t in payments {
        assert_eq!(t["categorization"]["kind"], "transfer", "{t}");
        assert_eq!(t["category"], card_payment);
        let other = by_id(&txs, &t["categorization"]["counterpart"]);
        assert_eq!(other["categorization"]["counterpart"], t["id"]);
        assert_eq!(amount(&other), -amount(t));
        assert_ne!(other["account"], t["account"]);
        assert_eq!(t["transfer_account"], other["account"]);
    }

    let sent: Vec<&Value> = txs
        .iter()
        .filter(|t| t["description"] == "ONLINE TRANSFER TO HARBOR BANK XXXX5678")
        .filter(|t| date(t) < today())
        .collect();
    assert!(!sent.is_empty());
    for t in sent {
        assert_eq!(t["category"], transfer, "{t}");
        let other = by_id(&txs, &t["categorization"]["counterpart"]);
        assert_eq!(other["description"], "TRANSFER FROM MAPLE CREDIT UNION");
        assert_eq!((date(&other) - date(t)).num_days(), 1);
    }
}

#[tokio::test]
async fn dashboard_spent_excludes_card_payments() {
    let h = linked_household().await;
    let month = month_of(today());
    let before = h.get(&format!("/dashboard?month={month}")).await;

    // Alex pays $123.45 toward the card from checking. Teller signs a card payment negative.
    h.admin(
        "/_admin/transactions",
        json!({"account_id": fake_teller::ALEX_CHECKING, "amount": "-123.45", "description": "PAYMENT TO CASH REWARDS VISA", "category": "loan"}),
    )
    .await;
    h.admin(
        "/_admin/transactions",
        json!({"account_id": fake_teller::ALEX_CARD, "amount": "-123.45", "description": "PAYMENT THANK YOU", "category": "loan"}),
    )
    .await;
    h.sync().await;
    let after = h.get(&format!("/dashboard?month={month}")).await;
    assert_eq!(after["spent"], before["spent"]);
    assert_eq!(after["needs_review_count"], before["needs_review_count"]);

    // Last month holds the fixtures' own card payments, and none of them count.
    let last = month_of(prev_month(today()));
    let dash = h.get(&format!("/dashboard?month={last}")).await;
    let txs = h.all_transactions(&format!("month={last}")).await;
    let transfers: i64 = txs
        .iter()
        .filter(|t| t["categorization"]["kind"] == "transfer" && amount(t) < 0)
        .map(|t| -amount(t))
        .sum();
    assert!(transfers >= 140_000, "fixtures pay both cards every month");
    let expense_kinds = h.get("/categories").await;
    let is_expense = |t: &Value| {
        expense_kinds
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == t["category"] && c["kind"] == "expense")
    };
    let spent: i64 = txs
        .iter()
        .filter(|t| is_expense(t) || (t["category"].is_null() && amount(t) < 0))
        .map(|t| -amount(t))
        .sum();
    assert_eq!(dash["spent"], spent);
}

#[tokio::test]
async fn a_transfer_survives_its_pending_half_posting() {
    let h = linked_household().await;
    h.admin(
        "/_admin/transactions",
        json!({"account_id": fake_teller::SAM_CHECKING, "amount": "-77.10", "description": "PAYMENT TO TRAVEL CARD", "category": "loan"}),
    )
    .await;
    let pending = h
        .admin(
            "/_admin/transactions",
            json!({"account_id": fake_teller::SAM_CARD, "amount": "-77.10", "description": "PAYMENT RECEIVED", "category": "loan", "status": "pending"}),
        )
        .await;
    h.sync().await;
    let find = |txs: &[Value], cents: i64, status: &str| -> Value {
        txs.iter()
            .find(|t| amount(t) == cents && t["status"] == status)
            .unwrap()
            .clone()
    };
    let txs = h.all_transactions("q=payment").await;
    let checking_half = find(&txs, -7_710, "posted");
    let card_half = find(&txs, 7_710, "pending");
    assert_eq!(
        checking_half["categorization"]["counterpart"],
        card_half["id"]
    );

    h.admin(
        &format!(
            "/_admin/transactions/{}/post",
            pending["id"].as_str().unwrap()
        ),
        json!(null),
    )
    .await;
    h.sync().await;
    let txs = h.all_transactions("q=payment").await;
    let posted = find(&txs, 7_710, "posted");
    let checking_half = by_id(&txs, &checking_half["id"]);
    assert_eq!(checking_half["categorization"]["counterpart"], posted["id"]);
    assert_eq!(posted["categorization"]["counterpart"], checking_half["id"]);
    assert!(txs.iter().all(|t| t["id"] != card_half["id"]));

    let run = h.sync().await;
    assert_eq!(
        (&run["added"], &run["updated"], &run["removed"]),
        (&json!(0), &json!(0), &json!(0))
    );
    assert_eq!(h.all_transactions("q=payment").await, txs);
}

#[tokio::test]
async fn a_manual_category_wins_over_transfer_detection() {
    let h = linked_household().await;
    let shopping = h.category_id("Shopping").await;
    let txs = h.all_transactions("q=payment%20to%20cash").await;
    let checking_half = &txs[0];
    let card_half_id = checking_half["categorization"]["counterpart"].clone();
    h.ok(
        Method::PATCH,
        &format!("/transactions/{}", checking_half["id"]),
        Some(json!({"category_id": shopping})),
    )
    .await;
    h.sync().await;

    let all = h.all_transactions("").await;
    let checking_half = by_id(&all, &checking_half["id"]);
    assert_eq!(checking_half["categorization"]["kind"], "manual");
    assert_eq!(checking_half["category"], shopping);
    let card_half = by_id(&all, &card_half_id);
    assert_eq!(
        card_half["categorization"]["kind"], "uncategorized",
        "the other half has no partner left and its bank category is too broad"
    );
}

#[tokio::test]
async fn bank_categories_do_not_train_the_classifier_and_yield_to_rules() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.sync().await;
    // A new merchant with no bank category. If Provider rows trained the classifier,
    // the word "safeway" would carry it into Groceries.
    h.admin(
        "/_admin/transactions",
        json!({"account_id": fake_teller::ALEX_CARD, "amount": "8.00", "description": "SAFEWAY FUEL 14", "counterparty": "Safeway Fuel"}),
    )
    .await;
    h.sync().await;
    let fuel = h.all_transactions("q=safeway%20fuel").await;
    assert_eq!(fuel[0]["categorization"]["kind"], "uncategorized");

    let dining = h.category_id("Dining").await;
    h.post(
        "/rules",
        json!({"matcher": {"type": "merchant_equals", "value": "Starbucks"}, "category": dining}),
    )
    .await;
    let starbucks = h.all_transactions("q=starbucks").await;
    assert!(
        starbucks
            .iter()
            .all(|t| t["categorization"]["kind"] == "rule"),
        "a rule replaces the bank's label"
    );
}

#[tokio::test]
async fn resync_changes_nothing() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;
    let txs_before = h.all_transactions("").await;
    let accounts_before = h.get("/accounts").await;

    let run = h.sync().await;
    assert_eq!(
        (
            run["outcome"].as_str(),
            &run["added"],
            &run["updated"],
            &run["removed"]
        ),
        (Some("ok"), &json!(0), &json!(0), &json!(0))
    );
    assert_eq!(h.all_transactions("").await, txs_before);
    assert_eq!(h.get("/accounts").await, accounts_before);
}

#[tokio::test]
async fn pending_transaction_replaced_by_posted_one() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.sync().await;

    let pending = h
        .admin(
            "/_admin/transactions",
            json!({"account_id": fake_teller::ALEX_CARD, "amount": "23.45", "description": "BLUE BOTTLE COFFEE 0193",
                   "counterparty": "Blue Bottle", "status": "pending"}),
        )
        .await;
    let run = h.sync().await;
    assert_eq!(run["added"], 1);
    let found = h.all_transactions("q=blue%20bottle").await;
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0]["status"].as_str(), amount(&found[0])),
        (Some("pending"), -2_345)
    );

    let coffee = h.category_id("Dining").await;
    h.ok(
        Method::PATCH,
        &format!("/transactions/{}", found[0]["id"]),
        Some(json!({"category_id": coffee})),
    )
    .await;

    h.admin(
        &format!(
            "/_admin/transactions/{}/post",
            pending["id"].as_str().unwrap()
        ),
        json!(null),
    )
    .await;
    let run = h.sync().await;
    assert_eq!((&run["added"], &run["removed"]), (&json!(1), &json!(1)));

    let found = h.all_transactions("q=blue%20bottle").await;
    assert_eq!(
        found.len(),
        1,
        "the posted transaction replaces the pending one"
    );
    assert_ne!(found[0]["id"], json!(null));
    assert_eq!(
        (found[0]["status"].as_str(), amount(&found[0])),
        (Some("posted"), -2_345)
    );
    assert_eq!(
        found[0]["categorization"]["kind"], "manual",
        "a hand-set category follows the charge"
    );
    assert_eq!(found[0]["category"], coffee);
}

#[tokio::test]
async fn disconnected_enrollment_is_marked() {
    let h = Harness::start().await;
    h.setup().await;
    let alex = h
        .link(
            fake_teller::ALEX_TOKEN,
            fake_teller::ALEX_ENROLLMENT,
            "Maple Credit Union",
        )
        .await;
    let sam = h
        .link(
            fake_teller::SAM_TOKEN,
            fake_teller::SAM_ENROLLMENT,
            "Harbor Bank",
        )
        .await;
    h.sync().await;

    h.admin(
        &format!("/_admin/enrollments/{}/disconnect", fake_teller::SAM_TOKEN),
        json!(null),
    )
    .await;
    let run = h.sync().await;
    assert_eq!(run["outcome"], "partial");
    assert_eq!(run["errors"].as_array().unwrap().len(), 1);
    assert_eq!(run["errors"][0]["enrollment"], sam["id"]);

    let enrollments = h.get("/enrollments").await;
    let status = |id: &Value| {
        enrollments
            .as_array()
            .unwrap()
            .iter()
            .find(|e| &e["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(status(&sam["id"])["status"], "disconnected");
    assert!(
        status(&sam["id"])["last_error"]
            .as_str()
            .unwrap()
            .contains("enrollment.disconnected")
    );
    assert_eq!(status(&alex["id"])["status"], "active");

    let run = h.sync().await;
    assert_eq!(
        (
            run["outcome"].as_str(),
            run["errors"].as_array().unwrap().len()
        ),
        (Some("ok"), 0),
        "disconnected enrollments are skipped"
    );
}

#[tokio::test]
async fn patch_with_create_rule_categorizes_later_syncs() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.sync().await;
    let dining = h.category_id("Dining").await;

    let starbucks = h.all_transactions("q=starbucks").await;
    assert!(starbucks.len() > 2);
    let first = &starbucks[0];
    let updated = h
        .ok(
            Method::PATCH,
            &format!("/transactions/{}", first["id"]),
            Some(json!({"category_id": dining, "create_rule": true})),
        )
        .await;
    assert_eq!(updated["categorization"]["kind"], "manual");
    assert_eq!(updated["category"], dining);

    let rules = h.get("/rules").await;
    assert_eq!(rules.as_array().unwrap().len(), 1);
    assert_eq!(
        rules[0]["matcher"],
        json!({"type": "merchant_equals", "value": "Starbucks"})
    );
    assert_eq!(rules[0]["category"], dining);

    let others = h.all_transactions("q=starbucks").await;
    assert!(
        others
            .iter()
            .filter(|t| t["id"] != first["id"])
            .all(|t| t["categorization"]["kind"] == "rule" && t["category"] == dining)
    );

    h.admin(
        "/_admin/transactions",
        json!({"account_id": fake_teller::ALEX_CARD, "amount": "6.75", "description": "STARBUCKS STORE 09999", "counterparty": "Starbucks"}),
    )
    .await;
    let run = h.sync().await;
    assert_eq!(run["added"], 1);
    let newest = h.all_transactions("q=STARBUCKS%20STORE%2009999").await;
    assert_eq!(newest.len(), 1);
    assert_eq!(
        newest[0]["categorization"],
        json!({"kind": "rule", "category": dining, "rule": rules[0]["id"]})
    );
}

#[tokio::test]
async fn budget_carries_overspending_forward() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;
    let groceries = h.category_id("Groceries").await;
    for merchant in ["Safeway", "Trader Joe's"] {
        h.post("/rules", json!({"matcher": {"type": "merchant_equals", "value": merchant}, "category": groceries})).await;
    }

    let this = first_of_month(today());
    let prev = prev_month(today());
    h.ok(
        Method::PUT,
        &format!("/budget/{}/{groceries}", month_of(prev)),
        Some(json!({"assigned": 1_000})),
    )
    .await;
    let budget = h
        .ok(
            Method::PUT,
            &format!("/budget/{}/{groceries}", month_of(this)),
            Some(json!({"assigned": 50_000})),
        )
        .await;

    // The envelope opens at the first assignment, last month, so earlier spending does not roll over.
    let grocery_txs = h.all_transactions(&format!("category={groceries}")).await;
    let last_month: i64 = grocery_txs
        .iter()
        .filter(|t| date(t) >= prev && date(t) < this)
        .map(amount)
        .sum();
    let during: i64 = grocery_txs
        .iter()
        .filter(|t| date(t) >= this)
        .map(amount)
        .sum();
    let expected_rollover = 1_000 + last_month;
    assert!(
        expected_rollover < 0,
        "the fixtures spend more than $10 on groceries last month"
    );

    let line = budget["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["category"] == groceries)
        .unwrap();
    assert_eq!(budget["month"], month_of(this));
    assert_eq!(line["rollover"], expected_rollover);
    assert_eq!(line["assigned"], 50_000);
    assert_eq!(line["activity"], during);
    assert_eq!(line["available"], expected_rollover + 50_000 + during);

    let prev_budget = h.get(&format!("/budget?month={}", month_of(prev))).await;
    let prev_line = prev_budget["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["category"] == groceries)
        .unwrap();
    assert_eq!(prev_line["pace"]["kind"], "over");
    assert!(
        prev_budget["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["category"] == groceries && a["kind"] == "over")
    );

    let suggested = line["suggested"]
        .as_i64()
        .expect("at least two complete months of grocery data");
    assert_eq!(suggested % 500, 0);
    let dining = h.category_id("Dining").await;
    h.post(
        "/rules",
        json!({"matcher": {"type": "merchant_contains", "value": "chipotle"}, "category": dining}),
    )
    .await;
    let applied = h
        .post(
            &format!("/budget/{}/apply-suggestions", month_of(this)),
            json!(null),
        )
        .await;
    let line_for = |id: i64| {
        applied["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["category"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        line_for(groceries)["assigned"],
        50_000,
        "apply-suggestions keeps amounts the user set"
    );
    let dining_line = line_for(dining);
    assert!(dining_line["suggested"].is_i64());
    assert_eq!(dining_line["assigned"], dining_line["suggested"]);
}

#[tokio::test]
async fn suggestions_skip_the_partial_first_month() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;
    let groceries = h.category_id("Groceries").await;
    for merchant in ["Safeway", "Trader Joe's"] {
        h.post("/rules", json!({"matcher": {"type": "merchant_equals", "value": merchant}, "category": groceries})).await;
    }

    // The household's data covers a month only when every account's first transaction is on or before its first day.
    let txs = h.all_transactions("").await;
    let mut first_by_account: BTreeMap<i64, NaiveDate> = BTreeMap::new();
    for t in &txs {
        let first = first_by_account
            .entry(t["account"].as_i64().unwrap())
            .or_insert(date(t));
        *first = (*first).min(date(t));
    }
    let data_start = *first_by_account.values().max().unwrap();
    assert!(
        data_start.day() > 1,
        "fixtures start mid-month: {data_start}"
    );
    let this = first_of_month(today());
    let mut monthly: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for t in txs.iter().filter(|t| t["category"] == groceries) {
        let month = first_of_month(date(t));
        if month >= data_start && month < this {
            *monthly.entry(month).or_default() -= amount(t);
        }
    }
    let mut spent: Vec<i64> = monthly.into_values().collect();
    spent.sort_unstable();
    assert!(spent.len() >= 2, "{spent:?}");
    let mid = spent.len() / 2;
    let median = if spent.len() % 2 == 1 {
        spent[mid]
    } else {
        (spent[mid - 1] + spent[mid] + 1) / 2
    };
    let expected = (median + 499) / 500 * 500;

    let budget = h.get(&format!("/budget?month={}", month_of(this))).await;
    let line = budget["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["category"] == groceries)
        .unwrap();
    assert_eq!(line["suggested"], expected);
}

#[tokio::test]
async fn dashboard_totals_match_transactions() {
    let h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    h.link(
        fake_teller::SAM_TOKEN,
        fake_teller::SAM_ENROLLMENT,
        "Harbor Bank",
    )
    .await;
    h.sync().await;
    let groceries = h.category_id("Groceries").await;
    let paycheck = h.category_id("Paycheck").await;
    let card_payment = h.category_id("Credit Card Payment").await;
    for (kind, value, category) in [
        ("merchant_equals", "Safeway", groceries),
        ("merchant_equals", "Acme Corp", paycheck),
        ("merchant_equals", "Globex", paycheck),
        ("description_contains", "payment", card_payment),
    ] {
        h.post(
            "/rules",
            json!({"matcher": {"type": kind, "value": value}, "category": category}),
        )
        .await;
    }
    let month = month_of(today());
    h.ok(
        Method::PUT,
        &format!("/budget/{month}/{groceries}"),
        Some(json!({"assigned": 60_000})),
    )
    .await;

    let dash = h.get(&format!("/dashboard?month={month}")).await;
    let budget = h.get(&format!("/budget?month={month}")).await;
    let txs = h.all_transactions(&format!("month={month}")).await;
    let categories = h.get("/categories").await;
    let kind_of: BTreeMap<i64, String> = categories
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_i64().unwrap(),
                c["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let spend = |t: &Value| match t["category"].as_i64().map(|c| kind_of[&c].as_str()) {
        Some("expense") => -amount(t),
        None if amount(t) < 0 => -amount(t),
        _ => 0,
    };
    let spent: i64 = txs.iter().map(spend).sum();
    let income: i64 = txs
        .iter()
        .filter(|t| t["category"] == paycheck)
        .map(amount)
        .sum();
    let budgeted: i64 = budget["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["rollover"].as_i64().unwrap() + l["assigned"].as_i64().unwrap())
        .sum();
    let needs_review = h.all_transactions("uncategorized=true").await.len();

    assert_eq!(dash["spent"], spent);
    assert_eq!(dash["income"], income);
    assert_eq!(dash["left_to_spend"], budgeted - spent);
    assert_eq!(dash["needs_review_count"], needs_review);
    assert_eq!(dash["alerts"], budget["alerts"]);

    let days = dash["cumulative_daily"].as_array().unwrap();
    let last_filled = days
        .iter()
        .filter_map(|d| d["this_month"].as_i64())
        .next_back()
        .unwrap();
    assert_eq!(
        days.len() as u32,
        (first_of_month(today()) + chrono::Months::new(1) - chrono::Days::new(1)).day()
    );
    assert_eq!(last_filled, spent);
    assert_eq!(
        days.iter().filter(|d| d["this_month"].is_i64()).count() as u32,
        today().day()
    );

    let grocery_row = dash["by_category"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["category"] == groceries)
        .unwrap();
    let grocery_spent: i64 = txs
        .iter()
        .filter(|t| t["category"] == groceries)
        .map(|t| -amount(t))
        .sum();
    assert_eq!(
        (
            grocery_row["spent"].as_i64(),
            grocery_row["assigned"].as_i64()
        ),
        (Some(grocery_spent), Some(60_000))
    );

    let recent = dash["recent"].as_array().unwrap();
    assert_eq!(recent.len(), txs.len().min(10));
    assert_eq!(recent.as_slice(), &txs[..recent.len()]);
}

#[tokio::test]
async fn shutdown_lets_a_running_sync_finish() {
    let mut h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    let sync = h.start_slow_sync(1_500).await;
    h.shut_down().await;
    let run = sync.await.unwrap();
    assert_eq!(run["outcome"], "ok", "{run}");
    assert!(run["added"].as_u64().unwrap() > 50);
}

#[tokio::test]
async fn shutdown_marks_a_stuck_sync_interrupted() {
    let mut h = Harness::start().await;
    h.setup().await;
    h.link(
        fake_teller::ALEX_TOKEN,
        fake_teller::ALEX_ENROLLMENT,
        "Maple Credit Union",
    )
    .await;
    let sync = h.start_slow_sync(60_000).await;
    let took = h.shut_down().await;
    assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    let run = sync.await.unwrap();
    assert_eq!(run["outcome"], "interrupted", "{run}");
    assert!(run["finished_at"].is_string());
}

#[tokio::test]
async fn errors_use_json_bodies_and_the_spa_falls_back_to_index() {
    let h = Harness::start().await;
    h.setup().await;
    let (status, body) = h.call(Method::GET, "/nope", None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let (status, body) = h.call(Method::GET, "/budget?month=2026-13", None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_request"))
    );
    let (status, body) = h
        .call(
            Method::POST,
            "/rules",
            Some(json!({"matcher": {"type": "merchant_equals", "value": " "}, "category": 1})),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_request"))
    );

    let page = h
        .client
        .get(format!("{}/budget/2026-12", h.root))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert!(page.text().await.unwrap().contains("<title>Hearth</title>"));
}
