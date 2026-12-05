//! Router assembly and the serve loop.

use std::future::{Future, IntoFuture};
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::routing::{delete, get, patch, post, put};
use tokio::net::TcpListener;
use tower_http::services::{ServeDir, ServeFile};

use crate::config::Config;
use crate::error::AppError;
use crate::state::AppState;
use crate::teller::HttpTeller;
use crate::{auth, budget, db, routes, store, sync};

fn router(state: AppState, web_dist: &Path) -> Router {
    let api = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(auth::me))
        .route("/users", get(auth::list_users).post(auth::create_user))
        .route(
            "/enrollments",
            get(routes::list_enrollments).post(routes::link_enrollment),
        )
        .route("/enrollments/{id}", delete(routes::delete_enrollment))
        .route("/sync", post(routes::run_sync))
        .route("/accounts", get(routes::list_accounts))
        .route("/transactions", get(routes::list_transactions))
        .route("/transactions/{id}", patch(routes::update_transaction))
        .route(
            "/categories",
            get(routes::list_categories).post(routes::create_category),
        )
        .route(
            "/categories/{id}",
            patch(routes::update_category).delete(routes::delete_category),
        )
        .route("/rules", get(routes::list_rules).post(routes::create_rule))
        .route("/rules/preview", post(routes::preview_rule))
        .route(
            "/rules/{id}",
            patch(routes::update_rule).delete(routes::delete_rule),
        )
        .route("/budget", get(budget::get_budget))
        .route("/budget/{month}/{category}", put(budget::assign))
        .route(
            "/budget/{month}/apply-suggestions",
            post(budget::apply_suggestions),
        )
        .route("/dashboard", get(budget::dashboard))
        .fallback(|| async { AppError::NotFound("route") });
    let spa = ServeDir::new(web_dist).fallback(ServeFile::new(web_dist.join("index.html")));
    Router::new()
        .nest("/api", api)
        .fallback_service(spa)
        .with_state(state)
}

/// How long shutdown waits for a running sync before it marks the run `interrupted`.
const SYNC_SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// Opens the database, rebuilds the classifier, starts the background sync, and
/// serves on `listener` until `shutdown` resolves.
///
/// Shutdown stops the background sync, lets in-flight requests finish, and
/// gives a running sync [`SYNC_SHUTDOWN_GRACE`] to finish. A sync still running
/// then is aborted, its database transaction rolls back, and its run is marked
/// `interrupted`.
///
/// # Errors
///
/// Returns an error when the database, the Teller identity, or the listener fails.
pub async fn serve(
    config: &Config,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let pool = db::open(&config.database_path).await?;
    let teller = HttpTeller::new(&config.teller_base_url, config.teller_identity.as_ref())?;
    let state = AppState::new(pool, teller);
    store::recategorize(&state)
        .await
        .context("building the classifier")?;
    let background = config
        .sync_interval
        .map(|every| sync::spawn_background(state.clone(), every));
    let (stop_http, http_stopped) = tokio::sync::oneshot::channel::<()>();
    let http = axum::serve(listener, router(state.clone(), &config.web_dist))
        .with_graceful_shutdown(async move {
            http_stopped.await.ok();
        })
        .into_future();
    tokio::pin!(http);
    let early = tokio::select! {
        result = &mut http => Some(result),
        () = shutdown => None,
    };
    if let Some(task) = background {
        task.abort();
    }
    let result = match early {
        Some(result) => result,
        None => {
            tracing::info!("shutting down");
            stop_http.send(()).ok();
            let (result, ()) =
                tokio::join!(http, sync::finish_or_interrupt(&state, SYNC_SHUTDOWN_GRACE));
            result
        }
    };
    state.db.close().await;
    result.context("serving HTTP")
}
