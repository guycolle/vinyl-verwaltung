//! User accounts. The key is the Entra object ID, because e-mail addresses can change.

use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub display_name: String,
}

/// Creates the user on the first login and updates name and e-mail address on later ones.
pub async fn upsert(
    db: &SqlitePool,
    entra_oid: Uuid,
    email: &str,
    display_name: &str,
) -> Result<i64, sqlx::Error> {
    let oid = entra_oid.to_string();
    sqlx::query_scalar!(
        r#"
        INSERT INTO users (entra_oid, email, display_name)
        VALUES (?, ?, ?)
        ON CONFLICT (entra_oid) DO UPDATE
        SET email = excluded.email, display_name = excluded.display_name
        RETURNING id AS "id!"
        "#,
        oid,
        email,
        display_name,
    )
    .fetch_one(db)
    .await
}

pub async fn find(db: &SqlitePool, id: i64) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        "SELECT id, email, display_name FROM users WHERE id = ?",
        id
    )
    .fetch_optional(db)
    .await
}
