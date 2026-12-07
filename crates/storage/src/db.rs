use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;

use mellowlight_core_types::{
    CharacterCard, CoreError, CoreResult, MediaAttachment, MediaCapability, MediaKind,
    MediaProviderConfig, MediaProviderKind, MediaStatus, MemoryBudgetStats, MemoryEntry,
    MemoryTier, Message, MessageBranch, MessageRole, ModelRateLimitConfig, ProviderConfig,
    ProviderKind, Session, WorldBook, LONG_TERM_MEMORY_MAX_BYTES, SHORT_TERM_MEMORY_MAX_BYTES,
};
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow, SqliteSynchronous,
};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldBookRecord {
    pub book: WorldBook,
    pub updated_at: i64,
}

pub(crate) fn map_sqlx(err: sqlx::Error) -> CoreError {
    CoreError::Storage(err.to_string())
}

fn role_to_str(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::System => "system",
    }
}

fn str_to_role(s: &str) -> CoreResult<MessageRole> {
    match s {
        "user" => Ok(MessageRole::User),
        "assistant" => Ok(MessageRole::Assistant),
        "system" => Ok(MessageRole::System),
        other => Err(CoreError::Storage(format!("unknown message role: {other}"))),
    }
}

fn provider_kind_to_str(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Gemini => "gemini",
        ProviderKind::OpenAiCompat => "openAiCompat",
    }
}

fn str_to_provider_kind(s: &str) -> CoreResult<ProviderKind> {
    match s {
        "gemini" => Ok(ProviderKind::Gemini),
        "openAiCompat" => Ok(ProviderKind::OpenAiCompat),
        other => Err(CoreError::Storage(format!("unknown provider kind: {other}"))),
    }
}

fn media_kind_to_str(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Illustration => "illustration",
        MediaKind::PvVideo => "pvVideo",
        MediaKind::Voice => "voice",
    }
}

fn str_to_media_kind(s: &str) -> CoreResult<MediaKind> {
    match s {
        "illustration" => Ok(MediaKind::Illustration),
        "pvVideo" => Ok(MediaKind::PvVideo),
        "voice" => Ok(MediaKind::Voice),
        other => Err(CoreError::Storage(format!("unknown media kind: {other}"))),
    }
}

fn media_status_to_str(status: MediaStatus) -> &'static str {
    match status {
        MediaStatus::Pending => "pending",
        MediaStatus::Generating => "generating",
        MediaStatus::Ready => "ready",
        MediaStatus::Failed => "failed",
    }
}

fn str_to_media_status(s: &str) -> CoreResult<MediaStatus> {
    match s {
        "pending" => Ok(MediaStatus::Pending),
        "generating" => Ok(MediaStatus::Generating),
        "ready" => Ok(MediaStatus::Ready),
        "failed" => Ok(MediaStatus::Failed),
        other => Err(CoreError::Storage(format!("unknown media status: {other}"))),
    }
}

fn media_provider_kind_to_str(kind: MediaProviderKind) -> &'static str {
    match kind {
        MediaProviderKind::CloudImage => "cloudImage",
        MediaProviderKind::ComfyUi => "comfyUi",
        MediaProviderKind::OpenAiImage => "openAiImage",
        MediaProviderKind::CloudVideo => "cloudVideo",
        MediaProviderKind::Tts => "tts",
    }
}

fn str_to_media_provider_kind(s: &str) -> CoreResult<MediaProviderKind> {
    match s {
        "cloudImage" => Ok(MediaProviderKind::CloudImage),
        "comfyUi" => Ok(MediaProviderKind::ComfyUi),
        "openAiImage" => Ok(MediaProviderKind::OpenAiImage),
        "cloudVideo" => Ok(MediaProviderKind::CloudVideo),
        "tts" => Ok(MediaProviderKind::Tts),
        other => Err(CoreError::Storage(format!(
            "unknown media provider kind: {other}"
        ))),
    }
}

fn media_capability_to_str(cap: MediaCapability) -> &'static str {
    match cap {
        MediaCapability::ImageOnly => "imageOnly",
        MediaCapability::VideoOnly => "videoOnly",
        MediaCapability::ImageAndVideo => "imageAndVideo",
        MediaCapability::Tts => "tts",
    }
}

fn str_to_media_capability(s: &str) -> CoreResult<MediaCapability> {
    match s {
        "imageOnly" => Ok(MediaCapability::ImageOnly),
        "videoOnly" => Ok(MediaCapability::VideoOnly),
        "imageAndVideo" => Ok(MediaCapability::ImageAndVideo),
        "tts" => Ok(MediaCapability::Tts),
        other => Err(CoreError::Storage(format!(
            "unknown media capability: {other}"
        ))),
    }
}

fn memory_tier_to_str(tier: MemoryTier) -> &'static str {
    match tier {
        MemoryTier::ShortTerm => "shortTerm",
        MemoryTier::LongTerm => "longTerm",
    }
}

fn str_to_memory_tier(s: &str) -> CoreResult<MemoryTier> {
    match s {
        "shortTerm" => Ok(MemoryTier::ShortTerm),
        "longTerm" => Ok(MemoryTier::LongTerm),
        other => Err(CoreError::Storage(format!("unknown memory tier: {other}"))),
    }
}

/// Computes the byte footprint of a memory entry for tier budget enforcement.
pub fn memory_entry_bytes(entry: &MemoryEntry) -> usize {
    entry.title.len()
        + entry.content.len()
        + entry.keywords.iter().map(|k| k.len()).sum::<usize>()
}

fn row_to_memory_entry(row: SqliteRow) -> CoreResult<MemoryEntry> {
    let tier_str: String = row.try_get("tier").map_err(map_sqlx)?;
    let keywords_json: String = row
        .try_get("keywords_json")
        .unwrap_or_else(|_| "[]".to_string());
    let importance: i64 = row.try_get("importance").map_err(map_sqlx)?;
    let pinned_core: i64 = row.try_get("pinned_core").map_err(map_sqlx)?;
    let token_estimate: i64 = row.try_get("token_estimate").map_err(map_sqlx)?;

    Ok(MemoryEntry {
        id: row.try_get("id").map_err(map_sqlx)?,
        session_id: row.try_get("session_id").map_err(map_sqlx)?,
        character_id: row.try_get("character_id").map_err(map_sqlx)?,
        tier: str_to_memory_tier(&tier_str)?,
        title: row.try_get("title").map_err(map_sqlx)?,
        keywords: serde_json::from_str(&keywords_json)?,
        content: row.try_get("content").map_err(map_sqlx)?,
        importance: importance.clamp(0, 100) as u8,
        pinned_core: pinned_core != 0,
        source_start_ts: row.try_get("source_start_ts").map_err(map_sqlx)?,
        source_end_ts: row.try_get("source_end_ts").map_err(map_sqlx)?,
        token_estimate: token_estimate.max(0) as u32,
        created_at: row.try_get("created_at").map_err(map_sqlx)?,
        updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
    })
}

fn prune_tier_entries(entries: Vec<MemoryEntry>, max_bytes: usize) -> Vec<MemoryEntry> {
    let mut deduped: HashMap<String, MemoryEntry> = HashMap::with_capacity(entries.len());
    for entry in entries {
        match deduped.get(&entry.id) {
            Some(existing) if existing.updated_at > entry.updated_at => {}
            _ => {
                deduped.insert(entry.id.clone(), entry);
            }
        }
    }

    let mut sorted: Vec<MemoryEntry> = deduped.into_values().collect();
    // Retain pinned_core first, then highest importance, then newest timestamp.
    sorted.sort_by(|a, b| {
        b.pinned_core
            .cmp(&a.pinned_core)
            .then_with(|| b.importance.cmp(&a.importance))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| b.source_end_ts.cmp(&a.source_end_ts))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut kept = Vec::new();
    let mut used_bytes = 0_usize;
    for entry in sorted {
        let size = memory_entry_bytes(&entry);
        if used_bytes.saturating_add(size) <= max_bytes {
            used_bytes += size;
            kept.push(entry);
        }
    }
    kept
}

fn compute_budget_stats(entries: &[MemoryEntry]) -> MemoryBudgetStats {
    let mut stats = MemoryBudgetStats {
        short_term_count: 0,
        short_term_bytes: 0,
        short_term_max_bytes: SHORT_TERM_MEMORY_MAX_BYTES,
        long_term_count: 0,
        long_term_bytes: 0,
        long_term_max_bytes: LONG_TERM_MEMORY_MAX_BYTES,
    };
    for entry in entries {
        let bytes = memory_entry_bytes(entry);
        match entry.tier {
            MemoryTier::ShortTerm => {
                stats.short_term_count += 1;
                stats.short_term_bytes += bytes;
            }
            MemoryTier::LongTerm => {
                stats.long_term_count += 1;
                stats.long_term_bytes += bytes;
            }
        }
    }
    stats
}

async fn upsert_memory_tx(tx: &mut Transaction<'_, Sqlite>, entry: &MemoryEntry) -> CoreResult<()> {
    let keywords_json = serde_json::to_string(&entry.keywords)?;
    sqlx::query(
        r#"
        INSERT INTO memories (
            id, session_id, character_id, tier, title, keywords_json, content,
            importance, pinned_core, source_start_ts, source_end_ts, token_estimate,
            created_at, updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(id) DO UPDATE SET
            session_id = excluded.session_id,
            character_id = excluded.character_id,
            tier = excluded.tier,
            title = excluded.title,
            keywords_json = excluded.keywords_json,
            content = excluded.content,
            importance = excluded.importance,
            pinned_core = excluded.pinned_core,
            source_start_ts = excluded.source_start_ts,
            source_end_ts = excluded.source_end_ts,
            token_estimate = excluded.token_estimate,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&entry.id)
    .bind(&entry.session_id)
    .bind(&entry.character_id)
    .bind(memory_tier_to_str(entry.tier))
    .bind(&entry.title)
    .bind(&keywords_json)
    .bind(&entry.content)
    .bind(i64::from(entry.importance.min(100)))
    .bind(if entry.pinned_core { 1_i64 } else { 0_i64 })
    .bind(entry.source_start_ts)
    .bind(entry.source_end_ts)
    .bind(i64::from(entry.token_estimate))
    .bind(entry.created_at)
    .bind(entry.updated_at)
    .execute(&mut **tx)
    .await
    .map_err(map_sqlx)?;
    Ok(())
}

async fn upsert_character_tx(
    tx: &mut Transaction<'_, Sqlite>,
    card: &CharacterCard,
) -> CoreResult<()> {
    let appearance_json = serde_json::to_string(&card.appearance_tags)?;
    let ref_images_json = serde_json::to_string(&card.reference_images)?;
    let world_info_json = serde_json::to_string(&card.world_info_ids)?;

    sqlx::query(
        r#"
        INSERT INTO characters (
            id, name, avatar, tagline, system_prompt, low_tier_prompt, first_message,
            appearance_tags_json, reference_images_json, world_info_ids_json,
            user_persona_name, user_persona, created_at, updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            avatar = excluded.avatar,
            tagline = excluded.tagline,
            system_prompt = excluded.system_prompt,
            low_tier_prompt = excluded.low_tier_prompt,
            first_message = excluded.first_message,
            appearance_tags_json = excluded.appearance_tags_json,
            reference_images_json = excluded.reference_images_json,
            world_info_ids_json = excluded.world_info_ids_json,
            user_persona_name = excluded.user_persona_name,
            user_persona = excluded.user_persona,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&card.id)
    .bind(&card.name)
    .bind(&card.avatar)
    .bind(&card.tagline)
    .bind(&card.system_prompt)
    .bind(&card.low_tier_prompt)
    .bind(&card.first_message)
    .bind(&appearance_json)
    .bind(&ref_images_json)
    .bind(&world_info_json)
    .bind(&card.user_persona_name)
    .bind(&card.user_persona)
    .bind(card.created_at)
    .bind(card.updated_at)
    .execute(&mut **tx)
    .await
    .map_err(map_sqlx)?;

    Ok(())
}

async fn upsert_world_book_tx(
    tx: &mut Transaction<'_, Sqlite>,
    book: &WorldBook,
    updated_at: i64,
) -> CoreResult<()> {
    let entries_json = serde_json::to_string(&book.entries)?;
    sqlx::query(
        r#"
        INSERT INTO world_books (id, title, entries_json, updated_at)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            entries_json = excluded.entries_json,
            updated_at = CASE
                WHEN world_books.title <> excluded.title
                    OR world_books.entries_json <> excluded.entries_json
                THEN excluded.updated_at
                ELSE world_books.updated_at
            END
        "#,
    )
    .bind(&book.id)
    .bind(&book.title)
    .bind(&entries_json)
    .bind(updated_at)
    .execute(&mut **tx)
    .await
    .map_err(map_sqlx)?;

    Ok(())
}

impl Database {
    pub async fn connect(database_url: &str) -> CoreResult<Self> {
        let is_memory = database_url == "sqlite::memory:" || database_url.contains(":memory:");
        let mut options = SqliteConnectOptions::from_str(database_url)
            .map_err(map_sqlx)?
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .synchronous(SqliteSynchronous::Normal)
            .pragma("temp_store", "MEMORY");

        if !is_memory {
            options = options.journal_mode(SqliteJournalMode::Wal);
        }

        let pool = SqlitePoolOptions::new()
            .max_connections(if is_memory { 1 } else { 5 })
            .connect_with(options)
            .await
            .map_err(map_sqlx)?;

        let db = Self { pool };
        db.init_schema().await?;
        db.init_sticker_schema().await?;
        Ok(db)
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    async fn init_schema(&self) -> CoreResult<()> {
        let statements = [
            r#"
            CREATE TABLE IF NOT EXISTS characters (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                avatar TEXT NOT NULL,
                tagline TEXT NOT NULL,
                system_prompt TEXT NOT NULL,
                low_tier_prompt TEXT NOT NULL DEFAULT '',
                first_message TEXT NOT NULL,
                appearance_tags_json TEXT NOT NULL,
                reference_images_json TEXT NOT NULL DEFAULT '[]',
                world_info_ids_json TEXT NOT NULL,
                user_persona_name TEXT NOT NULL DEFAULT '',
                user_persona TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY NOT NULL,
                character_id TEXT NOT NULL,
                title TEXT NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                unread_count INTEGER NOT NULL DEFAULT 0,
                last_message_preview TEXT NOT NULL DEFAULT '',
                user_persona_name TEXT NOT NULL DEFAULT '',
                user_persona TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS world_books (
                id TEXT PRIMARY KEY NOT NULL,
                title TEXT NOT NULL,
                entries_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY NOT NULL,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                branches_json TEXT NOT NULL,
                active_branch INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_messages_session_created
            ON messages (session_id, created_at)
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS providers (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                base_url TEXT NOT NULL,
                model TEXT NOT NULL,
                models_json TEXT NOT NULL DEFAULT '[]',
                rpm_limit INTEGER NOT NULL,
                tpm_limit INTEGER NOT NULL,
                rpd_limit INTEGER NOT NULL DEFAULT 0,
                model_rate_limits_json TEXT NOT NULL DEFAULT '{}',
                safety_block_none INTEGER NOT NULL DEFAULT 1,
                priority INTEGER NOT NULL DEFAULT 0,
                enabled INTEGER NOT NULL DEFAULT 1
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS media_assets (
                id TEXT PRIMARY KEY NOT NULL,
                session_id TEXT NOT NULL,
                message_id TEXT NOT NULL,
                kind TEXT NOT NULL,
                url_or_hash TEXT NOT NULL,
                prompt TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS media_providers (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                capability TEXT NOT NULL,
                base_url TEXT NOT NULL,
                model TEXT NOT NULL,
                models_json TEXT NOT NULL DEFAULT '[]',
                use_reference_image INTEGER NOT NULL DEFAULT 1,
                priority INTEGER NOT NULL DEFAULT 0,
                enabled INTEGER NOT NULL DEFAULT 1
            )
            "#,
            r#"
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY NOT NULL,
                session_id TEXT NOT NULL,
                character_id TEXT NOT NULL,
                tier TEXT NOT NULL,
                title TEXT NOT NULL,
                keywords_json TEXT NOT NULL DEFAULT '[]',
                content TEXT NOT NULL,
                importance INTEGER NOT NULL DEFAULT 50,
                pinned_core INTEGER NOT NULL DEFAULT 0,
                source_start_ts INTEGER NOT NULL DEFAULT 0,
                source_end_ts INTEGER NOT NULL DEFAULT 0,
                token_estimate INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            )
            "#,
            r#"
            CREATE INDEX IF NOT EXISTS idx_memories_session_tier_updated
            ON memories (session_id, tier, updated_at)
            "#,
        ];

        for stmt in statements {
            sqlx::query(stmt)
                .execute(&self.pool)
                .await
                .map_err(map_sqlx)?;
        }

        // Safe column migrations for existing SQLite databases.
        let _ = sqlx::query(
            "ALTER TABLE characters ADD COLUMN reference_images_json TEXT NOT NULL DEFAULT '[]'",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE providers ADD COLUMN models_json TEXT NOT NULL DEFAULT '[]'",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE media_providers ADD COLUMN models_json TEXT NOT NULL DEFAULT '[]'",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE characters ADD COLUMN user_persona_name TEXT NOT NULL DEFAULT ''",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE characters ADD COLUMN user_persona TEXT NOT NULL DEFAULT ''",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE sessions ADD COLUMN user_persona_name TEXT NOT NULL DEFAULT ''",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE sessions ADD COLUMN user_persona TEXT NOT NULL DEFAULT ''",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE characters ADD COLUMN low_tier_prompt TEXT NOT NULL DEFAULT ''",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE providers ADD COLUMN rpd_limit INTEGER NOT NULL DEFAULT 0",
        )
        .execute(&self.pool)
        .await;
        let _ = sqlx::query(
            "ALTER TABLE providers ADD COLUMN model_rate_limits_json TEXT NOT NULL DEFAULT '{}'",
        )
        .execute(&self.pool)
        .await;

        Ok(())
    }

    pub async fn list_characters(&self) -> CoreResult<Vec<CharacterCard>> {
        let rows = sqlx::query(
            r#"
            SELECT id, name, avatar, tagline, system_prompt, low_tier_prompt, first_message,
                   appearance_tags_json, reference_images_json, world_info_ids_json,
                   user_persona_name, user_persona, created_at, updated_at
            FROM characters
            ORDER BY updated_at DESC, name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let appearance_json: String = row.try_get("appearance_tags_json").map_err(map_sqlx)?;
            let ref_images_json: String = row
                .try_get("reference_images_json")
                .unwrap_or_else(|_| "[]".to_string());
            let world_info_json: String = row.try_get("world_info_ids_json").map_err(map_sqlx)?;
            result.push(CharacterCard {
                id: row.try_get("id").map_err(map_sqlx)?,
                name: row.try_get("name").map_err(map_sqlx)?,
                avatar: row.try_get("avatar").map_err(map_sqlx)?,
                tagline: row.try_get("tagline").map_err(map_sqlx)?,
                system_prompt: row.try_get("system_prompt").map_err(map_sqlx)?,
                low_tier_prompt: row.try_get("low_tier_prompt").unwrap_or_default(),
                first_message: row.try_get("first_message").map_err(map_sqlx)?,
                appearance_tags: serde_json::from_str(&appearance_json)?,
                reference_images: serde_json::from_str(&ref_images_json)?,
                world_info_ids: serde_json::from_str(&world_info_json)?,
                user_persona_name: row.try_get("user_persona_name").unwrap_or_default(),
                user_persona: row.try_get("user_persona").unwrap_or_default(),
                created_at: row.try_get("created_at").map_err(map_sqlx)?,
                updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
            });
        }
        Ok(result)
    }

    pub async fn get_character(&self, id: &str) -> CoreResult<Option<CharacterCard>> {
        let row = sqlx::query(
            r#"
            SELECT id, name, avatar, tagline, system_prompt, low_tier_prompt, first_message,
                   appearance_tags_json, reference_images_json, world_info_ids_json,
                   user_persona_name, user_persona, created_at, updated_at
            FROM characters
            WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        match row {
            Some(row) => {
                let appearance_json: String =
                    row.try_get("appearance_tags_json").map_err(map_sqlx)?;
                let ref_images_json: String = row
                    .try_get("reference_images_json")
                    .unwrap_or_else(|_| "[]".to_string());
                let world_info_json: String =
                    row.try_get("world_info_ids_json").map_err(map_sqlx)?;
                Ok(Some(CharacterCard {
                    id: row.try_get("id").map_err(map_sqlx)?,
                    name: row.try_get("name").map_err(map_sqlx)?,
                    avatar: row.try_get("avatar").map_err(map_sqlx)?,
                    tagline: row.try_get("tagline").map_err(map_sqlx)?,
                    system_prompt: row.try_get("system_prompt").map_err(map_sqlx)?,
                    low_tier_prompt: row.try_get("low_tier_prompt").unwrap_or_default(),
                    first_message: row.try_get("first_message").map_err(map_sqlx)?,
                    appearance_tags: serde_json::from_str(&appearance_json)?,
                    reference_images: serde_json::from_str(&ref_images_json)?,
                    world_info_ids: serde_json::from_str(&world_info_json)?,
                    user_persona_name: row.try_get("user_persona_name").unwrap_or_default(),
                    user_persona: row.try_get("user_persona").unwrap_or_default(),
                    created_at: row.try_get("created_at").map_err(map_sqlx)?,
                    updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
                }))
            }
            None => Ok(None),
        }
    }

    pub async fn upsert_character(&self, card: &CharacterCard) -> CoreResult<CharacterCard> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        upsert_character_tx(&mut tx, card).await?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(card.clone())
    }

    pub async fn upsert_character_with_world_books(
        &self,
        card: &CharacterCard,
        world_books: Option<&[WorldBook]>,
    ) -> CoreResult<CharacterCard> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        if let Some(books) = world_books {
            for book in books {
                upsert_world_book_tx(&mut tx, book, card.updated_at).await?;
            }
        }
        upsert_character_tx(&mut tx, card).await?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(card.clone())
    }

    pub async fn list_world_books(&self) -> CoreResult<Vec<WorldBook>> {
        Ok(self
            .list_world_book_records()
            .await?
            .into_iter()
            .map(|record| record.book)
            .collect())
    }

    pub async fn list_world_book_records(&self) -> CoreResult<Vec<WorldBookRecord>> {
        let rows = sqlx::query(
            r#"
            SELECT id, title, entries_json, updated_at
            FROM world_books
            ORDER BY title ASC, id ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        rows.into_iter()
            .map(|row| {
                let entries_json: String = row.try_get("entries_json").map_err(map_sqlx)?;
                Ok(WorldBookRecord {
                    book: WorldBook {
                        id: row.try_get("id").map_err(map_sqlx)?,
                        title: row.try_get("title").map_err(map_sqlx)?,
                        entries: serde_json::from_str(&entries_json)?,
                    },
                    updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
                })
            })
            .collect()
    }

    pub async fn get_world_books_by_ids(&self, ids: &[String]) -> CoreResult<Vec<WorldBook>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let ids_json = serde_json::to_string(ids)?;
        let rows = sqlx::query(
            r#"
            SELECT world_books.id, world_books.title, world_books.entries_json
            FROM json_each(?1) AS requested
            JOIN world_books ON world_books.id = CAST(requested.value AS TEXT)
            WHERE requested.type = 'text'
            GROUP BY requested.value, world_books.id, world_books.title, world_books.entries_json
            ORDER BY MIN(CAST(requested.key AS INTEGER))
            "#,
        )
        .bind(ids_json)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        rows.into_iter()
            .map(|row| {
                let entries_json: String = row.try_get("entries_json").map_err(map_sqlx)?;
                Ok(WorldBook {
                    id: row.try_get("id").map_err(map_sqlx)?,
                    title: row.try_get("title").map_err(map_sqlx)?,
                    entries: serde_json::from_str(&entries_json)?,
                })
            })
            .collect()
    }

    pub async fn upsert_world_book_if_newer(
        &self,
        book: &WorldBook,
        updated_at: i64,
    ) -> CoreResult<bool> {
        let entries_json = serde_json::to_string(&book.entries)?;
        let result = sqlx::query(
            r#"
            INSERT INTO world_books (id, title, entries_json, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                entries_json = excluded.entries_json,
                updated_at = excluded.updated_at
            WHERE excluded.updated_at > world_books.updated_at
            "#,
        )
        .bind(&book.id)
        .bind(&book.title)
        .bind(&entries_json)
        .bind(updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn list_sessions(&self) -> CoreResult<Vec<Session>> {
        let rows = sqlx::query(
            r#"
            SELECT id, character_id, title, pinned, unread_count, last_message_preview,
                   user_persona_name, user_persona, updated_at
            FROM sessions
            ORDER BY pinned DESC, updated_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut sessions = Vec::with_capacity(rows.len());
        for row in rows {
            let pinned: i64 = row.try_get("pinned").map_err(map_sqlx)?;
            let unread: i64 = row.try_get("unread_count").map_err(map_sqlx)?;
            sessions.push(Session {
                id: row.try_get("id").map_err(map_sqlx)?,
                character_id: row.try_get("character_id").map_err(map_sqlx)?,
                title: row.try_get("title").map_err(map_sqlx)?,
                pinned: pinned != 0,
                unread_count: unread.max(0) as u32,
                last_message_preview: row.try_get("last_message_preview").map_err(map_sqlx)?,
                user_persona_name: row.try_get("user_persona_name").unwrap_or_default(),
                user_persona: row.try_get("user_persona").unwrap_or_default(),
                updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
            });
        }
        Ok(sessions)
    }

    pub async fn get_session(&self, id: &str) -> CoreResult<Option<Session>> {
        let row = sqlx::query(
            r#"
            SELECT id, character_id, title, pinned, unread_count, last_message_preview,
                   user_persona_name, user_persona, updated_at
            FROM sessions
            WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        match row {
            Some(row) => {
                let pinned: i64 = row.try_get("pinned").map_err(map_sqlx)?;
                let unread: i64 = row.try_get("unread_count").map_err(map_sqlx)?;
                Ok(Some(Session {
                    id: row.try_get("id").map_err(map_sqlx)?,
                    character_id: row.try_get("character_id").map_err(map_sqlx)?,
                    title: row.try_get("title").map_err(map_sqlx)?,
                    pinned: pinned != 0,
                    unread_count: unread.max(0) as u32,
                    last_message_preview: row.try_get("last_message_preview").map_err(map_sqlx)?,
                    user_persona_name: row.try_get("user_persona_name").unwrap_or_default(),
                    user_persona: row.try_get("user_persona").unwrap_or_default(),
                    updated_at: row.try_get("updated_at").map_err(map_sqlx)?,
                }))
            }
            None => Ok(None),
        }
    }

    pub async fn create_session(&self, session: &Session) -> CoreResult<Session> {
        sqlx::query(
            r#"
            INSERT INTO sessions (
                id, character_id, title, pinned, unread_count, last_message_preview,
                user_persona_name, user_persona, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                character_id = excluded.character_id,
                title = excluded.title,
                pinned = excluded.pinned,
                unread_count = excluded.unread_count,
                last_message_preview = excluded.last_message_preview,
                user_persona_name = excluded.user_persona_name,
                user_persona = excluded.user_persona,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(&session.id)
        .bind(&session.character_id)
        .bind(&session.title)
        .bind(if session.pinned { 1_i64 } else { 0_i64 })
        .bind(session.unread_count as i64)
        .bind(&session.last_message_preview)
        .bind(&session.user_persona_name)
        .bind(&session.user_persona)
        .bind(session.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(session.clone())
    }

    pub async fn update_session_persona(
        &self,
        session_id: &str,
        user_persona_name: &str,
        user_persona: &str,
        updated_at: i64,
    ) -> CoreResult<Session> {
        let res = sqlx::query(
            r#"
            UPDATE sessions
            SET user_persona_name = ?1,
                user_persona = ?2,
                updated_at = ?3
            WHERE id = ?4
            "#,
        )
        .bind(user_persona_name)
        .bind(user_persona)
        .bind(updated_at)
        .bind(session_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(format!("session {session_id}")));
        }

        self.get_session(session_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("session {session_id}")))
    }

    pub async fn update_session_preview(
        &self,
        session_id: &str,
        preview: &str,
        unread_count: u32,
        updated_at: i64,
    ) -> CoreResult<()> {
        let res = sqlx::query(
            r#"
            UPDATE sessions
            SET last_message_preview = ?1,
                unread_count = ?2,
                updated_at = ?3
            WHERE id = ?4
            "#,
        )
        .bind(preview)
        .bind(unread_count as i64)
        .bind(updated_at)
        .bind(session_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(format!("session {session_id}")));
        }
        Ok(())
    }

    pub async fn list_messages(&self, session_id: &str) -> CoreResult<Vec<Message>> {
        let rows = sqlx::query(
            r#"
            SELECT id, session_id, role, branches_json, active_branch, created_at
            FROM messages
            WHERE session_id = ?1
            ORDER BY created_at ASC, id ASC
            "#,
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut messages = Vec::with_capacity(rows.len());
        for row in rows {
            let role_str: String = row.try_get("role").map_err(map_sqlx)?;
            let branches_json: String = row.try_get("branches_json").map_err(map_sqlx)?;
            let active_branch: i64 = row.try_get("active_branch").map_err(map_sqlx)?;
            let branches: Vec<MessageBranch> = serde_json::from_str(&branches_json)?;

            messages.push(Message {
                id: row.try_get("id").map_err(map_sqlx)?,
                session_id: row.try_get("session_id").map_err(map_sqlx)?,
                role: str_to_role(&role_str)?,
                branches,
                active_branch: active_branch.max(0) as usize,
                created_at: row.try_get("created_at").map_err(map_sqlx)?,
            });
        }
        Ok(messages)
    }

    pub async fn get_message(&self, message_id: &str) -> CoreResult<Option<Message>> {
        let row = sqlx::query(
            r#"
            SELECT id, session_id, role, branches_json, active_branch, created_at
            FROM messages
            WHERE id = ?1
            "#,
        )
        .bind(message_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        match row {
            Some(row) => {
                let role_str: String = row.try_get("role").map_err(map_sqlx)?;
                let branches_json: String = row.try_get("branches_json").map_err(map_sqlx)?;
                let active_branch: i64 = row.try_get("active_branch").map_err(map_sqlx)?;
                Ok(Some(Message {
                    id: row.try_get("id").map_err(map_sqlx)?,
                    session_id: row.try_get("session_id").map_err(map_sqlx)?,
                    role: str_to_role(&role_str)?,
                    branches: serde_json::from_str(&branches_json)?,
                    active_branch: active_branch.max(0) as usize,
                    created_at: row.try_get("created_at").map_err(map_sqlx)?,
                }))
            }
            None => Ok(None),
        }
    }

    pub async fn insert_message(&self, message: &Message) -> CoreResult<Message> {
        let branches_json = serde_json::to_string(&message.branches)?;
        sqlx::query(
            r#"
            INSERT INTO messages (id, session_id, role, branches_json, active_branch, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(id) DO UPDATE SET
                branches_json = excluded.branches_json,
                active_branch = excluded.active_branch
            "#,
        )
        .bind(&message.id)
        .bind(&message.session_id)
        .bind(role_to_str(message.role))
        .bind(&branches_json)
        .bind(message.active_branch as i64)
        .bind(message.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(message.clone())
    }

    pub async fn switch_message_branch(
        &self,
        message_id: &str,
        branch_index: usize,
    ) -> CoreResult<Message> {
        let mut msg = self
            .get_message(message_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("message {message_id}")))?;

        if branch_index >= msg.branches.len() {
            return Err(CoreError::InvalidInput(format!(
                "branch_index {branch_index} out of bounds (len={})",
                msg.branches.len()
            )));
        }

        msg.active_branch = branch_index;
        sqlx::query(
            r#"
            UPDATE messages
            SET active_branch = ?1
            WHERE id = ?2
            "#,
        )
        .bind(branch_index as i64)
        .bind(message_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(msg)
    }

    pub async fn attach_media_to_message(
        &self,
        message_id: &str,
        branch_index: Option<usize>,
        attachment: MediaAttachment,
    ) -> CoreResult<Message> {
        let mut msg = self
            .get_message(message_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("message {message_id}")))?;

        let idx = branch_index.unwrap_or(msg.active_branch);
        let branch = msg.branches.get_mut(idx).ok_or_else(|| {
            CoreError::InvalidInput(format!("branch_index {idx} out of bounds"))
        })?;
        branch.media_attachments.push(attachment);

        let branches_json = serde_json::to_string(&msg.branches)?;
        sqlx::query(
            r#"
            UPDATE messages
            SET branches_json = ?1
            WHERE id = ?2
            "#,
        )
        .bind(&branches_json)
        .bind(message_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(msg)
    }

    pub async fn edit_message_branch(
        &self,
        message_id: &str,
        branch_index: Option<usize>,
        new_content: &str,
    ) -> CoreResult<Message> {
        self.edit_message_branch_with_stickers(message_id, branch_index, new_content, |branch| {
            Ok(branch.sticker_descriptions.clone())
        })
        .await
    }

    pub async fn edit_message_branch_with_stickers(
        &self,
        message_id: &str,
        branch_index: Option<usize>,
        new_content: &str,
        descriptions: impl FnOnce(
            &MessageBranch,
        ) -> CoreResult<std::collections::BTreeMap<String, String>>,
    ) -> CoreResult<Message> {
        let msg = self
            .get_message(message_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("message {message_id}")))?;
        let idx = branch_index.unwrap_or(msg.active_branch);
        let branch = msg
            .branches
            .get(idx)
            .ok_or_else(|| CoreError::InvalidInput(format!("branch_index {idx} out of bounds")))?;
        let snapshots = descriptions(branch)?;
        // Update only the edited fields. Concurrent regeneration/attachment writes on other
        // branches must not be discarded; a changed edit target should be reloaded by the caller.
        let updated = sqlx::query(
            r#"UPDATE messages SET branches_json = json_set(branches_json, ?1, ?2, ?3, json(?4))
               WHERE id = ?5 AND json_extract(branches_json, ?6) = ?7
               AND json_extract(branches_json, ?1) = ?8 AND (?9 OR active_branch = ?10)"#,
        )
        .bind(format!("$[{idx}].content"))
        .bind(new_content)
        .bind(format!("$[{idx}].stickerDescriptions"))
        .bind(serde_json::to_string(&snapshots)?)
        .bind(message_id)
        .bind(format!("$[{idx}].id"))
        .bind(&branch.id)
        .bind(&branch.content)
        .bind(branch_index.is_some())
        .bind(idx as i64)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        if updated.rows_affected() == 0 {
            return Err(CoreError::InvalidInput("消息已更改，请刷新后重试".into()));
        }
        self.get_message(message_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("message {message_id}")))
    }

    pub async fn append_message_branch(
        &self,
        message_id: &str,
        branch: MessageBranch,
    ) -> CoreResult<Message> {
        let updated = sqlx::query(
            r#"UPDATE messages
               SET branches_json = json_insert(branches_json, '$[#]', json(?1)),
                   active_branch = json_array_length(branches_json)
               WHERE id = ?2"#,
        )
        .bind(serde_json::to_string(&branch)?)
        .bind(message_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        if updated.rows_affected() == 0 {
            return Err(CoreError::NotFound(format!("message {message_id}")));
        }
        self.get_message(message_id)
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("message {message_id}")))
    }

    pub async fn delete_message(&self, message_id: &str) -> CoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        sqlx::query("DELETE FROM media_assets WHERE message_id = ?1")
            .bind(message_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        sqlx::query("DELETE FROM messages WHERE id = ?1")
            .bind(message_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn delete_session(&self, session_id: &str) -> CoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        sqlx::query("DELETE FROM messages WHERE session_id = ?1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        sqlx::query("DELETE FROM media_assets WHERE session_id = ?1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        sqlx::query("DELETE FROM memories WHERE session_id = ?1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        sqlx::query("DELETE FROM sessions WHERE id = ?1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn delete_character(&self, character_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM characters WHERE id = ?1")
            .bind(character_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn delete_provider(&self, provider_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM providers WHERE id = ?1")
            .bind(provider_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn list_providers(&self) -> CoreResult<Vec<ProviderConfig>> {
        let rows = sqlx::query(
            r#"
            SELECT id, name, kind, base_url, model, models_json, rpm_limit, tpm_limit,
                   rpd_limit, model_rate_limits_json, safety_block_none, priority, enabled
            FROM providers
            ORDER BY priority ASC, name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut providers = Vec::with_capacity(rows.len());
        for row in rows {
            let kind_str: String = row.try_get("kind").map_err(map_sqlx)?;
            let model: String = row.try_get("model").map_err(map_sqlx)?;
            let models_json: String = row
                .try_get("models_json")
                .unwrap_or_else(|_| "[]".to_string());
            let mut models: Vec<String> = serde_json::from_str(&models_json)?;
            if models.is_empty() && !model.trim().is_empty() {
                models.push(model.clone());
            }
            let rpm: i64 = row.try_get("rpm_limit").map_err(map_sqlx)?;
            let tpm: i64 = row.try_get("tpm_limit").map_err(map_sqlx)?;
            let rpd: i64 = row.try_get("rpd_limit").unwrap_or(0);
            let limits_json: String = row
                .try_get("model_rate_limits_json")
                .unwrap_or_else(|_| "{}".to_string());
            let model_rate_limits: std::collections::BTreeMap<String, ModelRateLimitConfig> =
                serde_json::from_str(&limits_json).unwrap_or_default();
            let safety: i64 = row.try_get("safety_block_none").map_err(map_sqlx)?;
            let priority: i64 = row.try_get("priority").map_err(map_sqlx)?;
            let enabled: i64 = row.try_get("enabled").map_err(map_sqlx)?;

            providers.push(ProviderConfig {
                id: row.try_get("id").map_err(map_sqlx)?,
                name: row.try_get("name").map_err(map_sqlx)?,
                kind: str_to_provider_kind(&kind_str)?,
                base_url: row.try_get("base_url").map_err(map_sqlx)?,
                model,
                models,
                rpm_limit: rpm.max(0) as u32,
                tpm_limit: tpm.max(0) as u32,
                rpd_limit: rpd.max(0) as u32,
                model_rate_limits,
                safety_block_none: safety != 0,
                priority: priority.max(0) as u32,
                enabled: enabled != 0,
            });
        }
        Ok(providers)
    }

    pub async fn upsert_provider(&self, config: &ProviderConfig) -> CoreResult<ProviderConfig> {
        let normalized_models = normalize_models_list(&config.model, &config.models);
        let models_json = serde_json::to_string(&normalized_models)?;
        let limits_json = serde_json::to_string(&config.model_rate_limits)?;
        let mut stored = config.clone();
        stored.models = normalized_models;

        sqlx::query(
            r#"
            INSERT INTO providers (
                id, name, kind, base_url, model, models_json, rpm_limit, tpm_limit,
                rpd_limit, model_rate_limits_json, safety_block_none, priority, enabled
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                kind = excluded.kind,
                base_url = excluded.base_url,
                model = excluded.model,
                models_json = excluded.models_json,
                rpm_limit = excluded.rpm_limit,
                tpm_limit = excluded.tpm_limit,
                rpd_limit = excluded.rpd_limit,
                model_rate_limits_json = excluded.model_rate_limits_json,
                safety_block_none = excluded.safety_block_none,
                priority = excluded.priority,
                enabled = excluded.enabled
            "#,
        )
        .bind(&stored.id)
        .bind(&stored.name)
        .bind(provider_kind_to_str(stored.kind))
        .bind(&stored.base_url)
        .bind(&stored.model)
        .bind(&models_json)
        .bind(stored.rpm_limit as i64)
        .bind(stored.tpm_limit as i64)
        .bind(stored.rpd_limit as i64)
        .bind(&limits_json)
        .bind(if stored.safety_block_none { 1_i64 } else { 0_i64 })
        .bind(stored.priority as i64)
        .bind(if stored.enabled { 1_i64 } else { 0_i64 })
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(stored)
    }

    pub async fn upsert_media_asset(
        &self,
        id: &str,
        session_id: &str,
        message_id: &str,
        attachment: &MediaAttachment,
        created_at: i64,
    ) -> CoreResult<()> {
        sqlx::query(
            r#"
            INSERT INTO media_assets (
                id, session_id, message_id, kind, url_or_hash, prompt, status, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(id) DO UPDATE SET
                url_or_hash = excluded.url_or_hash,
                prompt = excluded.prompt,
                status = excluded.status
            "#,
        )
        .bind(id)
        .bind(session_id)
        .bind(message_id)
        .bind(media_kind_to_str(attachment.kind))
        .bind(&attachment.url_or_hash)
        .bind(&attachment.prompt)
        .bind(media_status_to_str(attachment.status))
        .bind(created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(())
    }

    pub async fn list_media_assets(
        &self,
        session_id: Option<&str>,
    ) -> CoreResult<Vec<MediaAttachment>> {
        let rows = match session_id {
            Some(sid) => {
                sqlx::query(
                    r#"
                    SELECT id, kind, url_or_hash, prompt, status
                    FROM media_assets
                    WHERE session_id = ?1
                    ORDER BY created_at DESC
                    "#,
                )
                .bind(sid)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx)?
            }
            None => {
                sqlx::query(
                    r#"
                    SELECT id, kind, url_or_hash, prompt, status
                    FROM media_assets
                    ORDER BY created_at DESC
                    "#,
                )
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx)?
            }
        };

        let mut assets = Vec::with_capacity(rows.len());
        for row in rows {
            let kind_str: String = row.try_get("kind").map_err(map_sqlx)?;
            let status_str: String = row.try_get("status").map_err(map_sqlx)?;
            assets.push(MediaAttachment {
                id: row.try_get("id").map_err(map_sqlx)?,
                kind: str_to_media_kind(&kind_str)?,
                url_or_hash: row.try_get("url_or_hash").map_err(map_sqlx)?,
                prompt: row.try_get("prompt").map_err(map_sqlx)?,
                status: str_to_media_status(&status_str)?,
            });
        }
        Ok(assets)
    }

    pub async fn list_media_providers(&self) -> CoreResult<Vec<MediaProviderConfig>> {
        let rows = sqlx::query(
            r#"
            SELECT id, name, kind, capability, base_url, model, models_json,
                   use_reference_image, priority, enabled
            FROM media_providers
            ORDER BY priority ASC, name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut providers = Vec::with_capacity(rows.len());
        for row in rows {
            let kind_str: String = row.try_get("kind").map_err(map_sqlx)?;
            let cap_str: String = row.try_get("capability").map_err(map_sqlx)?;
            let model: String = row.try_get("model").map_err(map_sqlx)?;
            let models_json: String = row
                .try_get("models_json")
                .unwrap_or_else(|_| "[]".to_string());
            let mut models: Vec<String> = serde_json::from_str(&models_json)?;
            if models.is_empty() && !model.trim().is_empty() {
                models.push(model.clone());
            }
            let use_ref: i64 = row.try_get("use_reference_image").map_err(map_sqlx)?;
            let priority: i64 = row.try_get("priority").map_err(map_sqlx)?;
            let enabled: i64 = row.try_get("enabled").map_err(map_sqlx)?;

            providers.push(MediaProviderConfig {
                id: row.try_get("id").map_err(map_sqlx)?,
                name: row.try_get("name").map_err(map_sqlx)?,
                kind: str_to_media_provider_kind(&kind_str)?,
                capability: str_to_media_capability(&cap_str)?,
                base_url: row.try_get("base_url").map_err(map_sqlx)?,
                model,
                models,
                use_reference_image: use_ref != 0,
                priority: priority.max(0) as u32,
                enabled: enabled != 0,
            });
        }
        Ok(providers)
    }

    pub async fn upsert_media_provider(
        &self,
        config: &MediaProviderConfig,
    ) -> CoreResult<MediaProviderConfig> {
        let normalized_models = normalize_models_list(&config.model, &config.models);
        let models_json = serde_json::to_string(&normalized_models)?;
        let mut stored = config.clone();
        stored.models = normalized_models;

        sqlx::query(
            r#"
            INSERT INTO media_providers (
                id, name, kind, capability, base_url, model, models_json,
                use_reference_image, priority, enabled
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                kind = excluded.kind,
                capability = excluded.capability,
                base_url = excluded.base_url,
                model = excluded.model,
                models_json = excluded.models_json,
                use_reference_image = excluded.use_reference_image,
                priority = excluded.priority,
                enabled = excluded.enabled
            "#,
        )
        .bind(&stored.id)
        .bind(&stored.name)
        .bind(media_provider_kind_to_str(stored.kind))
        .bind(media_capability_to_str(stored.capability))
        .bind(&stored.base_url)
        .bind(&stored.model)
        .bind(&models_json)
        .bind(if stored.use_reference_image { 1_i64 } else { 0_i64 })
        .bind(stored.priority as i64)
        .bind(if stored.enabled { 1_i64 } else { 0_i64 })
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(stored)
    }

    pub async fn delete_media_provider(&self, provider_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM media_providers WHERE id = ?1")
            .bind(provider_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn list_memories(
        &self,
        session_id: &str,
        tier: Option<MemoryTier>,
    ) -> CoreResult<Vec<MemoryEntry>> {
        let rows = match tier {
            Some(t) => {
                sqlx::query(
                    r#"
                    SELECT id, session_id, character_id, tier, title, keywords_json, content,
                           importance, pinned_core, source_start_ts, source_end_ts,
                           token_estimate, created_at, updated_at
                    FROM memories
                    WHERE session_id = ?1 AND tier = ?2
                    ORDER BY pinned_core DESC, updated_at DESC, created_at DESC, id ASC
                    "#,
                )
                .bind(session_id)
                .bind(memory_tier_to_str(t))
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx)?
            }
            None => {
                sqlx::query(
                    r#"
                    SELECT id, session_id, character_id, tier, title, keywords_json, content,
                           importance, pinned_core, source_start_ts, source_end_ts,
                           token_estimate, created_at, updated_at
                    FROM memories
                    WHERE session_id = ?1
                    ORDER BY pinned_core DESC, updated_at DESC, created_at DESC, id ASC
                    "#,
                )
                .bind(session_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx)?
            }
        };

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(row_to_memory_entry(row)?);
        }
        Ok(out)
    }

    pub async fn upsert_memory(&self, entry: &MemoryEntry) -> CoreResult<MemoryEntry> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        upsert_memory_tx(&mut tx, entry).await?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(entry.clone())
    }

    pub async fn upsert_memories_batch(
        &self,
        entries: &[MemoryEntry],
    ) -> CoreResult<Vec<MemoryEntry>> {
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        for entry in entries {
            upsert_memory_tx(&mut tx, entry).await?;
        }
        tx.commit().await.map_err(map_sqlx)?;
        Ok(entries.to_vec())
    }

    pub async fn delete_memory(&self, memory_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM memories WHERE id = ?1")
            .bind(memory_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn get_memory_budget_stats(&self, session_id: &str) -> CoreResult<MemoryBudgetStats> {
        let entries = self.list_memories(session_id, None).await?;
        Ok(compute_budget_stats(&entries))
    }

    /// Atomically replaces a session's memories while enforcing per-tier byte limits
    /// (`SHORT_TERM_MEMORY_MAX_BYTES` = 64 MiB, `LONG_TERM_MEMORY_MAX_BYTES` = 16 MiB).
    pub async fn replace_or_prune_session_memories(
        &self,
        session_id: &str,
        entries: &[MemoryEntry],
    ) -> CoreResult<MemoryBudgetStats> {
        if let Some(mismatched) = entries.iter().find(|e| e.session_id != session_id) {
            return Err(CoreError::InvalidInput(format!(
                "memory {} belongs to session {} rather than {}",
                mismatched.id, mismatched.session_id, session_id
            )));
        }

        let mut short_term = Vec::new();
        let mut long_term = Vec::new();
        for entry in entries {
            match entry.tier {
                MemoryTier::ShortTerm => short_term.push(entry.clone()),
                MemoryTier::LongTerm => long_term.push(entry.clone()),
            }
        }

        let kept_short = prune_tier_entries(short_term, SHORT_TERM_MEMORY_MAX_BYTES);
        let kept_long = prune_tier_entries(long_term, LONG_TERM_MEMORY_MAX_BYTES);

        let mut all_kept = Vec::with_capacity(kept_short.len() + kept_long.len());
        all_kept.extend(kept_short);
        all_kept.extend(kept_long);
        let stats = compute_budget_stats(&all_kept);

        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        sqlx::query("DELETE FROM memories WHERE session_id = ?1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        for entry in &all_kept {
            upsert_memory_tx(&mut tx, entry).await?;
        }
        tx.commit().await.map_err(map_sqlx)?;

        Ok(stats)
    }
}

fn normalize_models_list(primary: &str, models: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in models {
        let t = m.trim();
        if !t.is_empty() && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    let p = primary.trim();
    if !p.is_empty() && !out.iter().any(|x| x == p) {
        out.insert(0, p.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::{MediaKind, MediaStatus, TokenUsage};

    use super::*;

    #[tokio::test]
    async fn database_crud_and_branch_switch_roundtrip() {
        let db = Database::connect("sqlite::memory:").await.unwrap();

        let card = CharacterCard {
            id: "char-1".into(),
            name: "Luna".into(),
            avatar: "luna.png".into(),
            tagline: "Starlit Archivist".into(),
            system_prompt: "Stay in character.".into(),
            low_tier_prompt: "Always end calmly.".into(),
            first_message: "Welcome to the observatory.".into(),
            appearance_tags: vec!["silver hair".into(), "blue eyes".into()],
            reference_images: vec!["data:image/png;base64,ref1".into()],
            world_info_ids: vec!["wi-1".into()],
            user_persona_name: "Starlight Seeker".into(),
            user_persona: "A quiet researcher visiting Luna's observatory.".into(),
            created_at: 1000,
            updated_at: 1000,
        };
        db.upsert_character(&card).await.unwrap();
        let chars = db.list_characters().await.unwrap();
        assert_eq!(chars, vec![card.clone()]);

        let session = Session {
            id: "sess-1".into(),
            character_id: "char-1".into(),
            title: "Luna".into(),
            pinned: true,
            unread_count: 1,
            last_message_preview: "Welcome".into(),
            user_persona_name: "Starlight Seeker".into(),
            user_persona: "A quiet researcher visiting Luna's observatory.".into(),
            updated_at: 1001,
        };
        db.create_session(&session).await.unwrap();
        db.update_session_preview("sess-1", "Updated preview", 0, 1005)
            .await
            .unwrap();
        let sessions = db.list_sessions().await.unwrap();
        assert_eq!(sessions[0].last_message_preview, "Updated preview");
        assert_eq!(sessions[0].unread_count, 0);

        let msg = Message {
            id: "msg-1".into(),
            session_id: "sess-1".into(),
            role: MessageRole::Assistant,
            branches: vec![
                MessageBranch {
                    sticker_descriptions: Default::default(),
                    id: "b0".into(),
                    content: "Branch zero".into(),
                    media_attachments: vec![],
                    model_used: Some("gemini-2.5-pro".into()),
                    token_usage: Some(TokenUsage::new(10, 20)),
                    created_at: 1002,
                },
                MessageBranch {
                    sticker_descriptions: Default::default(),
                    id: "b1".into(),
                    content: "Branch one".into(),
                    media_attachments: vec![],
                    model_used: Some("deepseek-chat".into()),
                    token_usage: None,
                    created_at: 1003,
                },
            ],
            active_branch: 0,
            created_at: 1002,
        };
        db.insert_message(&msg).await.unwrap();
        let switched = db.switch_message_branch("msg-1", 1).await.unwrap();
        assert_eq!(switched.active_branch, 1);

        let listed = db.list_messages("sess-1").await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].active_branch, 1);

        let attachment = MediaAttachment {
            id: "att-1".into(),
            kind: MediaKind::Illustration,
            url_or_hash: "abc123".into(),
            prompt: "moonlit observatory".into(),
            status: MediaStatus::Ready,
        };
        db.upsert_media_asset("att-1", "sess-1", "msg-1", &attachment, 1006)
            .await
            .unwrap();
        let assets = db.list_media_assets(Some("sess-1")).await.unwrap();
        assert_eq!(assets, vec![attachment]);

        let mut model_rate_limits = std::collections::BTreeMap::new();
        model_rate_limits.insert(
            "gemini-2.5-flash".to_string(),
            ModelRateLimitConfig {
                rpm_limit: 15,
                tpm_limit: 250_000,
                rpd_limit: 1000,
            },
        );
        let provider = ProviderConfig {
            id: "prov-1".into(),
            name: "Gemini Primary".into(),
            kind: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com/v1beta".into(),
            model: "gemini-2.5-pro".into(),
            models: vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()],
            rpm_limit: 60,
            tpm_limit: 120_000,
            rpd_limit: 500,
            model_rate_limits,
            safety_block_none: true,
            priority: 1,
            enabled: true,
        };
        db.upsert_provider(&provider).await.unwrap();
        let providers = db.list_providers().await.unwrap();
        assert_eq!(providers, vec![provider]);
    }

    #[tokio::test]
    async fn world_books_keep_association_order_and_per_book_timestamps() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let alpha = WorldBook {
            id: "book-alpha".into(),
            title: "Alpha".into(),
            entries: vec![mellowlight_core_types::WorldBookEntry {
                id: "entry-alpha".into(),
                title: "Alpha Entry".into(),
                keys: vec!["alpha".into()],
                content: "Alpha content".into(),
                enabled: true,
                secondary_keys: None,
                use_regex: Some(false),
                priority: Some(1),
                case_sensitive: Some(false),
            }],
        };
        let beta = WorldBook {
            id: "book-beta".into(),
            title: "Beta".into(),
            entries: vec![],
        };
        let mut card = CharacterCard {
            id: "char-books".into(),
            name: "Book Keeper".into(),
            avatar: String::new(),
            tagline: String::new(),
            system_prompt: String::new(),
            low_tier_prompt: String::new(),
            first_message: String::new(),
            appearance_tags: vec![],
            reference_images: vec![],
            world_info_ids: vec![
                beta.id.clone(),
                alpha.id.clone(),
                beta.id.clone(),
                "missing".into(),
            ],
            user_persona_name: String::new(),
            user_persona: String::new(),
            created_at: 100,
            updated_at: 200,
        };

        db.upsert_character_with_world_books(&card, Some(&[alpha.clone(), beta.clone()]))
            .await
            .unwrap();
        let associated = db
            .get_world_books_by_ids(&card.world_info_ids)
            .await
            .unwrap();
        assert_eq!(
            associated.iter().map(|book| book.id.as_str()).collect::<Vec<_>>(),
            vec!["book-beta", "book-alpha"]
        );

        card.updated_at = 300;
        let updated_alpha = WorldBook {
            title: "Alpha Revised".into(),
            ..alpha.clone()
        };
        db.upsert_character_with_world_books(&card, Some(&[updated_alpha]))
            .await
            .unwrap();
        let records = db.list_world_book_records().await.unwrap();
        let alpha_record = records
            .iter()
            .find(|record| record.book.id == "book-alpha")
            .unwrap();
        let beta_record = records
            .iter()
            .find(|record| record.book.id == "book-beta")
            .unwrap();
        assert_eq!(alpha_record.updated_at, 300);
        assert_eq!(alpha_record.book.title, "Alpha Revised");
        assert_eq!(beta_record.updated_at, 200);

        let shared_card = CharacterCard {
            id: "char-shared".into(),
            world_info_ids: vec!["book-alpha".into()],
            created_at: 350,
            updated_at: 350,
            ..card.clone()
        };
        db.upsert_character(&shared_card).await.unwrap();
        assert_eq!(db.list_world_books().await.unwrap().len(), 2);

        card.updated_at = 400;
        card.world_info_ids.clear();
        db.upsert_character_with_world_books(&card, None)
            .await
            .unwrap();
        assert!(db
            .get_world_books_by_ids(&card.world_info_ids)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(db.list_world_books().await.unwrap().len(), 2);

        let old_card = CharacterCard {
            id: "char-legacy".into(),
            name: "Legacy".into(),
            avatar: String::new(),
            tagline: String::new(),
            system_prompt: String::new(),
            low_tier_prompt: String::new(),
            first_message: String::new(),
            appearance_tags: vec![],
            reference_images: vec![],
            world_info_ids: vec!["legacy-entry-id".into()],
            user_persona_name: String::new(),
            user_persona: String::new(),
            created_at: 1,
            updated_at: 2,
        };
        db.upsert_character(&old_card).await.unwrap();
        let loaded = db.get_character("char-legacy").await.unwrap().unwrap();
        assert_eq!(loaded.world_info_ids, vec!["legacy-entry-id"]);
        assert!(db
            .get_world_books_by_ids(&loaded.world_info_ids)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn edit_append_branch_and_deletes_work_cleanly() {
        let db = Database::connect("sqlite::memory:").await.unwrap();

        let card = CharacterCard {
            id: "c-del".into(),
            name: "Kuro".into(),
            avatar: "".into(),
            tagline: "Shadow".into(),
            system_prompt: "You are Kuro.".into(),
            low_tier_prompt: "".into(),
            first_message: "Hey.".into(),
            appearance_tags: vec![],
            reference_images: vec![],
            world_info_ids: vec![],
            user_persona_name: "".into(),
            user_persona: "".into(),
            created_at: 10,
            updated_at: 10,
        };
        db.upsert_character(&card).await.unwrap();

        let sess = Session {
            id: "s-del".into(),
            character_id: "c-del".into(),
            title: "Kuro".into(),
            pinned: false,
            unread_count: 0,
            last_message_preview: "Hey.".into(),
            user_persona_name: "".into(),
            user_persona: "".into(),
            updated_at: 20,
        };
        db.create_session(&sess).await.unwrap();

        let m1 = Message {
            id: "m-1".into(),
            session_id: "s-del".into(),
            role: MessageRole::Assistant,
            branches: vec![MessageBranch {
                sticker_descriptions: Default::default(),
                id: "b0".into(),
                content: "Initial text".into(),
                media_attachments: vec![],
                model_used: Some("demo".into()),
                token_usage: None,
                created_at: 30,
            }],
            active_branch: 0,
            created_at: 30,
        };
        let m2 = Message {
            id: "m-2".into(),
            session_id: "s-del".into(),
            role: MessageRole::User,
            branches: vec![MessageBranch {
                sticker_descriptions: Default::default(),
                id: "b2".into(),
                content: "To delete individually".into(),
                media_attachments: vec![],
                model_used: None,
                token_usage: None,
                created_at: 31,
            }],
            active_branch: 0,
            created_at: 31,
        };
        db.insert_message(&m1).await.unwrap();
        db.insert_message(&m2).await.unwrap();

        let edited = db
            .edit_message_branch("m-1", None, "Edited branch zero")
            .await
            .unwrap();
        assert_eq!(edited.branches[0].content, "Edited branch zero");

        let appended = db
            .append_message_branch(
                "m-1",
                MessageBranch {
                    sticker_descriptions: Default::default(),
                    id: "b1".into(),
                    content: "Regenerated branch one".into(),
                    media_attachments: vec![],
                    model_used: Some("gemini-2.5-pro".into()),
                    token_usage: None,
                    created_at: 32,
                },
            )
            .await
            .unwrap();
        assert_eq!(appended.branches.len(), 2);
        assert_eq!(appended.active_branch, 1);
        assert_eq!(appended.branches[1].content, "Regenerated branch one");

        db.delete_message("m-2").await.unwrap();
        assert!(db.get_message("m-2").await.unwrap().is_none());

        let attachment = MediaAttachment {
            id: "att-del".into(),
            kind: MediaKind::Illustration,
            url_or_hash: "mellowlight://demo.png".into(),
            prompt: "night".into(),
            status: MediaStatus::Ready,
        };
        db.upsert_media_asset("att-del", "s-del", "m-1", &attachment, 33)
            .await
            .unwrap();

        db.delete_session("s-del").await.unwrap();
        assert!(db.get_session("s-del").await.unwrap().is_none());
        assert!(db.list_messages("s-del").await.unwrap().is_empty());
        assert!(db.list_media_assets(Some("s-del")).await.unwrap().is_empty());

        db.delete_character("c-del").await.unwrap();
        assert!(db.get_character("c-del").await.unwrap().is_none());

        let prov = ProviderConfig {
            id: "p-del".into(),
            name: "Temp".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "https://example.invalid/v1".into(),
            model: "gpt-4o".into(),
            models: vec![],
            rpm_limit: 60,
            tpm_limit: 60_000,
            rpd_limit: 0,
            model_rate_limits: Default::default(),
            safety_block_none: false,
            priority: 1,
            enabled: true,
        };
        db.upsert_provider(&prov).await.unwrap();
        db.delete_provider("p-del").await.unwrap();
        assert!(db.list_providers().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn reference_images_and_media_providers_crud_roundtrip() {
        let db = Database::connect("sqlite::memory:").await.unwrap();

        let card = CharacterCard {
            id: "c-ref".into(),
            name: "Bailu".into(),
            avatar: "data:image/png;base64,avatar".into(),
            tagline: "Tea Master".into(),
            system_prompt: "Stay calm.".into(),
            low_tier_prompt: "".into(),
            first_message: "Tea?".into(),
            appearance_tags: vec!["silver hair".into()],
            reference_images: vec![
                "data:image/png;base64,refA".into(),
                "data:image/png;base64,refB".into(),
            ],
            world_info_ids: vec![],
            user_persona_name: "".into(),
            user_persona: "".into(),
            created_at: 1,
            updated_at: 2,
        };
        db.upsert_character(&card).await.unwrap();
        let fetched = db.get_character("c-ref").await.unwrap().unwrap();
        assert_eq!(fetched.reference_images.len(), 2);
        assert_eq!(fetched.reference_images[0], "data:image/png;base64,refA");

        let mp1 = MediaProviderConfig {
            id: "media-flux".into(),
            name: "Flux 1.1 Pro".into(),
            kind: MediaProviderKind::CloudImage,
            capability: MediaCapability::ImageOnly,
            base_url: "https://api.flux-cloud.example/v1/images".into(),
            model: "flux-1.1-pro".into(),
            models: vec!["flux-1.1-pro".into(), "flux-dev".into()],
            use_reference_image: true,
            priority: 2,
            enabled: true,
        };
        let mp2 = MediaProviderConfig {
            id: "media-kling".into(),
            name: "Kling / Veo".into(),
            kind: MediaProviderKind::CloudVideo,
            capability: MediaCapability::ImageAndVideo,
            base_url: "https://api.kling-video.example/v1".into(),
            model: "kling-v1.6".into(),
            models: vec![],
            use_reference_image: false,
            priority: 1,
            enabled: true,
        };
        db.upsert_media_provider(&mp1).await.unwrap();
        db.upsert_media_provider(&mp2).await.unwrap();

        let listed = db.list_media_providers().await.unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "media-kling");
        assert!(!listed[0].use_reference_image);
        assert_eq!(listed[0].models, vec!["kling-v1.6"]);
        assert_eq!(listed[1].id, "media-flux");
        assert!(listed[1].use_reference_image);
        assert_eq!(listed[1].models, vec!["flux-1.1-pro", "flux-dev"]);

        db.delete_media_provider("media-kling").await.unwrap();
        let remaining = db.list_media_providers().await.unwrap();
        assert_eq!(remaining, vec![mp1]);
    }

    fn make_memory(
        id: &str,
        session_id: &str,
        tier: MemoryTier,
        importance: u8,
        pinned_core: bool,
        updated_at: i64,
        content: String,
    ) -> MemoryEntry {
        MemoryEntry {
            id: id.into(),
            session_id: session_id.into(),
            character_id: "char-1".into(),
            tier,
            title: format!("Title {id}"),
            keywords: vec!["k1".into(), "k2".into()],
            content,
            importance,
            pinned_core,
            source_start_ts: updated_at - 100,
            source_end_ts: updated_at,
            token_estimate: 64,
            created_at: updated_at,
            updated_at,
        }
    }

    #[tokio::test]
    async fn memories_crud_batch_and_session_delete_roundtrip() {
        let db = Database::connect("sqlite::memory:").await.unwrap();

        let m_short = make_memory(
            "mem-s1",
            "sess-mem",
            MemoryTier::ShortTerm,
            60,
            false,
            1000,
            "在微光咖啡馆喝肉桂拿铁。".into(),
        );
        let m_long = make_memory(
            "mem-l1",
            "sess-mem",
            MemoryTier::LongTerm,
            92,
            true,
            2000,
            "核心设定：璃音右腕有星辰手链。".into(),
        );

        db.upsert_memory(&m_short).await.unwrap();
        db.upsert_memories_batch(&[m_long.clone()]).await.unwrap();

        let all = db.list_memories("sess-mem", None).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "mem-l1");
        assert!(all[0].pinned_core);

        let short_only = db
            .list_memories("sess-mem", Some(MemoryTier::ShortTerm))
            .await
            .unwrap();
        assert_eq!(short_only, vec![m_short.clone()]);

        let long_only = db
            .list_memories("sess-mem", Some(MemoryTier::LongTerm))
            .await
            .unwrap();
        assert_eq!(long_only, vec![m_long.clone()]);

        // Upsert update preserves created_at while updating content and tier stats.
        let mut updated_short = m_short.clone();
        updated_short.content = "在微光咖啡馆聊到深夜雨停。".into();
        updated_short.updated_at = 3000;
        db.upsert_memory(&updated_short).await.unwrap();

        let stats = db.get_memory_budget_stats("sess-mem").await.unwrap();
        assert_eq!(stats.short_term_count, 1);
        assert_eq!(stats.short_term_bytes, memory_entry_bytes(&updated_short));
        assert_eq!(stats.short_term_max_bytes, SHORT_TERM_MEMORY_MAX_BYTES);
        assert_eq!(stats.long_term_count, 1);
        assert_eq!(stats.long_term_bytes, memory_entry_bytes(&m_long));
        assert_eq!(stats.long_term_max_bytes, LONG_TERM_MEMORY_MAX_BYTES);

        db.delete_memory("mem-s1").await.unwrap();
        assert!(db
            .list_memories("sess-mem", Some(MemoryTier::ShortTerm))
            .await
            .unwrap()
            .is_empty());

        db.delete_session("sess-mem").await.unwrap();
        assert!(db.list_memories("sess-mem", None).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn replace_or_prune_session_memories_enforces_64m_and_16m_budgets() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let sess = "sess-prune";

        // 5 x 16 MiB = 80 MiB ShortTerm (> 64 MiB): 1 lowest-priority entry must be pruned.
        let chunk_16m = "a".repeat(16 * 1024 * 1024 - 128);
        let s_low = make_memory("s-low", sess, MemoryTier::ShortTerm, 20, false, 100, chunk_16m.clone());
        let s_old = make_memory("s-old", sess, MemoryTier::ShortTerm, 50, false, 200, chunk_16m.clone());
        let s_new = make_memory("s-new", sess, MemoryTier::ShortTerm, 50, false, 300, chunk_16m.clone());
        let s_high = make_memory("s-high", sess, MemoryTier::ShortTerm, 90, false, 150, chunk_16m.clone());
        let s_pin = make_memory("s-pin", sess, MemoryTier::ShortTerm, 10, true, 50, chunk_16m.clone());

        // 3 x 8 MiB = 24 MiB LongTerm (> 16 MiB): 1 lowest-priority entry must be pruned.
        let chunk_8m = "b".repeat(8 * 1024 * 1024 - 128);
        let l_drop = make_memory("l-drop", sess, MemoryTier::LongTerm, 40, false, 500, chunk_8m.clone());
        let l_keep = make_memory("l-keep", sess, MemoryTier::LongTerm, 85, false, 400, chunk_8m.clone());
        let l_pin = make_memory("l-pin", sess, MemoryTier::LongTerm, 30, true, 100, chunk_8m);

        let stats = db
            .replace_or_prune_session_memories(
                sess,
                &[s_low, s_old, s_new, s_high, s_pin, l_drop, l_keep, l_pin],
            )
            .await
            .unwrap();

        assert_eq!(stats.short_term_count, 4);
        assert!(stats.short_term_bytes <= SHORT_TERM_MEMORY_MAX_BYTES);
        assert_eq!(stats.long_term_count, 2);
        assert!(stats.long_term_bytes <= LONG_TERM_MEMORY_MAX_BYTES);

        let short_ids: Vec<String> = db
            .list_memories(sess, Some(MemoryTier::ShortTerm))
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert!(!short_ids.contains(&"s-low".to_string()));
        assert!(short_ids.contains(&"s-pin".to_string()));
        assert!(short_ids.contains(&"s-high".to_string()));

        let long_ids: Vec<String> = db
            .list_memories(sess, Some(MemoryTier::LongTerm))
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(long_ids.len(), 2);
        assert!(!long_ids.contains(&"l-drop".to_string()));
        assert!(long_ids.contains(&"l-pin".to_string()));
        assert!(long_ids.contains(&"l-keep".to_string()));

        let db_stats = db.get_memory_budget_stats(sess).await.unwrap();
        assert_eq!(db_stats, stats);
    }

    #[tokio::test]
    async fn file_backed_sqlite_pragmas_and_spaced_path_work() {
        let dir = std::env::temp_dir().join(format!(
            "mellowlight sqlite test {}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("mellowlight.db");
        let db_url = format!("sqlite:{}", db_path.to_string_lossy().replace('\\', "/"));

        {
            let db = Database::connect(&db_url).await.unwrap();
            let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(db.pool())
                .await
                .unwrap();
            assert_eq!(journal.to_lowercase(), "wal");

            let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
                .fetch_one(db.pool())
                .await
                .unwrap();
            assert_eq!(fk, 1);

            let sync_mode: i64 = sqlx::query_scalar("PRAGMA synchronous")
                .fetch_one(db.pool())
                .await
                .unwrap();
            assert_eq!(sync_mode, 1); // NORMAL

            let busy_ms: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
                .fetch_one(db.pool())
                .await
                .unwrap();
            assert_eq!(busy_ms, 5000);

            let mem = make_memory(
                "mem-file",
                "sess-file",
                MemoryTier::LongTerm,
                95,
                true,
                1234,
                "跨重启持久化测试".into(),
            );
            db.upsert_memory(&mem).await.unwrap();
        }

        {
            let reopened = Database::connect(&db_url).await.unwrap();
            let loaded = reopened.list_memories("sess-file", None).await.unwrap();
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].content, "跨重启持久化测试");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
