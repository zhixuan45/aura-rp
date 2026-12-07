use std::collections::HashSet;

use mellowlight_core_types::{
    CacheActivityMode, ChatMessage, ChatRequest, CoreError, CoreResult, LONG_TERM_MEMORY_MAX_BYTES,
    MemoryBudgetStats, MemoryEntry, MemoryTier, Message, MessageRole, SHORT_TERM_MEMORY_MAX_BYTES,
};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

pub const PROMOTION_IMPORTANCE_THRESHOLD: u8 = 70;
pub const PINNED_CORE_IMPORTANCE_THRESHOLD: u8 = 90;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DistillCandidate {
    pub title: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub content: String,
    pub importance: u8,
    #[serde(default)]
    pub pinned_core: bool,
}

pub fn memory_entry_bytes(entry: &MemoryEntry) -> usize {
    entry.title.len()
        + entry.content.len()
        + entry.keywords.iter().map(|k| k.len()).sum::<usize>()
}

pub fn compute_memory_budget_stats(memories: &[MemoryEntry]) -> MemoryBudgetStats {
    let mut stats = MemoryBudgetStats {
        short_term_count: 0,
        short_term_bytes: 0,
        short_term_max_bytes: SHORT_TERM_MEMORY_MAX_BYTES,
        long_term_count: 0,
        long_term_bytes: 0,
        long_term_max_bytes: LONG_TERM_MEMORY_MAX_BYTES,
    };

    for entry in memories {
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

pub fn estimate_tokens(text: &str) -> u32 {
    if text.trim().is_empty() {
        return 0;
    }
    let mut non_ascii = 0usize;
    let mut ascii = 0usize;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            non_ascii += 1;
        }
    }
    (non_ascii + ascii.div_ceil(4)).max(1) as u32
}

pub fn build_short_term_distill_prompt(
    session_id: &str,
    character_name: &str,
    messages: &[Message],
) -> ChatRequest {
    let system_prompt = r#"你是一名角色扮演会话记忆提炼器（Memory Distiller）。
请将以下旧对话片段压缩为 1~3 条简洁、客观、可长期检索的短期记忆快照。
只输出严格合法的 JSON 对象（不要输出额外说明，也不要输出 <think> 思考块）：
{
  "memories": [
    {
      "title": "不超过16字的事件标题",
      "keywords": ["关键词1", "关键词2", "地点或人物"],
      "content": "客观精炼的事实/约定/关系进展摘要（1~3句话）",
      "importance": 0到100之间的整数,
      "pinnedCore": false
    }
  ]
}
评分标准：日常寒暄 20~45；一般剧情推进 50~69；关键设定、承诺约定、秘密揭示、关系转折 >= 70；不可遗忘的核心身份/誓言 >= 90 且 pinnedCore=true。"#
        .to_string();

    let mut lines = Vec::new();
    for msg in messages {
        let content = active_message_content(msg);
        if content.trim().is_empty() {
            continue;
        }
        let speaker = match msg.role {
            MessageRole::User => "User",
            MessageRole::Assistant => character_name,
            MessageRole::System => "System",
        };
        lines.push(format!("[{speaker}] {}", content.trim()));
    }

    let user_content = format!(
        "会话 ID：{session_id}\n角色：{character_name}\n待提炼对话片段：\n{}",
        lines.join("\n")
    );

    ChatRequest {
        session_id: format!("memory-distill-{session_id}"),
        system_prompt,
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: user_content,
        }],
        temperature: Some(0.2),
        max_tokens: Some(1024),
        cache_mode: CacheActivityMode::Cold,
    }
}

fn deserialize_keywords<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrVec {
        Vec(Vec<String>),
        Str(String),
        Null,
    }

    match StringOrVec::deserialize(deserializer)? {
        StringOrVec::Vec(items) => Ok(dedupe_keywords(items)),
        StringOrVec::Str(s) => Ok(dedupe_keywords(
            s.split([',', '，', '、', ';', '；', '\n'])
                .map(ToString::to_string),
        )),
        StringOrVec::Null => Ok(Vec::new()),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDistillItem {
    #[serde(default)]
    title: String,
    #[serde(default, deserialize_with = "deserialize_keywords")]
    keywords: Vec<String>,
    #[serde(default)]
    content: String,
    #[serde(default = "default_importance")]
    importance: u16,
    #[serde(default, alias = "pinned_core")]
    pinned_core: bool,
}

fn default_importance() -> u16 {
    50
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawDistillEnvelope {
    Wrapper { memories: Vec<RawDistillItem> },
    List(Vec<RawDistillItem>),
    Single(RawDistillItem),
}

pub fn parse_distill_result(
    raw: &str,
    session_id: &str,
    character_id: &str,
    source_start_ts: i64,
    source_end_ts: i64,
    now_ts: i64,
) -> CoreResult<Vec<MemoryEntry>> {
    let stripped = strip_think_blocks(raw);
    let json_slice = extract_json_payload(&stripped).ok_or_else(|| {
        CoreError::Serialization("未在记忆提炼响应中找到有效的 JSON 内容".into())
    })?;

    let envelope: RawDistillEnvelope = serde_json::from_str(json_slice)?;
    let items = match envelope {
        RawDistillEnvelope::Wrapper { memories } => memories,
        RawDistillEnvelope::List(items) => items,
        RawDistillEnvelope::Single(item) => vec![item],
    };

    let mut out = Vec::new();
    for item in items {
        let content = item.content.trim().to_string();
        if content.is_empty() {
            continue;
        }
        let title = if item.title.trim().is_empty() {
            truncate_chars(&content, 20)
        } else {
            item.title.trim().to_string()
        };
        let importance = item.importance.min(100) as u8;
        let keywords = if item.keywords.is_empty() {
            extract_fallback_keywords(&format!("{title} {content}"))
        } else {
            item.keywords
        };
        let token_estimate = estimate_tokens(&format!("{title}\n{content}"));
        out.push(MemoryEntry {
            id: format!("mem-{}", Uuid::new_v4()),
            session_id: session_id.to_string(),
            character_id: character_id.to_string(),
            tier: MemoryTier::ShortTerm,
            title,
            keywords,
            content,
            importance,
            pinned_core: item.pinned_core,
            source_start_ts,
            source_end_ts,
            token_estimate,
            created_at: now_ts,
            updated_at: now_ts,
        });
    }

    if out.is_empty() {
        return Err(CoreError::Serialization(
            "记忆提炼 JSON 中没有有效条目".into(),
        ));
    }

    Ok(out)
}

pub fn distill_messages_fallback(
    session_id: &str,
    character_id: &str,
    character_name: &str,
    messages: &[Message],
    now_ts: i64,
) -> Option<MemoryEntry> {
    let mut lines = Vec::new();
    let mut source_start_ts: Option<i64> = None;
    let mut source_end_ts: Option<i64> = None;

    for msg in messages {
        let content = active_message_content(msg);
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        source_start_ts = Some(
            source_start_ts
                .map(|prev| prev.min(msg.created_at))
                .unwrap_or(msg.created_at),
        );
        source_end_ts = Some(
            source_end_ts
                .map(|prev| prev.max(msg.created_at))
                .unwrap_or(msg.created_at),
        );

        let speaker = match msg.role {
            MessageRole::User => "User",
            MessageRole::Assistant => character_name,
            MessageRole::System => "System",
        };
        lines.push(format!("{speaker}: {}", truncate_chars(trimmed, 140)));
    }

    if lines.is_empty() {
        return None;
    }

    let joined = lines.join(" | ");
    let content = truncate_chars(&joined, 900);
    let first_line = lines.first().map(String::as_str).unwrap_or("");
    let title = format!("剧情片段: {}", truncate_chars(first_line, 18));
    let keywords = extract_fallback_keywords(&content);
    let importance = score_text_key_fact_importance(&content, 45);
    let pinned_core = importance >= PINNED_CORE_IMPORTANCE_THRESHOLD;
    let token_estimate = estimate_tokens(&format!("{title}\n{content}"));

    Some(MemoryEntry {
        id: format!("mem-{}", Uuid::new_v4()),
        session_id: session_id.to_string(),
        character_id: character_id.to_string(),
        tier: MemoryTier::ShortTerm,
        title,
        keywords,
        content,
        importance,
        pinned_core,
        source_start_ts: source_start_ts.unwrap_or(now_ts),
        source_end_ts: source_end_ts.unwrap_or(now_ts),
        token_estimate,
        created_at: now_ts,
        updated_at: now_ts,
    })
}

pub fn promote_and_prune_memories(entries: Vec<MemoryEntry>) -> Vec<MemoryEntry> {
    promote_and_prune_memories_with_limits(
        entries,
        SHORT_TERM_MEMORY_MAX_BYTES,
        LONG_TERM_MEMORY_MAX_BYTES,
    )
}

pub fn promote_and_prune_memories_with_limits(
    entries: Vec<MemoryEntry>,
    short_term_max_bytes: usize,
    long_term_max_bytes: usize,
) -> Vec<MemoryEntry> {
    // 1. Self-filtering promotion: ShortTerm -> LongTerm when importance >= 70, pinned_core, or key facts match.
    let promoted: Vec<MemoryEntry> = entries
        .into_iter()
        .filter(|e| !e.content.trim().is_empty())
        .map(|mut entry| {
            let fact_score = score_entry_key_fact_importance(&entry);
            if entry.tier == MemoryTier::ShortTerm
                && (entry.pinned_core
                    || entry.importance >= PROMOTION_IMPORTANCE_THRESHOLD
                    || fact_score >= PROMOTION_IMPORTANCE_THRESHOLD)
            {
                entry.tier = MemoryTier::LongTerm;
                entry.importance = entry
                    .importance
                    .max(fact_score)
                    .max(PROMOTION_IMPORTANCE_THRESHOLD);
            }
            if entry.token_estimate == 0 {
                entry.token_estimate = estimate_tokens(&format!("{}\n{}", entry.title, entry.content));
            }
            entry
        })
        .collect();

    // 2. Deduplicate across tiers (prefer LongTerm over ShortTerm, merge keywords/metadata).
    let mut deduped: Vec<MemoryEntry> = Vec::with_capacity(promoted.len());
    for candidate in promoted {
        if let Some(existing) = deduped
            .iter_mut()
            .find(|e| e.session_id == candidate.session_id && is_duplicate_memory(e, &candidate))
        {
            merge_memory_into(existing, candidate);
        } else {
            deduped.push(candidate);
        }
    }

    // 3. Enforce per-tier byte budgets while preserving `pinned_core`.
    let mut short_term = Vec::new();
    let mut long_term = Vec::new();
    for entry in deduped {
        match entry.tier {
            MemoryTier::ShortTerm => short_term.push(entry),
            MemoryTier::LongTerm => long_term.push(entry),
        }
    }

    prune_tier_to_budget(&mut short_term, short_term_max_bytes);
    prune_tier_to_budget(&mut long_term, long_term_max_bytes);

    // Deterministic output ordering: LongTerm (pinned_core first, oldest created_at first), then ShortTerm (chronological).
    long_term.sort_by(|a, b| {
        b.pinned_core
            .cmp(&a.pinned_core)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    short_term.sort_by(|a, b| {
        a.source_start_ts
            .cmp(&b.source_start_ts)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });

    long_term.extend(short_term);
    long_term
}

pub struct MemoryRetriever;

impl MemoryRetriever {
    pub fn retrieve<'a>(
        memories: &'a [MemoryEntry],
        query: &str,
        top_k: usize,
        max_tokens: u32,
    ) -> Vec<&'a MemoryEntry> {
        let max_chars = (max_tokens as usize).saturating_mul(4);
        Self::retrieve_within_budget(memories, query, top_k, max_tokens, max_chars)
    }

    pub fn retrieve_within_budget<'a>(
        memories: &'a [MemoryEntry],
        query: &str,
        top_k: usize,
        max_tokens: u32,
        max_chars: usize,
    ) -> Vec<&'a MemoryEntry> {
        if top_k == 0 || max_tokens == 0 || max_chars == 0 || memories.is_empty() {
            return Vec::new();
        }

        let query_trimmed = query.trim();
        let query_lower = query_trimmed.to_lowercase();
        let query_tokens = tokenize_for_matching(query_trimmed);

        let mut scored: Vec<(f32, &'a MemoryEntry)> = Vec::new();

        for entry in memories {
            if entry.content.trim().is_empty() {
                continue;
            }

            if query_trimmed.is_empty() {
                let base = entry.importance as f32;
                scored.push((base, entry));
                continue;
            }

            let mut keyword_hits = 0usize;
            for kw in &entry.keywords {
                let kw_trimmed = kw.trim();
                if !kw_trimmed.is_empty() && query_lower.contains(&kw_trimmed.to_lowercase()) {
                    keyword_hits += 1;
                }
            }

            let title_trimmed = entry.title.trim();
            let title_hit = !title_trimmed.is_empty()
                && query_lower.contains(&title_trimmed.to_lowercase());

            let entry_tokens = tokenize_for_matching(&format!(
                "{} {} {}",
                entry.title,
                entry.keywords.join(" "),
                entry.content
            ));
            let overlap = count_token_overlap(&query_tokens, &entry_tokens);

            if keyword_hits == 0 && !title_hit && overlap == 0 {
                continue;
            }

            let overlap_ratio = if query_tokens.is_empty() {
                0.0
            } else {
                overlap as f32 / query_tokens.len() as f32
            };

            let mut score = (keyword_hits.min(4) as f32) * 35.0
                + if title_hit { 20.0 } else { 0.0 }
                + overlap_ratio * 45.0
                + (overlap.min(6) as f32) * 5.0
                + (entry.importance as f32) * 0.25;

            if entry.tier == MemoryTier::LongTerm {
                score += 4.0;
            }

            scored.push((score, entry));
        }

        scored.sort_by(|(sa, a), (sb, b)| {
            sb.total_cmp(sa)
                .then_with(|| b.importance.cmp(&a.importance))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut selected = Vec::new();
        let mut used_tokens: u32 = 0;
        let mut used_chars: usize = 0;

        for (_, entry) in scored {
            if selected.len() >= top_k {
                break;
            }
            let entry_tokens = if entry.token_estimate > 0 {
                entry.token_estimate
            } else {
                estimate_tokens(&format!("{}\n{}", entry.title, entry.content))
            };
            let entry_chars = entry.title.chars().count() + entry.content.chars().count() + 8;

            if used_tokens.saturating_add(entry_tokens) > max_tokens
                || used_chars.saturating_add(entry_chars) > max_chars
            {
                continue;
            }

            used_tokens = used_tokens.saturating_add(entry_tokens);
            used_chars = used_chars.saturating_add(entry_chars);
            selected.push(entry);
        }

        selected
    }
}

fn active_message_content(msg: &Message) -> String {
    msg.branches
        .get(msg.active_branch)
        .or_else(|| msg.branches.first())
        .map(|b| crate::inline_stickers::model_message_content(b).into_owned())
        .unwrap_or_default()
}

fn strip_think_blocks(raw: &str) -> String {
    let re = Regex::new(r"(?is)<(?:think|thought)>[\s\S]*?</(?:think|thought)>").ok();
    match re {
        Some(pattern) => pattern.replace_all(raw, "").into_owned(),
        None => raw.to_string(),
    }
}

fn extract_json_payload(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let unfenced = if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim_end_matches("```").trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim_end_matches("```").trim()
    } else {
        trimmed
    };

    let bytes = unfenced.as_bytes();
    let mut start_idx: Option<usize> = None;
    let mut open_char: u8 = b'{';
    let mut close_char: u8 = b'}';
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }

        match b {
            b'"' if start_idx.is_some() => in_string = true,
            b'{' | b'[' if start_idx.is_none() => {
                start_idx = Some(idx);
                open_char = b;
                close_char = if b == b'{' { b'}' } else { b']' };
                depth = 1;
            }
            c if start_idx.is_some() && c == open_char => {
                depth += 1;
            }
            c if start_idx.is_some() && c == close_char => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return start_idx.map(|s| &unfenced[s..=idx]);
                }
            }
            _ => {}
        }
    }

    None
}

fn dedupe_keywords<I>(iter: I) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut out = Vec::new();
    for raw in iter {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_string());
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}

fn extract_fallback_keywords(text: &str) -> Vec<String> {
    let mut keywords = Vec::new();
    let mut ascii_buf = String::new();
    let mut cjk_buf = String::new();

    let flush_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.len() >= 3 && !is_stopword(buf) && !out.iter().any(|k| k.eq_ignore_ascii_case(buf))
        {
            out.push(buf.clone());
        }
        buf.clear();
    };
    let flush_cjk = |buf: &mut String, out: &mut Vec<String>| {
        let char_len = buf.chars().count();
        if char_len >= 2 {
            let chunk: String = buf.chars().take(6).collect();
            if !out.iter().any(|k| k == &chunk) {
                out.push(chunk);
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            flush_cjk(&mut cjk_buf, &mut keywords);
            ascii_buf.push(ch);
        } else if !ch.is_ascii() && ch.is_alphanumeric() {
            flush_ascii(&mut ascii_buf, &mut keywords);
            cjk_buf.push(ch);
        } else {
            flush_ascii(&mut ascii_buf, &mut keywords);
            flush_cjk(&mut cjk_buf, &mut keywords);
        }
        if keywords.len() >= 8 {
            break;
        }
    }
    if keywords.len() < 8 {
        flush_ascii(&mut ascii_buf, &mut keywords);
        flush_cjk(&mut cjk_buf, &mut keywords);
    }
    keywords.truncate(8);
    keywords
}

fn is_stopword(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "user" | "assistant" | "system" | "the" | "and" | "that" | "this" | "with" | "from"
    )
}

fn score_entry_key_fact_importance(entry: &MemoryEntry) -> u8 {
    let combined = format!(
        "{} {} {}",
        entry.title,
        entry.keywords.join(" "),
        entry.content
    );
    score_text_key_fact_importance(&combined, entry.importance)
}

fn score_text_key_fact_importance(text: &str, base_importance: u8) -> u8 {
    let lower = text.to_lowercase();
    let cues = [
        "约定",
        "承诺",
        "发誓",
        "誓言",
        "秘密",
        "身份",
        "真名",
        "生日",
        "记住",
        "永远",
        "禁忌",
        "契约",
        "故乡",
        "家人",
        "喜欢",
        "讨厌",
        "害怕",
        "promise",
        "secret",
        "identity",
        "birthday",
        "oath",
        "remember",
        "core",
    ];
    let hits = cues.iter().filter(|cue| lower.contains(**cue)).count();
    if hits == 0 {
        base_importance.min(100)
    } else {
        let boosted = (58 + hits * 14).min(98) as u8;
        base_importance.max(boosted).min(100)
    }
}

fn normalize_for_dedup(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn is_duplicate_memory(a: &MemoryEntry, b: &MemoryEntry) -> bool {
    if a.id == b.id {
        return true;
    }
    let norm_a = normalize_for_dedup(&a.content);
    let norm_b = normalize_for_dedup(&b.content);
    if !norm_a.is_empty() && norm_a == norm_b {
        return true;
    }

    let tokens_a = tokenize_for_matching(&format!("{} {}", a.title, a.content));
    let tokens_b = tokenize_for_matching(&format!("{} {}", b.title, b.content));
    if tokens_a.is_empty() || tokens_b.is_empty() {
        return false;
    }
    let overlap = count_token_overlap(&tokens_a, &tokens_b);
    let union = tokens_a.len() + tokens_b.len() - overlap;
    union > 0 && (overlap as f32 / union as f32) >= 0.85
}

fn merge_memory_into(existing: &mut MemoryEntry, incoming: MemoryEntry) {
    if incoming.tier == MemoryTier::LongTerm {
        existing.tier = MemoryTier::LongTerm;
    }
    existing.pinned_core |= incoming.pinned_core;
    existing.importance = existing.importance.max(incoming.importance);
    existing.source_start_ts = existing.source_start_ts.min(incoming.source_start_ts);
    existing.source_end_ts = existing.source_end_ts.max(incoming.source_end_ts);
    existing.created_at = existing.created_at.min(incoming.created_at);

    if incoming.updated_at >= existing.updated_at && incoming.content.len() >= existing.content.len()
    {
        existing.title = incoming.title;
        existing.content = incoming.content;
    }
    existing.updated_at = existing.updated_at.max(incoming.updated_at);

    let mut combined_keywords = std::mem::take(&mut existing.keywords);
    combined_keywords.extend(incoming.keywords);
    existing.keywords = dedupe_keywords(combined_keywords);
    existing.token_estimate = estimate_tokens(&format!("{}\n{}", existing.title, existing.content));
}

fn prune_tier_to_budget(entries: &mut Vec<MemoryEntry>, max_bytes: usize) {
    let mut total_bytes: usize = entries.iter().map(memory_entry_bytes).sum();
    if total_bytes <= max_bytes {
        return;
    }

    // Evict non-pinned entries first: lowest importance, then oldest updated_at/source_end_ts.
    let mut evictable_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.pinned_core)
        .map(|(idx, _)| idx)
        .collect();

    evictable_indices.sort_by(|&ia, &ib| {
        let a = &entries[ia];
        let b = &entries[ib];
        a.importance
            .cmp(&b.importance)
            .then_with(|| a.updated_at.cmp(&b.updated_at))
            .then_with(|| a.source_end_ts.cmp(&b.source_end_ts))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut drop_set = HashSet::new();
    for idx in evictable_indices {
        if total_bytes <= max_bytes {
            break;
        }
        total_bytes = total_bytes.saturating_sub(memory_entry_bytes(&entries[idx]));
        drop_set.insert(idx);
    }

    if !drop_set.is_empty() {
        let mut kept = Vec::with_capacity(entries.len().saturating_sub(drop_set.len()));
        for (idx, entry) in entries.drain(..).enumerate() {
            if !drop_set.contains(&idx) {
                kept.push(entry);
            }
        }
        *entries = kept;
    }
}

fn tokenize_for_matching(text: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let mut ascii_buf = String::new();
    let mut cjk_buf: Vec<char> = Vec::new();

    let flush_ascii = |buf: &mut String, out: &mut HashSet<String>| {
        if buf.len() >= 2 {
            out.insert(buf.to_ascii_lowercase());
        }
        buf.clear();
    };
    let flush_cjk = |buf: &mut Vec<char>, out: &mut HashSet<String>| {
        if buf.len() == 1 {
            out.insert(buf[0].to_string());
        } else if buf.len() >= 2 {
            for win in buf.windows(2) {
                out.insert(win.iter().collect());
            }
            if buf.len() <= 8 {
                out.insert(buf.iter().collect());
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_cjk(&mut cjk_buf, &mut tokens);
            ascii_buf.push(ch);
        } else if !ch.is_ascii() && ch.is_alphanumeric() {
            flush_ascii(&mut ascii_buf, &mut tokens);
            cjk_buf.push(ch);
        } else {
            flush_ascii(&mut ascii_buf, &mut tokens);
            flush_cjk(&mut cjk_buf, &mut tokens);
        }
    }
    flush_ascii(&mut ascii_buf, &mut tokens);
    flush_cjk(&mut cjk_buf, &mut tokens);

    tokens
}

fn count_token_overlap(a: &HashSet<String>, b: &HashSet<String>) -> usize {
    if a.len() <= b.len() {
        a.iter().filter(|t| b.contains(*t)).count()
    } else {
        b.iter().filter(|t| a.contains(*t)).count()
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut count = 0;
    let mut out = String::new();
    for ch in text.chars() {
        if count >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
        count += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::MessageBranch;

    use super::*;

    fn make_msg(id: &str, role: MessageRole, content: &str, ts: i64) -> Message {
        Message {
            id: id.into(),
            session_id: "s1".into(),
            role,
            branches: vec![MessageBranch {
                sticker_descriptions: Default::default(),
                id: format!("b-{id}"),
                content: content.into(),
                media_attachments: vec![],
                model_used: None,
                token_usage: None,
                created_at: ts,
            }],
            active_branch: 0,
            created_at: ts,
        }
    }

    fn make_mem(
        id: &str,
        tier: MemoryTier,
        title: &str,
        keywords: &[&str],
        content: &str,
        importance: u8,
        pinned_core: bool,
        ts: i64,
    ) -> MemoryEntry {
        MemoryEntry {
            id: id.into(),
            session_id: "s1".into(),
            character_id: "c1".into(),
            tier,
            title: title.into(),
            keywords: keywords.iter().map(|s| s.to_string()).collect(),
            content: content.into(),
            importance,
            pinned_core,
            source_start_ts: ts,
            source_end_ts: ts,
            token_estimate: estimate_tokens(content),
            created_at: ts,
            updated_at: ts,
        }
    }

    #[test]
    fn distill_prompt_and_parse_and_fallback_work() {
        let msgs = vec![
            make_msg("m1", MessageRole::User, "我们约定明晚在雾港钟楼见面。", 1000),
            make_msg(
                "m2",
                MessageRole::Assistant,
                "好，别忘了带上那枚旧怀表，这是我们之间的秘密。",
                2000,
            ),
        ];

        let req = build_short_term_distill_prompt("s1", "白露", &msgs);
        assert_eq!(req.cache_mode, CacheActivityMode::Cold);
        assert!(req.messages[0].content.contains("雾港钟楼"));

        let llm_raw = r#"<think>thinking</think>
```json
{
  "memories": [
    {
      "title": "雾港钟楼约定",
      "keywords": ["雾港钟楼", "怀表"],
      "content": "双方约定明晚在雾港钟楼见面，并携带旧怀表。",
      "importance": 85,
      "pinnedCore": false
    }
  ]
}
```"#;
        let parsed = parse_distill_result(llm_raw, "s1", "c1", 1000, 2000, 3000).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].tier, MemoryTier::ShortTerm);
        assert_eq!(parsed[0].importance, 85);
        assert_eq!(parsed[0].keywords, vec!["雾港钟楼", "怀表"]);

        let fallback = distill_messages_fallback("s1", "c1", "白露", &msgs, 3000).unwrap();
        assert_eq!(fallback.tier, MemoryTier::ShortTerm);
        assert!(fallback.importance >= PROMOTION_IMPORTANCE_THRESHOLD);
        assert_eq!(fallback.source_start_ts, 1000);
        assert_eq!(fallback.source_end_ts, 2000);
    }

    #[test]
    fn promote_and_prune_filters_dedups_and_preserves_pinned_core() {
        let entries = vec![
            // Mundane low-importance short-term: stays ShortTerm
            make_mem(
                "m-chat",
                MemoryTier::ShortTerm,
                "日常茶水",
                &["茶水"],
                "刚才倒了一杯温水。",
                30,
                false,
                100,
            ),
            // High importance short-term: promoted to LongTerm
            make_mem(
                "m-promise",
                MemoryTier::ShortTerm,
                "雨夜约定",
                &["微光咖啡馆"],
                "约定明晚九点在微光咖啡馆见面。",
                78,
                false,
                200,
            ),
            // Duplicate content of m-promise: should deduplicate
            make_mem(
                "m-promise-dup",
                MemoryTier::ShortTerm,
                "雨夜约定重复",
                &["雨夜"],
                "约定明晚九点在微光咖啡馆见面。",
                72,
                false,
                250,
            ),
            // Pinned core long-term: must NEVER be evicted when budget is tight
            make_mem(
                "m-core",
                MemoryTier::LongTerm,
                "核心誓言",
                &["誓言"],
                "白露绝不会背叛旧城守望者的契约。",
                96,
                true,
                50,
            ),
            // Non-pinned long-term: evictable when LongTerm budget is tight
            make_mem(
                "m-extra",
                MemoryTier::LongTerm,
                "路边传闻",
                &["传闻"],
                "城南昨天有人看见一只黑猫走过石桥，后来又跑进了小巷深处。",
                71,
                false,
                60,
            ),
        ];

        // Small long-term limit forces m-extra eviction while keeping m-core + merged m-promise.
        let core_and_promise_bytes =
            memory_entry_bytes(&entries[3]) + memory_entry_bytes(&entries[1]);
        let consolidated = promote_and_prune_memories_with_limits(
            entries,
            SHORT_TERM_MEMORY_MAX_BYTES,
            core_and_promise_bytes + 16,
        );

        assert!(consolidated.iter().any(|e| e.id == "m-core"));
        assert!(consolidated
            .iter()
            .any(|e| e.id == "m-chat" && e.tier == MemoryTier::ShortTerm));
        let promise_count = consolidated
            .iter()
            .filter(|e| e.content.contains("微光咖啡馆"))
            .count();
        assert_eq!(promise_count, 1);
        let promise = consolidated
            .iter()
            .find(|e| e.content.contains("微光咖啡馆"))
            .unwrap();
        assert_eq!(promise.tier, MemoryTier::LongTerm);
        assert!(!consolidated.iter().any(|e| e.id == "m-extra"));
    }

    #[test]
    fn memory_retriever_scores_keywords_overlap_and_respects_budget() {
        let memories = vec![
            make_mem(
                "m1",
                MemoryTier::LongTerm,
                "微光咖啡馆的约定",
                &["咖啡馆", "怀表"],
                "双方约定在微光咖啡馆交换那枚刻着星图的怀表。",
                85,
                false,
                100,
            ),
            make_mem(
                "m2",
                MemoryTier::LongTerm,
                "旧城天气",
                &["雨天"],
                "上周二下了一场小雨。",
                40,
                false,
                200,
            ),
            make_mem(
                "m3",
                MemoryTier::LongTerm,
                "星图来源",
                &["星图"],
                "星图原本藏在钟楼夹层里，只有怀表钥匙能打开。",
                80,
                false,
                300,
            ),
        ];

        let hits = MemoryRetriever::retrieve(&memories, "今晚去微光咖啡馆带怀表吗？", 2, 200);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].id, "m1");
        assert!(!hits.iter().any(|m| m.id == "m2"));

        // Tight token budget limits result count
        let tight = MemoryRetriever::retrieve(&memories, "微光咖啡馆 怀表 星图", 2, 24);
        assert_eq!(tight.len(), 1);

        let stats = compute_memory_budget_stats(&memories);
        assert_eq!(stats.short_term_max_bytes, SHORT_TERM_MEMORY_MAX_BYTES);
        assert_eq!(stats.long_term_max_bytes, LONG_TERM_MEMORY_MAX_BYTES);
        assert_eq!(stats.long_term_count, 3);
    }
}
