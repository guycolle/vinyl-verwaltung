//! Regular work in the background: backup and removal of what nobody needs any more.

use std::time::Duration;

use chrono::Utc;

use crate::{
    auth, backup, covers, releases, sources,
    state::{App, AppState},
};

/// A missed or failed backup is made up for after this time at the latest.
const INTERVAL: Duration = Duration::from_secs(3600);

/// Runs until the task is aborted.
pub async fn run_forever(app: AppState) {
    let mut interval = tokio::time::interval(INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        run(&app).await;
    }
}

/// Every step runs even if another one fails.
pub async fn run(app: &App) {
    let today = Utc::now().with_timezone(&app.config.time_zone).date_naive();
    // First of all, so the backup still has what is deleted afterwards.
    report("backup", backup::run(&app.db, &app.data_dir, today).await);
    report("sessions", auth::delete_expired_sessions(&app.db).await);
    report(
        "cache",
        sources::delete_expired_cache(&app.db)
            .await
            .map_err(Into::into),
    );
    report(
        "releases",
        releases::delete_unused(&app.db).await.map_err(Into::into),
    );
    report("covers", delete_unused_covers(app).await);
    app.limits.forget_idle_clients();
}

async fn delete_unused_covers(app: &App) -> anyhow::Result<u64> {
    let mut used = releases::cover_names(&app.db).await?;
    // Otherwise a restored backup would have records without covers, and own photos would be lost.
    used.extend(backup::cover_names(&app.data_dir).await?);
    covers::delete_unused(&app.data_dir, &used).await
}

fn report<T: std::fmt::Debug>(task: &str, result: anyhow::Result<T>) {
    match result {
        Ok(result) => tracing::debug!(task, ?result, "maintenance"),
        Err(error) => tracing::error!(task, error = format!("{error:#}"), "maintenance failed"),
    }
}
