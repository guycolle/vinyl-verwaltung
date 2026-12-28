//! Daily copy of the database.

use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use chrono::NaiveDate;
use sqlx::{ConnectOptions, SqlitePool, sqlite::SqliteConnectOptions};

use crate::data_dir::DataDir;

/// Number of backups that are kept.
const KEPT: usize = 14;
const PREFIX: &str = "vinyl-";
const SUFFIX: &str = ".db";

/// Creates the backup for `day` unless it exists, and deletes the oldest ones.
pub async fn run(db: &SqlitePool, data_dir: &DataDir, day: NaiveDate) -> anyhow::Result<()> {
    let path = data_dir.backups().join(format!("{PREFIX}{day}{SUFFIX}"));
    if !tokio::fs::try_exists(&path).await? {
        create(db, &path).await?;
        tracing::info!(path = %path.display(), "backup created");
    }
    delete_old(&data_dir.backups()).await
}

async fn create(db: &SqlitePool, path: &Path) -> anyhow::Result<()> {
    // A crash leaves only this file behind, never a backup that is incomplete.
    let temporary = path.with_extension("tmp");
    if tokio::fs::try_exists(&temporary).await? {
        tokio::fs::remove_file(&temporary).await?;
    }
    let target = temporary.to_str().context("the path is not UTF-8")?;
    // Includes everything that is still in the WAL, and does not block other users.
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(db)
        .await
        .context("cannot write the backup")?;
    verify(&temporary).await?;
    tokio::fs::File::open(&temporary).await?.sync_all().await?;
    tokio::fs::rename(&temporary, path).await?;
    Ok(())
}

async fn verify(path: &Path) -> anyhow::Result<()> {
    let mut connection = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .connect()
        .await?;
    let result: String = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_one(&mut connection)
        .await?;
    ensure!(result == "ok", "the backup is damaged: {result}");
    Ok(())
}

/// Only touches files that this module has named.
async fn delete_old(directory: &Path) -> anyhow::Result<()> {
    let mut backups: Vec<(NaiveDate, PathBuf)> = Vec::new();
    let mut files = tokio::fs::read_dir(directory).await?;
    while let Some(file) = files.next_entry().await? {
        if let Some(day) = file.file_name().to_str().and_then(day_of) {
            backups.push((day, file.path()));
        }
    }
    backups.sort_unstable();
    let surplus = backups.len().saturating_sub(KEPT);
    for (_, path) in &backups[..surplus] {
        tokio::fs::remove_file(path).await?;
        tracing::info!(path = %path.display(), "old backup deleted");
    }
    Ok(())
}

fn day_of(name: &str) -> Option<NaiveDate> {
    name.strip_prefix(PREFIX)?
        .strip_suffix(SUFFIX)?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    async fn setup() -> (tempfile::TempDir, DataDir, SqlitePool) {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::prepare(temp.path()).await.unwrap();
        let db = db::open(temp.path()).await.unwrap();
        (temp, data_dir, db)
    }

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn names(data_dir: &DataDir) -> Vec<String> {
        let files = std::fs::read_dir(data_dir.backups()).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    async fn add_release(db: &SqlitePool, title: &str) {
        sqlx::query("INSERT INTO releases (artist, title) VALUES ('Artist', ?)")
            .bind(title)
            .execute(db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_backup_can_replace_the_database() {
        let (_temp, data_dir, db) = setup().await;
        add_release(&db, "before").await;
        run(&db, &data_dir, day(1)).await.unwrap();
        // The second run on the same day keeps the first backup.
        add_release(&db, "after").await;
        run(&db, &data_dir, day(1)).await.unwrap();
        assert_eq!(names(&data_dir), ["vinyl-2026-12-01.db"]);

        let restored = tempfile::tempdir().unwrap();
        std::fs::copy(
            data_dir.backups().join("vinyl-2026-12-01.db"),
            restored.path().join(db::DATABASE_FILE),
        )
        .unwrap();
        let restored = db::open(restored.path()).await.unwrap();
        let titles: Vec<String> = sqlx::query_scalar("SELECT title FROM releases")
            .fetch_all(&restored)
            .await
            .unwrap();
        assert_eq!(titles, ["before"]);
        add_release(&restored, "new").await;
    }

    #[tokio::test]
    async fn keeps_the_last_14_backups_and_foreign_files() {
        let (_temp, data_dir, db) = setup().await;
        let foreign = ["vinyl-2020-01-01.db.bak", "vinyl-vor-umzug.db", "notes.txt"];
        for name in foreign {
            std::fs::write(data_dir.backups().join(name), b"x").unwrap();
        }
        for number in 1..=16 {
            run(&db, &data_dir, day(number)).await.unwrap();
        }
        let names = names(&data_dir);
        assert_eq!(names.len(), 14 + foreign.len());
        assert!(!names.contains(&"vinyl-2026-12-02.db".to_owned()));
        assert!(names.contains(&"vinyl-2026-12-03.db".to_owned()));
        for name in foreign {
            assert!(names.contains(&name.to_owned()));
        }
    }

    #[tokio::test]
    async fn replaces_the_rest_of_an_interrupted_backup() {
        let (_temp, data_dir, db) = setup().await;
        std::fs::write(data_dir.backups().join("vinyl-2026-12-01.tmp"), b"half").unwrap();
        run(&db, &data_dir, day(1)).await.unwrap();
        assert_eq!(names(&data_dir), ["vinyl-2026-12-01.db"]);
    }
}
