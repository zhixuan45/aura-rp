use mellowlight_core_types::{CoreError, CoreResult, Sticker};
use sha2::{Digest, Sha256};
use sqlx::Row;

use crate::db::{map_sqlx, Database};

impl Database {
    pub(crate) async fn init_sticker_schema(&self) -> CoreResult<()> {
        sqlx::query("CREATE TABLE IF NOT EXISTS app_settings (key TEXT PRIMARY KEY NOT NULL, value INTEGER NOT NULL)")
            .execute(self.pool()).await.map_err(map_sqlx)?;
        sqlx::query("CREATE TABLE IF NOT EXISTS stickers (id TEXT PRIMARY KEY NOT NULL, content_hash TEXT NOT NULL UNIQUE, category TEXT NOT NULL, keywords_json TEXT NOT NULL, description TEXT NOT NULL, mime_type TEXT NOT NULL, image BLOB NOT NULL)")
            .execute(self.pool()).await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn chat_stickers_enabled(&self) -> CoreResult<bool> {
        let value: Option<i64> = sqlx::query_scalar(
            "SELECT value FROM app_settings WHERE key = 'chat_stickers_enabled'",
        )
        .fetch_optional(self.pool())
        .await
        .map_err(map_sqlx)?;
        Ok(value.unwrap_or(0) != 0)
    }

    pub async fn set_chat_stickers_enabled(&self, enabled: bool) -> CoreResult<()> {
        sqlx::query("INSERT INTO app_settings(key, value) VALUES('chat_stickers_enabled', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(i64::from(enabled))
            .execute(self.pool()).await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn store_sticker(&self, sticker: &Sticker, bytes: &[u8]) -> CoreResult<Sticker> {
        let digest = hex::encode(Sha256::digest(bytes));
        sqlx::query("INSERT INTO stickers(id, content_hash, category, keywords_json, description, mime_type, image) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(content_hash) DO NOTHING")
            .bind(&sticker.id).bind(&digest).bind(&sticker.category)
            .bind(serde_json::to_string(&sticker.keywords)?).bind(&sticker.description)
            .bind(&sticker.mime_type).bind(bytes).execute(self.pool()).await.map_err(map_sqlx)?;
        let row = sqlx::query("SELECT id, category, keywords_json, description, mime_type FROM stickers WHERE content_hash = ?1")
            .bind(digest)
            .fetch_one(self.pool()).await.map_err(map_sqlx)?;
        sticker_from_row(row)
    }

    pub async fn list_stickers(
        &self,
        query: Option<&str>,
        category: Option<&str>,
    ) -> CoreResult<Vec<Sticker>> {
        let rows = sqlx::query(
            r#"SELECT id, category, keywords_json, description, mime_type FROM stickers
               WHERE (?1 IS NULL OR category = ?1 COLLATE NOCASE)
               AND (?2 IS NULL OR instr(lower(category), lower(?2)) > 0
                    OR instr(lower(description), lower(?2)) > 0 OR EXISTS (
                        SELECT 1 FROM json_each(keywords_json) WHERE instr(lower(value), lower(?2)) > 0))
               ORDER BY rowid DESC"#,
        )
        .bind(category.map(str::trim).filter(|value| !value.is_empty()))
        .bind(query.map(str::trim).filter(|value| !value.is_empty()))
        .fetch_all(self.pool()).await.map_err(map_sqlx)?;
        rows.into_iter().map(sticker_from_row).collect()
    }

    pub async fn get_sticker_image(&self, id: &str) -> CoreResult<(String, Vec<u8>)> {
        let row = sqlx::query("SELECT mime_type, image FROM stickers WHERE id = ?1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(map_sqlx)?
            .ok_or_else(|| CoreError::NotFound(format!("sticker {id}")))?;
        Ok((
            row.try_get("mime_type").map_err(map_sqlx)?,
            row.try_get("image").map_err(map_sqlx)?,
        ))
    }
}

fn sticker_from_row(row: sqlx::sqlite::SqliteRow) -> CoreResult<Sticker> {
    Ok(Sticker {
        id: row.try_get("id").map_err(map_sqlx)?,
        category: row.try_get("category").map_err(map_sqlx)?,
        keywords: serde_json::from_str(
            &row.try_get::<String, _>("keywords_json")
                .map_err(map_sqlx)?,
        )?,
        description: row.try_get("description").map_err(map_sqlx)?,
        mime_type: row.try_get("mime_type").map_err(map_sqlx)?,
    })
}
