use std::collections::HashSet;

use mellowlight_core_types::{
    CacheActivityMode, CharacterCard, ChatMessage, ChatRequest, MemoryEntry, MemoryTier, Message,
    MessageRole,
};

use crate::memory::MemoryRetriever;
use crate::world_info::{WorldInfoEntry, WorldInfoMatcher};

/// Budget for raw dialogue, separate from persona, recalled context and output.
pub const DEFAULT_HISTORY_TOKEN_BUDGET: u32 = 4096;
pub const DEFAULT_DYNAMIC_MEMORY_TOP_K: usize = 4;
pub const DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS: u32 = 600;

#[derive(Debug, Clone)]
pub struct ContextAssembler {
    pub history_token_budget: u32,
    pub dynamic_memory_top_k: usize,
    pub dynamic_memory_max_tokens: u32,
}

impl Default for ContextAssembler {
    fn default() -> Self {
        Self {
            history_token_budget: DEFAULT_HISTORY_TOKEN_BUDGET,
            dynamic_memory_top_k: DEFAULT_DYNAMIC_MEMORY_TOP_K,
            dynamic_memory_max_tokens: DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS,
        }
    }
}

struct HistoryLine<'a> {
    message: &'a Message,
    content: std::borrow::Cow<'a, str>,
    tokens: u64,
}

impl ContextAssembler {
    fn history_window<'a>(&self, history: &'a [Message]) -> Vec<HistoryLine<'a>> {
        let mut lines = std::collections::VecDeque::<HistoryLine>::new();
        let budget = u64::from(self.history_token_budget);
        let mut tokens = 0;
        let mut dropped_history = false;
        for message in history {
            let Some(branch) = message
                .branches
                .get(message.active_branch)
                .or_else(|| message.branches.first())
            else {
                continue;
            };
            if branch.content.is_empty() {
                continue;
            }
            let content = crate::inline_stickers::model_message_content(branch);
            let cost = u64::from(crate::memory::estimate_tokens(&content)) + 4;
            lines.push_back(HistoryLine {
                message,
                content,
                tokens: cost,
            });
            tokens += cost;
            // Leave room for subsequent turns. Always keep the latest message, even if oversized.
            let target = if tokens > budget {
                budget * 3 / 4
            } else {
                budget
            };
            while lines.len() > 1
                && (tokens > target
                    || (dropped_history && lines[0].message.role == MessageRole::Assistant))
            {
                tokens -= lines.pop_front().unwrap().tokens;
                dropped_history = true;
            }
        }
        lines.into()
    }

    pub fn assemble_parts(
        &self,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
    ) -> (String, Option<String>, Vec<ChatMessage>) {
        self.assemble_parts_with_persona(
            card,
            None,
            long_term_summary,
            memories,
            world_info,
            history,
        )
    }

    pub fn assemble_parts_with_persona(
        &self,
        card: &CharacterCard,
        user_persona_override: Option<(&str, &str)>,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
    ) -> (String, Option<String>, Vec<ChatMessage>) {
        let window = self.history_window(history);
        let chat_messages: Vec<ChatMessage> = window
            .iter()
            .map(|line| ChatMessage {
                role: line.message.role,
                content: line.content.to_string(),
            })
            .collect();
        // A snapshot becomes useful once any of its covered dialogue leaves the raw window.
        let first_raw_ts = window.first().map(|line| line.message.created_at);
        let covers_older_dialogue =
            |m: &MemoryEntry| first_raw_ts.is_some_and(|first| m.source_start_ts < first);
        let last_ts = history.last().map(|m| m.created_at);
        let memories: Vec<&MemoryEntry> = memories
            .iter()
            .filter(|m| last_ts.is_some_and(|last| m.source_end_ts <= last))
            .collect();

        let mut scan_corpus = String::new();
        for msg in &chat_messages {
            scan_corpus.push_str(&msg.content);
            scan_corpus.push('\n');
        }

        // Static prefix ONLY: persona + user persona + appearance tags + pinned_core long-term memories
        // + optional explicit summary + immutable short-term snapshots.
        let (override_name, override_persona) = user_persona_override.unwrap_or(("", ""));
        let effective_user_name = if !override_name.trim().is_empty() {
            override_name.trim()
        } else {
            card.user_persona_name.trim()
        };
        let effective_user_persona = if !override_persona.trim().is_empty() {
            override_persona.trim()
        } else {
            card.user_persona.trim()
        };

        let mut system_parts = Vec::new();
        if !card.system_prompt.trim().is_empty() {
            let mut prompt = card.system_prompt.trim().to_string();
            if !effective_user_name.is_empty() {
                prompt = prompt.replace("{{user}}", effective_user_name);
            }
            system_parts.push(prompt);
        }
        if !effective_user_name.is_empty() || !effective_user_persona.is_empty() {
            let mut user_lines = Vec::new();
            if !effective_user_name.is_empty() {
                user_lines.push(format!("Name: {effective_user_name}"));
            }
            if !effective_user_persona.is_empty() {
                user_lines.push(effective_user_persona.to_string());
            }
            system_parts.push(format!("[User Persona]\n{}", user_lines.join("\n")));
        }
        if !card.appearance_tags.is_empty() {
            system_parts.push(format!(
                "[Character Visual Tags]: {}",
                card.appearance_tags.join(", ")
            ));
        }

        let mut pinned_core_long_term: Vec<&MemoryEntry> = memories
            .iter()
            .copied()
            .filter(|m| {
                m.tier == MemoryTier::LongTerm && m.pinned_core && !m.content.trim().is_empty()
            })
            .collect();
        pinned_core_long_term.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        if !pinned_core_long_term.is_empty() {
            let lines: Vec<String> = pinned_core_long_term
                .iter()
                .map(|m| format!("- [{}] {}", m.title.trim(), m.content.trim()))
                .collect();
            system_parts.push(format!("[Core Long-Term Memories]\n{}", lines.join("\n")));
        }

        if let Some(summary) = long_term_summary.map(str::trim).filter(|s| !s.is_empty()) {
            system_parts.push(format!("[Long-Term Memory Summary]\n{summary}"));
        }

        let mut short_term_snapshots: Vec<&MemoryEntry> = memories
            .iter()
            .copied()
            .filter(|m| {
                m.tier == MemoryTier::ShortTerm
                    && covers_older_dialogue(m)
                    && !m.content.trim().is_empty()
            })
            .collect();
        short_term_snapshots.sort_by(|a, b| {
            a.source_start_ts
                .cmp(&b.source_start_ts)
                .then_with(|| a.created_at.cmp(&b.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });

        let st_start = short_term_snapshots.len().saturating_sub(16);
        let active_short_term = &short_term_snapshots[st_start..];
        let mut included_in_system_ids: HashSet<&str> = pinned_core_long_term
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        if !active_short_term.is_empty() {
            let lines: Vec<String> = active_short_term
                .iter()
                .map(|m| {
                    included_in_system_ids.insert(m.id.as_str());
                    format!("- [{}] {}", m.title.trim(), m.content.trim())
                })
                .collect();
            system_parts.push(format!(
                "[Short-Term Memory Snapshots]\n{}",
                lines.join("\n")
            ));
        }

        // Dynamic context ONLY (never inside system_prompt): on-demand recalled memories + triggered WorldInfo.
        let mut dynamic_parts = Vec::new();
        let recall_query: String = chat_messages
            .iter()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        let recall_pool: Vec<MemoryEntry> = memories
            .iter()
            .copied()
            .filter(|m| covers_older_dialogue(m) && !included_in_system_ids.contains(m.id.as_str()))
            .cloned()
            .collect();
        let recalled = MemoryRetriever::retrieve(
            &recall_pool,
            &recall_query,
            self.dynamic_memory_top_k,
            self.dynamic_memory_max_tokens,
        );
        if !recalled.is_empty() {
            let lines: Vec<String> = recalled
                .iter()
                .map(|m| format!("- [{}] {}", m.title.trim(), m.content.trim()))
                .collect();
            dynamic_parts.push(format!("[Recalled Memories]\n{}", lines.join("\n")));
        }

        let triggered = WorldInfoMatcher::collect_triggered(world_info, &scan_corpus);
        if !triggered.is_empty() {
            let wi_block: Vec<&str> = triggered.iter().map(|e| e.content.as_str()).collect();
            dynamic_parts.push(format!("[World Info]\n{}", wi_block.join("\n")));
        }

        let dynamic_context = if dynamic_parts.is_empty() {
            None
        } else {
            Some(dynamic_parts.join("\n\n"))
        };

        (system_parts.join("\n\n"), dynamic_context, chat_messages)
    }

    pub fn assemble_messages(
        &self,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        world_info: &[WorldInfoEntry],
        history: &[Message],
    ) -> (String, Vec<ChatMessage>) {
        let (system_prompt, _, chat_messages) =
            self.assemble_parts(card, long_term_summary, &[], world_info, history);
        (system_prompt, chat_messages)
    }

    pub fn assemble_with_memory(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
        cache_mode: CacheActivityMode,
    ) -> ChatRequest {
        self.assemble_with_memory_and_persona(
            session_id,
            card,
            None,
            long_term_summary,
            memories,
            world_info,
            history,
            temperature,
            max_tokens,
            cache_mode,
        )
    }

    pub fn assemble_with_memory_and_persona(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        user_persona_override: Option<(&str, &str)>,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
        cache_mode: CacheActivityMode,
    ) -> ChatRequest {
        let (system_prompt, dynamic_context, messages) = self.assemble_parts_with_persona(
            card,
            user_persona_override,
            long_term_summary,
            memories,
            world_info,
            history,
        );
        ChatRequest {
            session_id: session_id.into(),
            system_prompt,
            dynamic_context,
            messages,
            temperature,
            max_tokens,
            cache_mode,
        }
    }

    pub fn assemble(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
    ) -> ChatRequest {
        self.assemble_with_memory(
            session_id,
            card,
            long_term_summary,
            &[],
            world_info,
            history,
            temperature,
            max_tokens,
            CacheActivityMode::Cold,
        )
    }
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use mellowlight_core_types::{MessageBranch, MessageRole};

    use super::*;
    use crate::memory::estimate_tokens;
    use crate::st_v2::{parse_st_v2_json, parse_st_v2_png};

    fn make_png_with_chara(json: &str) -> Vec<u8> {
        let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
        let mut chunk_data = b"chara\0".to_vec();
        chunk_data.extend_from_slice(STANDARD.encode(json.as_bytes()).as_bytes());
        let len = (chunk_data.len() as u32).to_be_bytes();
        bytes.extend_from_slice(&len);
        bytes.extend_from_slice(b"tEXt");
        bytes.extend_from_slice(&chunk_data);
        bytes.extend_from_slice(&[0, 0, 0, 0]); // dummy CRC (parser checks bounds)

        bytes.extend_from_slice(&0_u32.to_be_bytes());
        bytes.extend_from_slice(b"IEND");
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    fn make_card() -> CharacterCard {
        CharacterCard {
            id: "c1".into(),
            name: "Luna".into(),
            avatar: "".into(),
            tagline: "".into(),
            system_prompt: "You are Luna.".into(),
            low_tier_prompt: "".into(),
            first_message: "Hi".into(),
            appearance_tags: vec!["silver hair".into()],
            reference_images: vec![],
            world_info_ids: vec![],
            user_persona_name: "".into(),
            user_persona: "".into(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn make_history(count: usize) -> Vec<Message> {
        (0..count)
            .map(|i| Message {
                id: format!("m{i}"),
                session_id: "s1".into(),
                role: if i % 2 == 0 {
                    MessageRole::User
                } else {
                    MessageRole::Assistant
                },
                branches: vec![MessageBranch {
                    sticker_descriptions: Default::default(),
                    id: format!("b{i}"),
                    content: format!("Turn {i}"),
                    media_attachments: vec![],
                    model_used: None,
                    token_usage: None,
                    created_at: i as i64,
                }],
                active_branch: 0,
                created_at: i as i64,
            })
            .collect()
    }

    #[test]
    fn extracts_st_v2_card_from_png_and_json() {
        let json = r#"{
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Seraphina",
                "description": "A clockwork alchemist.",
                "personality": "Curious and warm",
                "first_mes": "The gears are humming tonight.",
                "system_prompt": "Stay atmospheric.",
                "tags": ["brass goggles", "auburn hair"]
            }
        }"#;

        let card_from_json = parse_st_v2_json(json).unwrap();
        assert_eq!(card_from_json.name, "Seraphina");
        assert!(card_from_json.system_prompt.contains("Stay atmospheric."));
        assert_eq!(
            card_from_json.appearance_tags,
            vec!["brass goggles", "auburn hair"]
        );

        let png = make_png_with_chara(json);
        let card_from_png = parse_st_v2_png(&png).unwrap();
        assert_eq!(card_from_png.name, "Seraphina");
        assert_eq!(
            card_from_png.first_message,
            "The gears are humming tonight."
        );
    }

    #[test]
    fn world_info_matcher_supports_regex_and_keywords() {
        let entries = vec![
            WorldInfoEntry {
                id: "1".into(),
                keys: vec![r"/\bclocktower\b/i".into()],
                secondary_keys: vec![],
                content: "The Grand Clocktower tolls at midnight.".into(),
                is_regex: false,
                case_sensitive: false,
                priority: 10,
                enabled: true,
            },
            WorldInfoEntry {
                id: "2".into(),
                keys: vec!["aetherium".into()],
                secondary_keys: vec!["crystal".into()],
                content: "Aetherium crystals power the city.".into(),
                is_regex: false,
                case_sensitive: false,
                priority: 20,
                enabled: true,
            },
            WorldInfoEntry {
                id: "3".into(),
                keys: vec![r"airship\s+\d+".into()],
                secondary_keys: vec![],
                content: "Airship docks are on sector 7.".into(),
                is_regex: true,
                case_sensitive: false,
                priority: 5,
                enabled: true,
            },
        ];

        let hit = WorldInfoMatcher::collect_triggered(
            &entries,
            "We met beneath the Clocktower as airship 42 arrived.",
        );
        let ids: Vec<&str> = hit.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "3"]);

        let hit_secondary =
            WorldInfoMatcher::collect_triggered(&entries, "She held a glowing aetherium crystal.");
        assert_eq!(hit_secondary.len(), 1);
        assert_eq!(hit_secondary[0].id, "2");
    }

    #[test]
    fn context_assembler_places_world_info_and_recalled_memories_in_dynamic_context() {
        let card = make_card();
        let mut history = make_history(5);
        history[4].branches[0].content =
            "Let's visit the observatory and check the pocket watch.".into();

        let wi = vec![WorldInfoEntry {
            id: "obs".into(),
            keys: vec!["observatory".into()],
            secondary_keys: vec![],
            content: "The observatory dome opens to the northern sky.".into(),
            is_regex: false,
            case_sensitive: false,
            priority: 1,
            enabled: true,
        }];

        let memories = vec![
            MemoryEntry {
                id: "core-1".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::LongTerm,
                title: "Identity".into(),
                keywords: vec!["Luna".into()],
                content: "Luna is the keeper of the northern observatory.".into(),
                importance: 95,
                pinned_core: true,
                source_start_ts: 1,
                source_end_ts: 1,
                token_estimate: 14,
                created_at: 1,
                updated_at: 1,
            },
            MemoryEntry {
                id: "st-1".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::ShortTerm,
                title: "Tea Break".into(),
                keywords: vec!["tea".into()],
                content: "Luna brewed chamomile tea before dusk.".into(),
                importance: 55,
                pinned_core: false,
                source_start_ts: 0,
                source_end_ts: 1,
                token_estimate: 12,
                created_at: 20,
                updated_at: 20,
            },
            MemoryEntry {
                id: "lt-recall".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::LongTerm,
                title: "Pocket Watch".into(),
                keywords: vec!["pocket watch".into()],
                content: "The silver pocket watch unlocks the observatory brass telescope.".into(),
                importance: 82,
                pinned_core: false,
                source_start_ts: 2,
                source_end_ts: 3,
                token_estimate: estimate_tokens(
                    "The silver pocket watch unlocks the observatory brass telescope.",
                ),
                created_at: 3,
                updated_at: 3,
            },
        ];

        let assembler = ContextAssembler {
            history_token_budget: 16,
            ..Default::default()
        };
        let req = assembler.assemble_with_memory(
            "s1",
            &card,
            Some("Earlier, Luna found an old star chart."),
            &memories,
            &wi,
            &history,
            Some(0.7),
            Some(1024),
            CacheActivityMode::Cold,
        );

        assert_eq!(req.cache_mode, CacheActivityMode::Cold);
        assert_eq!(req.messages.len(), 1);
        assert!(req.messages[0].content.contains("observatory"));

        // Static prefix only in system_prompt
        assert!(req.system_prompt.contains("You are Luna."));
        assert!(req
            .system_prompt
            .contains("[Character Visual Tags]: silver hair"));
        assert!(req.system_prompt.contains("[Core Long-Term Memories]"));
        assert!(req
            .system_prompt
            .contains("keeper of the northern observatory"));
        assert!(req.system_prompt.contains("[Long-Term Memory Summary]"));
        assert!(req.system_prompt.contains("old star chart"));
        assert!(req.system_prompt.contains("[Short-Term Memory Snapshots]"));
        assert!(req.system_prompt.contains("chamomile tea"));

        // Dynamic recalled memories & WorldInfo MUST NOT pollute system_prompt
        assert!(!req.system_prompt.contains("[World Info]"));
        assert!(!req.system_prompt.contains("[Recalled Memories]"));
        assert!(!req.system_prompt.contains("brass telescope"));

        let dyn_ctx = req.dynamic_context.expect("dynamic_context should be Some");
        assert!(dyn_ctx.contains("[Recalled Memories]"));
        assert!(dyn_ctx.contains("brass telescope"));
        assert!(dyn_ctx.contains("[World Info]"));
        assert!(dyn_ctx.contains("northern sky"));

        // After background distillation the same raw dialogue still has the same prefix.
        let roomy = ContextAssembler::default();
        let recent = &memories[1..2];
        let before = roomy.assemble_parts(&card, None, &[], &wi, &history);
        let after = roomy.assemble_parts(&card, None, recent, &wi, &history);
        assert_eq!(before, after);

        // Regenerating before a memory's source range must not reveal the later events.
        let past = assembler.assemble_parts(&card, None, &memories, &[], &history[..1]);
        assert!(!past.0.contains("chamomile"));
        assert!(!past.0.contains("northern observatory"));
        assert!(past.1.is_none());
    }

    #[test]
    fn cache_activity_does_not_change_context_and_budget_slides_in_batches() {
        let card = make_card();
        let assembler = ContextAssembler {
            history_token_budget: 60,
            ..Default::default()
        };
        let request = |history: &[Message], mode| {
            assembler.assemble_with_memory("s", &card, None, &[], &[], history, None, None, mode)
        };
        let history = make_history(13); // 6 estimated tokens per line, including role overhead.
        let cold = request(&history[..11], CacheActivityMode::Cold);
        let warm = request(&history[..11], CacheActivityMode::Warm);
        assert_eq!(cold.messages, warm.messages);
        assert_eq!(cold.system_prompt, warm.system_prompt);
        assert_eq!(cold.dynamic_context, warm.dynamic_context);
        assert_ne!(cold.cache_mode, warm.cache_mode);
        assert_eq!(cold.messages[0].content, "Turn 4");
        let next = request(&history, CacheActivityMode::Cold);
        assert!(next.messages.starts_with(&cold.messages));

        let mut oversized = history;
        oversized.last_mut().unwrap().branches[0].content = "测试".repeat(200);
        let latest = request(&oversized, CacheActivityMode::Cold);
        assert_eq!(latest.messages.len(), 1);
        assert_eq!(latest.messages[0].content, "测试".repeat(200));
    }
}
