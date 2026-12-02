use mellowlight_core_types::{
    CacheActivityMode, CharacterCard, CharacterDraftRequest, CharacterDraftResult, ChatMessage,
    ChatRequest, CoreError, CoreResult, MessageRole, WorldInfoDraft,
};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Deserializer};
use uuid::Uuid;

fn deserialize_string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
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
        StringOrVec::Vec(items) => Ok(items
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()),
        StringOrVec::Str(s) => Ok(s
            .split([',', '，', '、', ';', '；', '\n'])
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()),
        StringOrVec::Null => Ok(Vec::new()),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LlmCharacterDraftPayload {
    #[serde(default)]
    name: String,
    #[serde(default)]
    tagline: String,
    #[serde(default, alias = "system_prompt")]
    system_prompt: String,
    #[serde(default, alias = "low_tier_prompt")]
    low_tier_prompt: String,
    #[serde(default, alias = "first_message", alias = "first_mes")]
    first_message: String,
    #[serde(
        default,
        alias = "appearance_tags",
        deserialize_with = "deserialize_string_list"
    )]
    appearance_tags: Vec<String>,
    #[serde(default, alias = "world_info")]
    world_info: Vec<LlmWorldInfoItem>,
    #[serde(default, alias = "user_persona_name")]
    user_persona_name: String,
    #[serde(default, alias = "user_persona")]
    user_persona: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LlmUserPersonaPayload {
    #[serde(default, alias = "user_persona_name", alias = "name")]
    user_persona_name: String,
    #[serde(default, alias = "user_persona", alias = "description")]
    user_persona: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LlmWorldInfoItem {
    #[serde(default)]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_list")]
    keywords: Vec<String>,
    #[serde(default)]
    content: String,
}

pub fn build_character_agent_prompt(req: &CharacterDraftRequest) -> ChatRequest {
    let system_prompt = r#"你是一名专业的 AI 角色扮演角色卡设计智能体（Character Card Architect）。
请根据用户提供的角色设定文档、风格倾向、已有草稿与微调指令，提炼出结构化、可直接用于沉浸式角色扮演的角色卡。
你必须严格只输出一个合法的 JSON 对象（不要输出 Markdown 以外的任何解释文字，也不要输出 <think> 思考过程），字段格式如下：
{
  "name": "角色名称",
  "tagline": "一句话角色定位或头衔（不超过28字）",
  "systemPrompt": "完整、生动、可直接用于角色扮演的系统提示词，包含性格、说话语气、行为准则与背景",
  "lowTierPrompt": "专门面向低档/轻量日常聊天模型提炼的精简执行铁律：包含3~5条核心性格与语气约束、2~3组标准对话示范以及防OOC/防抢用户台词禁区（180~350字；若选项禁用则返回空字符串）",
  "firstMessage": "富有代入感的角色开场白，包含动作描写与对话",
  "appearanceTags": ["英文或中英生图视觉标签1", "标签2"],
  "worldInfo": [
    { "title": "词条标题", "keywords": ["触发词1", "触发词2"], "content": "世界观补充设定" }
  ],
  "userPersonaName": "用户在故事中扮演的身份或称呼（如文档已提及主角/用户身份请直接提炼，未提及则构思契合该角色设定的称呼）",
  "userPersona": "与该角色配套的用户人设描述（包含用户的身份背景、性格定位、与当前角色的关系及互动方式，100~220字）"
}"#
    .to_string();

    let mut user_parts = Vec::new();
    if let Some(file_name) = req.file_name.as_deref().filter(|s| !s.trim().is_empty()) {
        user_parts.push(format!("来源文件名：{}", file_name.trim()));
    }
    if let Some(style) = req.style_hint.as_deref().filter(|s| !s.trim().is_empty()) {
        user_parts.push(format!("风格倾向：{}", style.trim()));
    }
    user_parts.push(format!(
        "选项：提炼外观生图词={}，拆解世界书词条={}，生成对应用户人设={}，编译低档模型强化指令={}",
        if req.generate_appearance_tags {
            "是（返回 3~8 个标签）"
        } else {
            "否（appearanceTags 返回空数组 []）"
        },
        if req.generate_world_info {
            "是（按设定拆解关键世界观/地点/道具词条）"
        } else {
            "否（worldInfo 返回空数组 []）"
        },
        if req.generate_user_persona {
            "是（必须提炼或构思对应的 userPersonaName 与 userPersona）"
        } else {
            "否（userPersonaName 与 userPersona 返回空字符串）"
        },
        if req.generate_low_tier_prompt {
            "是（必须提炼 lowTierPrompt：3~5条核心性格与语气铁律 + 2~3组标准Few-Shot对话示范 + 防OOC/防替用户行动禁区，控制在180~350字）"
        } else {
            "否（lowTierPrompt 返回空字符串）"
        }
    ));
    if let Some(draft) = req.current_draft.as_ref() {
        if let Ok(draft_json) = serde_json::to_string_pretty(draft) {
            user_parts.push(format!(
                "当前已回填的角色卡草稿（请在保留用户有效修改的基础上结合微调指令优化并输出完整 JSON）：\n{draft_json}"
            ));
        }
    }
    if let Some(refine) = req
        .refine_instruction
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        user_parts.push(format!("微调指令（请重点体现）：{}", refine.trim()));
    }
    user_parts.push(format!("角色设定原文：\n{}", req.source_text.trim()));

    ChatRequest {
        session_id: "character-agent".to_string(),
        system_prompt,
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: user_parts.join("\n\n"),
        }],
        temperature: Some(0.5),
        max_tokens: Some(4096),
        cache_mode: CacheActivityMode::Cold,
    }
}

pub fn parse_character_agent_json(
    raw: &str,
    fallback_req: &CharacterDraftRequest,
) -> CoreResult<CharacterDraftResult> {
    parse_character_agent_json_with_model(raw, fallback_req, None)
}

pub fn parse_character_agent_json_with_model(
    raw: &str,
    fallback_req: &CharacterDraftRequest,
    model_used: Option<String>,
) -> CoreResult<CharacterDraftResult> {
    let stripped = strip_think_blocks(raw);
    let cleaned = extract_json_object(&stripped)
        .ok_or_else(|| CoreError::Serialization("未在模型响应中找到有效的 JSON 对象".into()))?;
    let parsed: LlmCharacterDraftPayload = serde_json::from_str(cleaned)?;

    if parsed.name.trim().is_empty()
        && parsed.tagline.trim().is_empty()
        && parsed.system_prompt.trim().is_empty()
        && parsed.first_message.trim().is_empty()
    {
        return Err(CoreError::Serialization(
            "模型返回的 JSON 缺少有效的角色核心字段".into(),
        ));
    }

    let fallback_name = infer_name_from_request(fallback_req);
    let name = if parsed.name.trim().is_empty() {
        fallback_name
    } else {
        parsed.name.trim().to_string()
    };

    let now = Utc::now().timestamp();
    let world_info: Vec<WorldInfoDraft> = if fallback_req.generate_world_info {
        parsed
            .world_info
            .into_iter()
            .filter(|w| !w.content.trim().is_empty())
            .map(|w| WorldInfoDraft {
                title: if w.title.trim().is_empty() {
                    "世界观词条".to_string()
                } else {
                    w.title.trim().to_string()
                },
                keywords: w
                    .keywords
                    .into_iter()
                    .map(|k| k.trim().to_string())
                    .filter(|k| !k.is_empty())
                    .collect(),
                content: w.content.trim().to_string(),
            })
            .collect()
    } else {
        Vec::new()
    };

    let world_info_ids: Vec<String> = (0..world_info.len())
        .map(|i| format!("wi-draft-{}", i + 1))
        .collect();

    let appearance_tags = if fallback_req.generate_appearance_tags {
        parsed
            .appearance_tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect()
    } else {
        Vec::new()
    };

    let tagline = if parsed.tagline.trim().is_empty() {
        format!("{name} · 智能体精炼角色")
    } else {
        parsed.tagline.trim().to_string()
    };

    let system_prompt = if parsed.system_prompt.trim().is_empty() {
        format!("你是{name}，请保持角色性格与语气，自然地与用户展开互动。")
    } else {
        parsed.system_prompt.trim().to_string()
    };

    let first_message = if parsed.first_message.trim().is_empty() {
        format!("*{}轻轻抬起视线，唇角扬起一丝温和的弧度。*\n「终于等到你了，今天想从哪一段故事开始？」", name)
    } else {
        parsed.first_message.trim().to_string()
    };

    let user_persona_name = if fallback_req.generate_user_persona {
        if parsed.user_persona_name.trim().is_empty() {
            "同行者".to_string()
        } else {
            parsed.user_persona_name.trim().to_string()
        }
    } else {
        String::new()
    };

    let user_persona = if fallback_req.generate_user_persona {
        if parsed.user_persona.trim().is_empty() {
            format!("与{name}处于同一世界观下的重要同行者，性格自然克制，擅长倾听与推进剧情互动。")
        } else {
            parsed.user_persona.trim().to_string()
        }
    } else {
        String::new()
    };

    let low_tier_prompt = if fallback_req.generate_low_tier_prompt {
        parsed.low_tier_prompt.trim().to_string()
    } else {
        String::new()
    };

    let card = CharacterCard {
        id: format!("char-{}", Uuid::new_v4()),
        name,
        avatar: String::new(),
        tagline,
        system_prompt,
        low_tier_prompt,
        first_message,
        appearance_tags,
        reference_images: Vec::new(),
        world_info_ids,
        user_persona_name,
        user_persona,
        created_at: now,
        updated_at: now,
    };

    let model_label = model_used
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut agent_steps = vec![
        "1. 解析设定文档并组装智能体设计请求".to_string(),
        match model_label {
            Some(m) => format!("2. 通过模型网关（{m}）生成角色人设与系统提示词"),
            None => "2. 通过模型网关生成角色人设与系统提示词".to_string(),
        },
        if card.appearance_tags.is_empty() {
            "3. 已按选项跳过外观生图词提炼".to_string()
        } else {
            format!("3. 提炼 {} 个外观生图标签并回填", card.appearance_tags.len())
        },
        if world_info.is_empty() {
            "4. 生成角色开场白并回填预览表单".to_string()
        } else {
            format!(
                "4. 生成开场白、拆解 {} 条世界书词条并回填预览表单",
                world_info.len()
            )
        },
    ];
    if let Some(refine) = fallback_req
        .refine_instruction
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        agent_steps.push(format!("5. 已应用微调指令：{}", refine.trim()));
    }

    Ok(CharacterDraftResult {
        card,
        world_info,
        agent_steps,
        used_llm: true,
        model_used,
    })
}

pub fn synthesize_character_from_document(req: &CharacterDraftRequest) -> CharacterDraftResult {
    let text = req.source_text.replace("\r\n", "\n");
    let sections = parse_markdown_sections(&text);

    let name = extract_character_name(&text, &sections, req.file_name.as_deref());
    let mut tagline = extract_field_value(
        &text,
        &["定位", "头衔", "简介", "标签", "一句话", "tagline", "role"],
    )
    .or_else(|| {
        sections
            .iter()
            .find(|s| s.heading.contains("简介") || s.heading.contains("定位"))
            .and_then(|s| first_meaningful_line(&s.body))
    })
    .unwrap_or_else(|| {
        first_meaningful_line(&text)
            .filter(|l| l != &name)
            .unwrap_or_else(|| format!("{name} · 文档提炼角色"))
    });
    tagline = tagline.chars().take(48).collect();

    let personality_body = collect_section_text(
        &sections,
        &["性格", "人设", "特点", "人物", "语气", "习惯", "背景", "经历"],
    );
    let mut prompt_blocks = vec![format!(
        "你将扮演「{name}」（{tagline}）。请始终以第一人称或沉浸式动作+对白描写与用户交互，严禁跳出角色。"
    )];
    if !personality_body.is_empty() {
        prompt_blocks.push(format!("核心设定与背景：\n{personality_body}"));
    } else {
        let excerpt: String = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .take(6)
            .collect::<Vec<_>>()
            .join("\n");
        if !excerpt.is_empty() {
            prompt_blocks.push(format!("核心设定摘要：\n{excerpt}"));
        }
    }
    if let Some(style) = req.style_hint.as_deref().filter(|s| !s.trim().is_empty()) {
        prompt_blocks.push(format!("叙事风格倾向：{}。", style.trim()));
    }

    let appearance_tags = if req.generate_appearance_tags {
        extract_appearance_tags(&text, &sections, req.style_hint.as_deref())
    } else {
        Vec::new()
    };

    let mut first_message = extract_first_message(&text, &sections, &name);

    let world_info = if req.generate_world_info {
        extract_world_info(&sections, &text, &name)
    } else {
        Vec::new()
    };

    let mut system_prompt = prompt_blocks.join("\n\n");
    if let Some(refine) = req
        .refine_instruction
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        let refine_trimmed = refine.trim();
        system_prompt.push_str(&format!(
            "\n\n[智能体微调指令] 请在对话中重点贯彻以下风格要求：{refine_trimmed}"
        ));
        first_message = apply_refine_to_greeting(&first_message, refine_trimmed, &name);
    }

    let now = Utc::now().timestamp();
    let world_info_ids: Vec<String> = (0..world_info.len())
        .map(|i| format!("wi-draft-{}", i + 1))
        .collect();

    let card = CharacterCard {
        id: format!("char-{}", Uuid::new_v4()),
        name: name.clone(),
        avatar: String::new(),
        tagline,
        system_prompt,
        low_tier_prompt: String::new(),
        first_message,
        appearance_tags: appearance_tags.clone(),
        reference_images: Vec::new(),
        world_info_ids,
        user_persona_name: if req.generate_user_persona {
            "同行者".to_string()
        } else {
            String::new()
        },
        user_persona: if req.generate_user_persona {
            format!("与{name}有着紧密交集的故事参与者，能够自然融入其所处世界观并展开深度对话。")
        } else {
            String::new()
        },
        created_at: now,
        updated_at: now,
    };

    let mut agent_steps = vec![
        format!("1. 解析设定文档（{} 字符），识别角色名称「{}」", text.chars().count(), name),
        "2. 提炼性格特征、背景脉络与系统提示词".to_string(),
        if req.generate_appearance_tags {
            format!("3. 提取 {} 个视觉外观生图标签", appearance_tags.len())
        } else {
            "3. 已按选项跳过外观生图标签提取".to_string()
        },
        if req.generate_world_info {
            format!("4. 生成开场白并拆解 {} 条世界书词条", world_info.len())
        } else {
            "4. 生成角色开场白（已跳过世界书拆解）".to_string()
        },
    ];
    if let Some(refine) = req
        .refine_instruction
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        agent_steps.push(format!("5. 应用微调指令「{}」优化语气与开场白", refine.trim()));
    }

    CharacterDraftResult {
        card,
        world_info,
        agent_steps,
        used_llm: false,
        model_used: None,
    }
}

pub(crate) fn strip_think_blocks(raw: &str) -> String {
    let re = Regex::new(r"(?is)<(?:think|thought)>[\s\S]*?</(?:think|thought)>").ok();
    match re {
        Some(pattern) => pattern.replace_all(raw, "").into_owned(),
        None => raw.to_string(),
    }
}

pub(crate) fn extract_json_object(raw: &str) -> Option<&str> {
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
            b'"' if start_idx.is_some() => {
                in_string = true;
            }
            b'{' => {
                if start_idx.is_none() {
                    start_idx = Some(idx);
                }
                depth += 1;
            }
            b'}' if start_idx.is_some() => {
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

#[derive(Debug, Clone)]
struct MdSection {
    level: usize,
    heading: String,
    body: String,
}

fn parse_markdown_sections(text: &str) -> Vec<MdSection> {
    let mut sections = Vec::new();
    let mut current_level = 0;
    let mut current_heading = String::new();
    let mut current_lines: Vec<String> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count();
            let heading = trimmed[level..].trim().to_string();
            if !heading.is_empty() {
                if !current_heading.is_empty() || !current_lines.is_empty() {
                    sections.push(MdSection {
                        level: current_level,
                        heading: current_heading.clone(),
                        body: current_lines.join("\n").trim().to_string(),
                    });
                }
                current_level = level;
                current_heading = heading;
                current_lines.clear();
                continue;
            }
        }
        current_lines.push(line.to_string());
    }

    if !current_heading.is_empty() || !current_lines.is_empty() {
        sections.push(MdSection {
            level: current_level,
            heading: current_heading,
            body: current_lines.join("\n").trim().to_string(),
        });
    }

    sections
}

fn infer_name_from_request(req: &CharacterDraftRequest) -> String {
    let sections = parse_markdown_sections(&req.source_text);
    extract_character_name(&req.source_text, &sections, req.file_name.as_deref())
}

fn extract_character_name(
    text: &str,
    sections: &[MdSection],
    file_name: Option<&str>,
) -> String {
    if let Some(val) = extract_field_value(text, &["姓名", "名字", "名称", "角色名", "name"]) {
        let cleaned = val.split(['(', '（', '|', '·']).next().unwrap_or(&val).trim();
        if !cleaned.is_empty() {
            return cleaned.to_string();
        }
    }

    if let Some(h1) = sections.iter().find(|s| s.level == 1 && !s.heading.is_empty()) {
        let cleaned = h1
            .heading
            .replace("人物设定集", "")
            .replace("角色设定", "")
            .replace("设定集", "")
            .trim_matches(|c: char| c.is_whitespace() || matches!(c, '·' | '-' | '_' | ':' | '：'))
            .to_string();
        if !cleaned.is_empty() {
            return cleaned;
        }
    }

    if let Some(fname) = file_name {
        let stem = fname
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(fname)
            .split('.')
            .next()
            .unwrap_or("")
            .replace("_人物设定集", "")
            .replace("人物设定集", "")
            .replace("_设定", "")
            .trim_matches(|c: char| c.is_whitespace() || matches!(c, '_' | '-'))
            .to_string();
        if !stem.is_empty() {
            return stem;
        }
    }

    "未命名角色".to_string()
}

fn extract_field_value(text: &str, keys: &[&str]) -> Option<String> {
    for line in text.lines() {
        let trimmed = line
            .trim()
            .trim_start_matches(['-', '*', '•', ' '])
            .trim();
        for key in keys {
            for sep in ['：', ':'] {
                let prefix = format!("{key}{sep}");
                if trimmed.to_lowercase().starts_with(&prefix.to_lowercase()) {
                    let val = trimmed[prefix.len()..]
                        .trim()
                        .trim_matches('*')
                        .trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

fn first_meaningful_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_start_matches(['-', '*', ' ']).trim().to_string())
        .filter(|l| !l.is_empty())
}

fn collect_section_text(sections: &[MdSection], keywords: &[&str]) -> String {
    let mut parts = Vec::new();
    for sec in sections {
        if sec.body.is_empty() {
            continue;
        }
        if keywords.iter().any(|k| sec.heading.contains(k)) {
            parts.push(format!("【{}】\n{}", sec.heading, sec.body));
        }
    }
    parts.join("\n\n")
}

fn extract_appearance_tags(
    text: &str,
    sections: &[MdSection],
    style_hint: Option<&str>,
) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();

    if let Some(raw) = extract_field_value(
        text,
        &["外貌", "外观", "视觉标签", "穿搭", "特征", "appearance"],
    ) {
        for piece in raw.split([',', '，', '、', ';', '；']) {
            let t = piece.trim();
            if !t.is_empty() && !tags.iter().any(|x| x == t) {
                tags.push(t.to_string());
            }
        }
    }

    for sec in sections {
        if sec.heading.contains("外貌") || sec.heading.contains("外观") || sec.heading.contains("形象") {
            for piece in sec.body.split([',', '，', '、', '\n']) {
                let t = piece.trim().trim_start_matches(['-', '*', ' ']).trim();
                if t.chars().count() >= 2 && t.chars().count() <= 24 && !tags.iter().any(|x| x == t)
                {
                    tags.push(t.to_string());
                }
            }
        }
    }

    let keyword_map = [
        ("银发", "silver hair"),
        ("白发", "white hair"),
        ("黑发", "black hair"),
        ("金发", "blonde hair"),
        ("长发", "long hair"),
        ("短发", "short hair"),
        ("琥珀", "amber eyes"),
        ("蓝眸", "blue eyes"),
        ("红瞳", "crimson eyes"),
        ("眼镜", "glasses"),
        ("斗篷", "cloak"),
        ("风衣", "trench coat"),
        ("和服", "kimono"),
        ("旗袍", "qipao"),
        ("汉服", "hanfu"),
    ];
    for (zh, en) in keyword_map {
        if text.contains(zh) && !tags.iter().any(|t| t == en) {
            tags.push(en.to_string());
        }
    }

    if let Some(style) = style_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if !tags.iter().any(|t| t == style) {
            tags.push(style.to_string());
        }
    }

    if tags.is_empty() {
        tags.push("anime portrait".to_string());
        tags.push("cinematic soft lighting".to_string());
    }

    tags.truncate(8);
    tags
}

fn extract_first_message(text: &str, sections: &[MdSection], name: &str) -> String {
    if let Some(val) = extract_field_value(text, &["开场白", "第一句话", "代表台词", "台词", "first_mes"])
    {
        return val;
    }

    if let Some(sec) = sections
        .iter()
        .find(|s| (s.heading.contains("开场") || s.heading.contains("台词")) && !s.body.is_empty())
    {
        return sec.body.clone();
    }

    if let Some(start) = text.find('「') {
        if let Some(rel_end) = text[start + '「'.len_utf8()..].find('」') {
            let quote = &text[start..start + '「'.len_utf8() + rel_end + '」'.len_utf8()];
            return format!("*{name}停下手中的动作，抬眸望向你。*\n{quote}");
        }
    }

    format!(
        "*{name}在微光中转过身来，神情专注而柔和。*\n「你比约定时间来得稍晚一些……不过没关系，接下来要聊什么？」"
    )
}

fn extract_world_info(
    sections: &[MdSection],
    text: &str,
    char_name: &str,
) -> Vec<WorldInfoDraft> {
    let mut entries = Vec::new();
    let wi_headings = ["世界观", "世界书", "设定", "背景", "地点", "势力", "组织", "道具", "能力"];

    for sec in sections {
        if sec.body.is_empty() || sec.level <= 1 {
            continue;
        }
        if wi_headings.iter().any(|h| sec.heading.contains(h)) {
            let mut keywords = vec![sec.heading.clone()];
            for word in sec
                .heading
                .split([' ', '·', '/', '、', '与'])
                .map(str::trim)
                .filter(|w| w.chars().count() >= 2)
            {
                if !keywords.iter().any(|k| k == word) {
                    keywords.push(word.to_string());
                }
            }
            entries.push(WorldInfoDraft {
                title: sec.heading.clone(),
                keywords,
                content: sec.body.clone(),
            });
        }
    }

    if entries.is_empty() && text.chars().count() > 40 {
        let summary: String = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        if !summary.is_empty() {
            entries.push(WorldInfoDraft {
                title: format!("{char_name}核心背景"),
                keywords: vec![char_name.to_string()],
                content: summary,
            });
        }
    }

    entries
}

fn apply_refine_to_greeting(base: &str, refine: &str, name: &str) -> String {
    if refine.contains("慵懒") || refine.contains("随性") {
        format!("*{name}懒洋洋地支着下巴，尾音带着几分漫不经心的笑意。*\n「唔……先坐下喝杯茶吧，不用那么拘束。」\n\n（原始设定参考：{base}）")
    } else if refine.contains("冷") || refine.contains("高冷") {
        format!("*{name}只是淡淡地瞥了你一眼，神色沉静如水。*\n「有事直说即可。」")
    } else {
        format!("{base}\n\n*（已按「{refine}」微调语气）*")
    }
}

pub fn build_user_persona_prompt(
    character_name: &str,
    tagline: &str,
    system_prompt_text: &str,
    source_text: Option<&str>,
) -> ChatRequest {
    let system_prompt = r#"你是一名专业的 AI 角色扮演世界观与主角人设设计师。
请根据给定的角色设定（以及可选的设定文档），为与该角色互动的用户（User）构思一个最契合、有代入感的「用户人设」。
你必须严格只输出一个合法的 JSON 对象（不要输出 <think> 或多余解释文字），格式如下：
{
  "userPersonaName": "用户在故事中扮演的称呼或身份名（2~12字）",
  "userPersona": "用户的详细人设描述：包含身份背景、性格特点、与当前角色的关系以及互动基调（100~220字）"
}"#
    .to_string();

    let mut parts = vec![format!("目标角色名称：{}", character_name.trim())];
    if !tagline.trim().is_empty() {
        parts.push(format!("角色定位：{}", tagline.trim()));
    }
    if !system_prompt_text.trim().is_empty() {
        parts.push(format!("角色系统提示词：\n{}", system_prompt_text.trim()));
    }
    if let Some(doc) = source_text.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("补充参考文档：\n{doc}"));
    }

    ChatRequest {
        session_id: "user-persona-agent".to_string(),
        system_prompt,
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: parts.join("\n\n"),
        }],
        temperature: Some(0.6),
        max_tokens: Some(1024),
        cache_mode: CacheActivityMode::Cold,
    }
}

pub fn parse_user_persona_json(raw: &str, character_name: &str) -> CoreResult<(String, String)> {
    let stripped = strip_think_blocks(raw);
    let cleaned = extract_json_object(&stripped)
        .ok_or_else(|| CoreError::Serialization("未在模型响应中找到有效的 JSON 对象".into()))?;
    let parsed: LlmUserPersonaPayload = serde_json::from_str(cleaned)?;
    let name = if parsed.user_persona_name.trim().is_empty() {
        "同行者".to_string()
    } else {
        parsed.user_persona_name.trim().to_string()
    };
    let persona = if parsed.user_persona.trim().is_empty() {
        format!(
            "与{}处于同一世界观下的重要同行者，性格自然克制，能够顺畅推进剧情与日常互动。",
            character_name.trim()
        )
    } else {
        parsed.user_persona.trim().to_string()
    };
    Ok((name, persona))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_character_from_markdown_doc() {
        let req = CharacterDraftRequest {
            source_text: r#"# 白露_人物设定集
定位：旧城钟楼的茶馆掌柜
外貌：银发, 琥珀瞳, 青瓷茶盏

## 性格与习惯
表面散漫爱睡午觉，实则对古物与旧城秘闻了如指掌。

## 世界观：雾港钟楼
雾港的百年钟楼每逢雨夜会响起微弱共鸣，地下藏有失落星图。

## 开场白
「雨刚停，要来一壶陈年岩茶吗？」
"#
            .into(),
            file_name: Some("白露_人物设定集.md".into()),
            style_hint: Some("日系治愈".into()),
            generate_world_info: true,
            generate_appearance_tags: true,
            generate_user_persona: true,
            generate_low_tier_prompt: true,
            refine_instruction: None,
            current_draft: None,
        };

        let result = synthesize_character_from_document(&req);
        assert!(!result.used_llm);
        assert_eq!(result.card.name, "白露");
        assert!(result.card.tagline.contains("茶馆掌柜"));
        assert!(result.card.appearance_tags.iter().any(|t| t == "silver hair"));
        assert!(result.card.appearance_tags.iter().any(|t| t == "日系治愈"));
        assert!(result.card.first_message.contains("陈年岩茶"));
        assert_eq!(result.world_info.len(), 1);
        assert!(result.world_info[0].title.contains("雾港钟楼"));
        assert_eq!(result.agent_steps.len(), 4);
    }

    #[test]
    fn applies_refine_instruction_to_draft() {
        let req = CharacterDraftRequest {
            source_text: "# 汐音\n定位：深海歌者\n性格：温柔神秘".into(),
            file_name: None,
            style_hint: None,
            generate_world_info: false,
            generate_appearance_tags: false,
            generate_user_persona: true,
            generate_low_tier_prompt: true,
            refine_instruction: Some("语气更慵懒随性一点".into()),
            current_draft: None,
        };

        let result = synthesize_character_from_document(&req);
        assert!(result.card.appearance_tags.is_empty());
        assert!(result.world_info.is_empty());
        assert!(result.card.system_prompt.contains("语气更慵懒随性一点"));
        assert!(result.card.first_message.contains("懒洋洋"));
        assert_eq!(result.agent_steps.len(), 5);
    }

    #[test]
    fn parses_fenced_llm_character_json() {
        let raw = r#"```json
{
  "name": "陆离",
  "tagline": "霓虹雨夜的义体侦探",
  "systemPrompt": "你是陆离，冷静犀利但重情义。",
  "lowTierPrompt": "铁律：1.说话冷峻简短；2.绝不代写用户动作。",
  "firstMessage": "*他抖落风衣上的雨水。*「委托费带够了吗？」",
  "appearanceTags": ["black trench coat", "cybernetic visor", "rainy neon"],
  "worldInfo": [
    {
      "title": "九龙上城区",
      "keywords": ["上城区", "霓虹塔"],
      "content": "财团掌控的空中层区域。"
    }
  ]
}
```"#;
        let req = CharacterDraftRequest {
            source_text: "赛博侦探设定".into(),
            file_name: None,
            style_hint: Some("赛博朋克".into()),
            generate_world_info: true,
            generate_appearance_tags: true,
            generate_user_persona: true,
            generate_low_tier_prompt: true,
            refine_instruction: None,
            current_draft: None,
        };

        let prompt_req = build_character_agent_prompt(&req);
        assert!(prompt_req.system_prompt.contains("JSON"));
        assert!(prompt_req.messages[0].content.contains("赛博朋克"));

        let parsed =
            parse_character_agent_json_with_model(raw, &req, Some("gemini-2.5-pro".into()))
                .unwrap();
        assert!(parsed.used_llm);
        assert_eq!(parsed.model_used.as_deref(), Some("gemini-2.5-pro"));
        assert_eq!(parsed.card.name, "陆离");
        assert_eq!(parsed.card.appearance_tags.len(), 3);
        assert_eq!(parsed.world_info.len(), 1);
        assert_eq!(parsed.world_info[0].title, "九龙上城区");
    }

    #[test]
    fn strips_think_blocks_and_handles_snake_case_and_trailing_braces() {
        let raw = r#"<think>分析：{临时草稿} 不要直接输出</think>
这里是生成结果：
{
  "name": "白露",
  "tagline": "旧街钟表铺守夜学徒",
  "system_prompt": "你是白露，语气温柔缓慢，喜欢观察齿轮和时间的回声。",
  "first_message": "*她抬头看向门口。*「滴答——欢迎来到滴答阁。」",
  "appearance_tags": "short brown hair, amber eyes, brass gear brooch",
  "world_info": [
    {
      "title": "滴答阁钟表铺",
      "keywords": "钟表铺, 梧桐树",
      "content": "位于旧街尽头的二层木屋。"
    }
  ]
}
备注：{以上供参考}"#;

        let req = CharacterDraftRequest {
            source_text: "钟表铺学徒".into(),
            file_name: None,
            style_hint: None,
            generate_world_info: true,
            generate_appearance_tags: true,
            generate_user_persona: true,
            generate_low_tier_prompt: true,
            refine_instruction: Some("保留冷色调".into()),
            current_draft: Some(mellowlight_core_types::CharacterDraftSnapshot {
                name: "白露".into(),
                tagline: "旧街学徒".into(),
                system_prompt: "旧提示词".into(),
                low_tier_prompt: "".into(),
                first_message: "旧开场白".into(),
                appearance_tags: vec!["amber eyes".into()],
                world_info: vec![],
                user_persona_name: "".into(),
                user_persona: "".into(),
            }),
        };

        let prompt_req = build_character_agent_prompt(&req);
        assert!(prompt_req.messages[0].content.contains("当前已回填的角色卡草稿"));
        assert_eq!(prompt_req.max_tokens, Some(4096));

        let parsed = parse_character_agent_json(raw, &req).unwrap();
        assert!(parsed.used_llm);
        assert_eq!(parsed.card.name, "白露");
        assert_eq!(parsed.card.appearance_tags.len(), 3);
        assert_eq!(parsed.world_info[0].keywords, vec!["钟表铺", "梧桐树"]);
    }
}
