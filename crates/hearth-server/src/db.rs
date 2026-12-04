//! SQLite pool setup.

use std::path::Path;
use std::str::FromStr;

use anyhow::Context;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

/// Opens or creates the database, applies migrations, and marks sync runs that a
/// previous process left `running` as `interrupted`.
///
/// # Errors
///
/// Returns an error when the file cannot be opened or a migration fails.
pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))
        .with_context(|| format!("parsing database path {}", path.display()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .with_context(|| format!("opening {}", path.display()))?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("running migrations")?;
    sqlx::query(
        "UPDATE sync_runs SET outcome = 'interrupted', finished_at = ? WHERE outcome = 'running'",
    )
    .bind(chrono::Utc::now())
    .execute(&pool)
    .await
    .context("marking interrupted sync runs")?;
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_are_idempotent_and_schema_rejects_inconsistent_categorization() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let pool = open(&path).await.unwrap();
        pool.close().await;
        let pool = open(&path).await.unwrap();

        let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM categories")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(count > 0);

        sqlx::query("INSERT INTO users (name, email, password_hash) VALUES ('A', 'a@x', 'h')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO enrollments (provider_id, access_token, owner_id, institution, status) VALUES ('e', 't', 1, 'B', 'active')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO accounts (enrollment_id, provider_id, name, type, subtype, last4) VALUES (1, 'a', 'C', 'depository', 'checking', '1')")
            .execute(&pool)
            .await
            .unwrap();
        let insert = |categorization: &'static str, category: Option<i64>| {
            sqlx::query(
                "INSERT INTO transactions (account_id, provider_id, date, amount, status, merchant, description, categorization, category_id)
                 VALUES (1, ?, '2026-12-01', -100, 'posted', 'M', 'D', ?, ?)",
            )
            .bind(format!("{categorization}{category:?}"))
            .bind(categorization)
            .bind(category)
        };
        assert!(insert("uncategorized", None).execute(&pool).await.is_ok());
        assert!(
            insert("uncategorized", Some(1))
                .execute(&pool)
                .await
                .is_err()
        );
        assert!(
            insert("manual", Some(1)).execute(&pool).await.is_err(),
            "manual needs categorized_by"
        );
    }
}
