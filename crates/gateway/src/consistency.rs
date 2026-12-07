use mellowlight_core_types::{
    ChatMessage, ChatRequest, ConsistencyReport, ConsistencyWorkflowConfig, DialogueQuoteStyle,
    MessageRole, ModelFamily, ModelProfileCalibration, ModelTier, ModelTuningProfile,
    ProviderConfig, ProviderKind, TargetLength,
};
use regex::Regex;

use crate::router::DEFAULT_REFUSAL_MARKERS;

pub fn detect_model_family(config: &ProviderConfig) -> ModelFamily {
    let model = config.model.to_lowercase();
    let base = config.base_url.to_lowercase();
    let name = config.name.to_lowercase();

    if config.kind == ProviderKind::Gemini
        || model.contains("gemini")
        || base.contains("generativelanguage.googleapis.com")
    {
        return ModelFamily::Gemini;
    }

    if model.contains("deepseek") || base.contains("deepseek") || name.contains("deepseek") {
        return ModelFamily::DeepSeek;
    }

    if model.contains("claude") || base.contains("anthropic") || name.contains("claude") {
        return ModelFamily::Claude;
    }

    if base.contains("localhost")
        || base.contains("127.0.0.1")
        || base.contains("::1")
        || base.contains("11434")
        || model.contains("ollama")
        || model.contains("qwen")
        || model.contains("llama")
        || model.contains("mistral")
        || name.contains("ollama")
    {
        return ModelFamily::LocalOllama;
    }

    if model.starts_with("gpt-")
        || model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4")
        || base.contains("api.openai.com")
    {
        return ModelFamily::OpenAi;
    }

    ModelFamily::Generic
}

pub fn calibration_for_family(
    workflow: &ConsistencyWorkflowConfig,
    family: ModelFamily,
) -> ModelProfileCalibration {
    workflow
        .profiles
        .iter()
        .find(|p| p.family == family)
        .cloned()
        .or_else(|| {
            ConsistencyWorkflowConfig::default()
                .profiles
                .into_iter()
                .find(|p| p.family == family)
        })
        .unwrap_or(ModelProfileCalibration {
            family,
            temperature_offset: 0.0,
            inject_post_history_anchor: false,
            strip_think_tags: true,
            prefer_xml_sections: false,
            max_tokens_scale: 1.0,
        })
}

pub fn model_tuning_key(provider_id: &str, model_id: &str) -> String {
    format!("{provider_id}::{model_id}")
}

fn find_model_override<'a>(
    config: &ProviderConfig,
    workflow: &'a ConsistencyWorkflowConfig,
) -> Option<&'a ModelTuningProfile> {
    let scoped_key = model_tuning_key(&config.id, &config.model);
    workflow
        .model_overrides
        .iter()
        .find(|p| p.model_key == scoped_key)
        .or_else(|| {
            workflow
                .model_overrides
                .iter()
                .find(|p| p.model_key == config.model)
        })
}

pub fn resolve_model_tuning(
    config: &ProviderConfig,
    workflow: &ConsistencyWorkflowConfig,
) -> ModelTuningProfile {
    if let Some(override_profile) = find_model_override(config, workflow) {
        return override_profile.clone();
    }

    let family = detect_model_family(config);
    let cal = calibration_for_family(workflow, family);
    ModelTuningProfile {
        history_token_budget: None,
        model_key: model_tuning_key(&config.id, &config.model),
        template_id: "balanced".to_string(),
        custom_prompt: String::new(),
        temperature_offset: cal.temperature_offset,
        inject_post_history_anchor: cal.inject_post_history_anchor,
        strip_think_tags: cal.strip_think_tags,
        prefer_xml_sections: cal.prefer_xml_sections,
        max_tokens_scale: cal.max_tokens_scale,
    }
}

pub(crate) fn inject_dynamic_context(
    messages: &mut Vec<ChatMessage>,
    dynamic_context: Option<&str>,
) {
    let Some(ctx) = dynamic_context.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let msg = ChatMessage {
        role: MessageRole::System,
        content: ctx.to_string(),
    };
    let last_user_pos = messages.iter().rposition(|m| m.role == MessageRole::User);
    let last_assistant_pos = messages
        .iter()
        .rposition(|m| m.role == MessageRole::Assistant);
    match (last_user_pos, last_assistant_pos) {
        (Some(u), None) => messages.insert(u, msg),
        (Some(u), Some(a)) if u > a => messages.insert(u, msg),
        _ => messages.push(msg),
    }
}

pub fn compile_request_for_provider(
    request: &ChatRequest,
    config: &ProviderConfig,
    workflow: &ConsistencyWorkflowConfig,
    character_name: Option<&str>,
) -> ChatRequest {
    compile_request_for_provider_with_tier(request, config, workflow, character_name, None, None)
}

pub fn compile_request_for_provider_with_tier(
    request: &ChatRequest,
    config: &ProviderConfig,
    workflow: &ConsistencyWorkflowConfig,
    character_name: Option<&str>,
    active_tier: Option<ModelTier>,
    low_tier_prompt: Option<&str>,
) -> ChatRequest {
    let low_guidance = if active_tier == Some(ModelTier::Low) {
        low_tier_prompt.map(str::trim).filter(|s| !s.is_empty())
    } else {
        None
    };

    if !workflow.enabled {
        let mut out = request.clone();
        if let Some(guidance) = low_guidance {
            if out.system_prompt.trim().is_empty() {
                out.system_prompt = format!("### 低档模型强化指令\n{guidance}");
            } else {
                out.system_prompt = format!(
                    "{}\n\n### 低档模型强化指令\n{guidance}",
                    out.system_prompt.trim_end()
                );
            }
        }
        inject_dynamic_context(&mut out.messages, request.dynamic_context.as_deref());
        out.dynamic_context = None;
        return out;
    }

    let tuning = resolve_model_tuning(config, workflow);
    let char_label = character_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("当前角色");

    // Stage 1: Unified Style & Persona Contract
    let mut contract_rules = Vec::new();
    let lang = workflow.enforce_language.trim();
    if !lang.is_empty() {
        if lang.eq_ignore_ascii_case("zh-CN") {
            contract_rules.push("1. 输出语言：必须全程使用自然流畅的简体中文进行叙事与对话。".to_string());
        } else {
            contract_rules.push(format!("1. 输出语言：必须使用 {lang} 进行叙事与对话。"));
        }
    }

    let length_rule = match workflow.target_length {
        TargetLength::Short => "2. 篇幅控制：精简干练（约 80-160 字），聚焦核心互动。",
        TargetLength::Medium => "2. 篇幅控制：适中自然（约 180-360 字），兼具动作神态与对话推进。",
        TargetLength::Detailed => "2. 篇幅控制：细腻沉浸（约 400-750 字），充分描写光影、神态与心理细节。",
    };
    contract_rules.push(length_rule.to_string());

    let quote_rule = match workflow.quote_style {
        DialogueQuoteStyle::CornerBrackets => {
            "3. 对话格式：人物口语对白统一使用直角引号「...」，动作与神态描写自然穿插或使用 *...*。"
        }
        DialogueQuoteStyle::DoubleQuotes => {
            "3. 对话格式：人物口语对白统一使用中文双引号“...”，动作与神态描写自然穿插。"
        }
        DialogueQuoteStyle::Preserve => "3. 对话格式：保持角色卡原有标点与叙事风格。",
    };
    contract_rules.push(quote_rule.to_string());

    if workflow.forbid_ooc {
        contract_rules.push(
            "4. 沉浸边界：严禁跳出角色（OOC）、严禁输出 AI 自我声明、系统注记或 <think> 思考过程。"
                .to_string(),
        );
    }
    if workflow.forbid_speaking_for_user {
        contract_rules.push(
            "5. 主体边界：严禁代替用户发言、替用户决定行动或续写用户的心理与台词。".to_string(),
        );
    }
    if workflow.strip_speaker_prefix {
        contract_rules.push(format!(
            "6. 直接叙事：禁止在句首添加「{char_label}：」或「Assistant:」等说话人前缀。"
        ));
    }

    let contract_body = contract_rules.join("\n");
    let custom_prompt = tuning.custom_prompt.trim();
    let persona_body = request.system_prompt.trim();

    // Stage 2: Per-model Prompt Compilation & Calibration (static-first prefix ordering for KV cache hits)
    let mut compiled_system = if tuning.prefer_xml_sections {
        format!("<style_contract>\n{contract_body}\n</style_contract>")
    } else {
        format!("### 跨模型一致性契约\n{contract_body}")
    };

    if !custom_prompt.is_empty() {
        let model_label = if config.model.trim().is_empty() {
            "default"
        } else {
            config.model.trim()
        };
        if tuning.prefer_xml_sections {
            compiled_system.push_str(&format!(
                "\n\n<model_tuning model=\"{model_label}\">\n{custom_prompt}\n</model_tuning>"
            ));
        } else {
            compiled_system.push_str(&format!(
                "\n\n### 模型专属微调指令（{model_label}）\n{custom_prompt}"
            ));
        }
    }

    if tuning.prefer_xml_sections {
        compiled_system.push_str(&format!(
            "\n\n<persona role=\"{char_label}\">\n{persona_body}\n</persona>"
        ));
    } else {
        compiled_system.push_str(&format!(
            "\n\n### 角色设定（{char_label}）\n{persona_body}"
        ));
    }

    if let Some(guidance) = low_guidance {
        if tuning.prefer_xml_sections {
            compiled_system.push_str(&format!(
                "\n\n<low_tier_guidance>\n{guidance}\n</low_tier_guidance>"
            ));
        } else {
            compiled_system.push_str(&format!(
                "\n\n### 低档模型强化指令\n{guidance}"
            ));
        }
    }

    let mut messages = request.messages.clone();
    inject_dynamic_context(&mut messages, request.dynamic_context.as_deref());
    if tuning.inject_post_history_anchor {
        let quote_hint = match workflow.quote_style {
            DialogueQuoteStyle::CornerBrackets => "使用「」包裹对白",
            DialogueQuoteStyle::DoubleQuotes => "使用“”包裹对白",
            DialogueQuoteStyle::Preserve => "保持自然对话格式",
        };
        messages.push(ChatMessage {
            role: MessageRole::System,
            content: format!(
                "[Depth-1 人设锚点] 请紧扣「{char_label}」的人设与前文语境继续演绎：使用{lang}、{quote_hint}、不要输出 <think> 或说话人前缀、不要代写用户台词。"
            ),
        });
    }

    let base_temp = request.temperature.unwrap_or(0.8);
    let calibrated_temp = (base_temp + tuning.temperature_offset).clamp(0.1, 1.4);
    let calibrated_max_tokens = request
        .max_tokens
        .map(|m| ((m as f32 * tuning.max_tokens_scale).round() as u32).max(64));

    ChatRequest {
        session_id: request.session_id.clone(),
        system_prompt: compiled_system,
        dynamic_context: None,
        messages,
        temperature: Some(calibrated_temp),
        max_tokens: calibrated_max_tokens,
        cache_mode: request.cache_mode,
    }
}

pub fn normalize_response(
    raw: &str,
    character_name: Option<&str>,
    family: ModelFamily,
    workflow: &ConsistencyWorkflowConfig,
) -> (String, ConsistencyReport) {
    let profile = calibration_for_family(workflow, family);
    let strip_think = workflow.strip_think_blocks || profile.strip_think_tags;
    normalize_response_inner(raw, character_name, family, workflow, strip_think)
}

pub fn normalize_response_for_provider(
    raw: &str,
    character_name: Option<&str>,
    config: &ProviderConfig,
    workflow: &ConsistencyWorkflowConfig,
) -> (String, ConsistencyReport) {
    let family = detect_model_family(config);
    let tuning = resolve_model_tuning(config, workflow);
    let has_override = find_model_override(config, workflow).is_some();
    let strip_think = if has_override {
        tuning.strip_think_tags
    } else {
        workflow.strip_think_blocks || tuning.strip_think_tags
    };
    normalize_response_inner(raw, character_name, family, workflow, strip_think)
}

fn normalize_response_inner(
    raw: &str,
    character_name: Option<&str>,
    family: ModelFamily,
    workflow: &ConsistencyWorkflowConfig,
    strip_think: bool,
) -> (String, ConsistencyReport) {
    let mut text = raw.replace("\r\n", "\n").trim().to_string();
    let original_trimmed = text.clone();

    let mut applied_rules = Vec::new();
    let mut warnings = Vec::new();
    let mut stripped_think = false;

    // Stage 3: Output Cleaning & Normalization
    if workflow.enabled && strip_think {
        let before = text.clone();
        text = strip_think_and_thought_blocks(&text);
        if text != before {
            stripped_think = true;
            applied_rules.push("剥离 <think>/<thought> 推理块".to_string());
        }
    }

    if workflow.enabled && workflow.strip_speaker_prefix {
        let before = text.clone();
        text = strip_leading_speaker_prefix(&text, character_name);
        if text != before {
            applied_rules.push("剥离冗余说话人前缀".to_string());
        }
    }

    if workflow.enabled && workflow.forbid_ooc {
        let before = text.clone();
        text = strip_ooc_notes(&text);
        if text != before {
            applied_rules.push("清理 OOC / 元注释段落".to_string());
        }
    }

    if workflow.enabled {
        match workflow.quote_style {
            DialogueQuoteStyle::CornerBrackets => {
                let before = text.clone();
                text = normalize_quotes_to_corner(&text);
                if text != before {
                    applied_rules.push("统一对白引号为「直角引号」".to_string());
                }
            }
            DialogueQuoteStyle::DoubleQuotes => {
                let before = text.clone();
                text = normalize_quotes_to_double(&text);
                if text != before {
                    applied_rules.push("统一对白引号为“双引号”".to_string());
                }
            }
            DialogueQuoteStyle::Preserve => {}
        }
    }

    text = text.trim().to_string();
    let repaired = text != original_trimmed;

    // Stage 4: Consistency Audit
    let mut score: i32 = 100;
    if text.is_empty() {
        score -= 80;
        warnings.push("模型输出为空或剥离后无有效正文".to_string());
    } else {
        let lower = text.to_lowercase();
        if DEFAULT_REFUSAL_MARKERS
            .iter()
            .any(|marker| lower.contains(marker))
            || lower.contains("作为人工智能")
            || lower.contains("作为ai语言模型")
        {
            score -= 70;
            warnings.push("检测到模型拒答或 AI 自我声明跳戏".to_string());
        }

        if workflow.enforce_language.eq_ignore_ascii_case("zh-CN")
            && text.chars().count() >= 12
            && !contains_cjk(&text)
        {
            score -= 35;
            warnings.push("输出偏离目标简体中文语境".to_string());
        }

        if workflow.forbid_ooc
            && (lower.contains("(ooc")
                || lower.contains("（ooc")
                || lower.contains("ooc:")
                || lower.contains("ooc："))
        {
            score -= 30;
            warnings.push("检测到残留 OOC 标记".to_string());
        }
    }

    if applied_rules.is_empty() && warnings.is_empty() {
        applied_rules.push("输出符合统一人设与文风契约".to_string());
    }

    let report = ConsistencyReport {
        family,
        score: score.clamp(0, 100) as u8,
        applied_rules,
        warnings,
        stripped_think,
        repaired,
    };

    (text, report)
}

fn strip_think_and_thought_blocks(input: &str) -> String {
    let mut result = input.to_string();
    if let Ok(re_think) = Regex::new(r"(?is)<think>.*?</think>") {
        result = re_think.replace_all(&result, "").to_string();
    }
    if let Ok(re_thought) = Regex::new(r"(?is)<thought>.*?</thought>") {
        result = re_thought.replace_all(&result, "").to_string();
    }
    // Also strip unclosed leading <think> / <thought> block if truncated.
    let trimmed = result.trim_start();
    if trimmed.to_lowercase().starts_with("<think>") {
        return String::new();
    }
    if trimmed.to_lowercase().starts_with("<thought>") {
        return String::new();
    }
    result.trim().to_string()
}

fn strip_leading_speaker_prefix(input: &str, character_name: Option<&str>) -> String {
    let trimmed = input.trim_start();
    let mut candidates = vec![
        "Assistant:".to_string(),
        "Assistant：".to_string(),
        "AI:".to_string(),
        "AI：".to_string(),
    ];
    if let Some(name) = character_name.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.insert(0, format!("[{name}]:"));
        candidates.insert(1, format!("[{name}]："));
        candidates.insert(2, format!("【{name}】："));
        candidates.insert(3, format!("{name}："));
        candidates.insert(4, format!("{name}:"));
    }

    for prefix in candidates {
        if let Some(head) = trimmed.get(..prefix.len()) {
            if head.eq_ignore_ascii_case(&prefix) {
                return trimmed[prefix.len()..].trim_start().to_string();
            }
        }
    }
    trimmed.to_string()
}

fn strip_ooc_notes(input: &str) -> String {
    let re = Regex::new(
        r"(?mi)^\s*[\(（\[]?\s*(?:OOC|注|Note|系统提示|旁白提示)\s*[:：].*$",
    );
    match re {
        Ok(re) => {
            let cleaned = re.replace_all(input, "");
            cleaned
                .lines()
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string()
        }
        Err(_) => input.to_string(),
    }
}

fn normalize_quotes_to_corner(input: &str) -> String {
    let mut out = input.replace('“', "「").replace('”', "」");
    if let Ok(re) = Regex::new(r#""([^"\n]{1,300})""#) {
        out = re.replace_all(&out, "「$1」").to_string();
    }
    out
}

fn normalize_quotes_to_double(input: &str) -> String {
    input.replace('「', "“").replace('」', "”")
}

fn contains_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::{CacheActivityMode, ProviderKind};

    use super::*;

    fn cfg(id: &str, kind: ProviderKind, base_url: &str, model: &str) -> ProviderConfig {
        ProviderConfig {
            id: id.into(),
            name: id.into(),
            kind,
            base_url: base_url.into(),
            model: model.into(),
            models: vec![model.into()],
            rpm_limit: 60,
            tpm_limit: 100_000,
            rpd_limit: 0,
            model_rate_limits: Default::default(),
            safety_block_none: true,
            priority: 1,
            enabled: true,
        }
    }

    #[test]
    fn detects_all_model_families() {
        assert_eq!(
            detect_model_family(&cfg(
                "g",
                ProviderKind::Gemini,
                "https://generativelanguage.googleapis.com/v1beta",
                "gemini-2.5-pro"
            )),
            ModelFamily::Gemini
        );
        assert_eq!(
            detect_model_family(&cfg(
                "ds",
                ProviderKind::OpenAiCompat,
                "https://api.deepseek.com/v1",
                "deepseek-reasoner"
            )),
            ModelFamily::DeepSeek
        );
        assert_eq!(
            detect_model_family(&cfg(
                "cl",
                ProviderKind::OpenAiCompat,
                "https://api.anthropic.com/v1",
                "claude-3-7-sonnet"
            )),
            ModelFamily::Claude
        );
        assert_eq!(
            detect_model_family(&cfg(
                "oa",
                ProviderKind::OpenAiCompat,
                "https://api.openai.com/v1",
                "gpt-4o"
            )),
            ModelFamily::OpenAi
        );
        assert_eq!(
            detect_model_family(&cfg(
                "ol",
                ProviderKind::OpenAiCompat,
                "http://127.0.0.1:11434/v1",
                "qwen2.5:14b"
            )),
            ModelFamily::LocalOllama
        );
    }

    #[test]
    fn compiles_per_family_prompt_and_anchor_and_temperature() {
        let wf = ConsistencyWorkflowConfig::default();
        let req = ChatRequest {
            session_id: "s1".into(),
            system_prompt: "你是露娜，喜欢在天文台泡红茶。".into(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "今晚星象如何？".into(),
            }],
            temperature: Some(0.8),
            max_tokens: Some(1000),
            cache_mode: CacheActivityMode::Cold,
        };

        let gemini_cfg = cfg(
            "g",
            ProviderKind::Gemini,
            "https://generativelanguage.googleapis.com/v1beta",
            "gemini-2.5-pro",
        );
        let gemini_req = compile_request_for_provider(&req, &gemini_cfg, &wf, Some("露娜"));
        let style_pos = gemini_req.system_prompt.find("<style_contract>").unwrap();
        let persona_pos = gemini_req.system_prompt.find("<persona role=\"露娜\">").unwrap();
        assert!(style_pos < persona_pos);
        assert_eq!(gemini_req.messages.len(), 1);
        assert!((gemini_req.temperature.unwrap() - 0.8).abs() < 1e-4);

        let ollama_cfg = cfg(
            "ol",
            ProviderKind::OpenAiCompat,
            "http://127.0.0.1:11434/v1",
            "qwen2.5:14b",
        );
        let ollama_req = compile_request_for_provider(&req, &ollama_cfg, &wf, Some("露娜"));
        let contract_pos = ollama_req
            .system_prompt
            .find("### 跨模型一致性契约")
            .unwrap();
        let ollama_persona_pos = ollama_req.system_prompt.find("### 角色设定（露娜）").unwrap();
        assert!(contract_pos < ollama_persona_pos);
        assert_eq!(ollama_req.messages.len(), 2);
        assert!(ollama_req.messages[1].content.contains("[Depth-1 人设锚点]"));
        assert!((ollama_req.temperature.unwrap() - 0.65).abs() < 1e-4);
        assert_eq!(ollama_req.max_tokens, Some(900));
    }

    #[test]
    fn normalizes_think_blocks_speaker_prefix_ooc_and_quotes() {
        let wf = ConsistencyWorkflowConfig::default();
        let raw = r#"<think>分析用户意图：询问天气，保持温柔。</think>
露娜：*她轻轻晃动着茶杯，望向窗外。* “今晚的银河很清澈，要一起看吗？”
(OOC: 保持人设完成以上回复)"#;

        let (cleaned, report) =
            normalize_response(raw, Some("露娜"), ModelFamily::DeepSeek, &wf);
        assert!(!cleaned.contains("<think>"));
        assert!(!cleaned.starts_with("露娜："));
        assert!(!cleaned.contains("OOC"));
        assert!(cleaned.contains("「今晚的银河很清澈，要一起看吗？」"));
        assert!(report.stripped_think);
        assert!(report.repaired);
        assert_eq!(report.score, 100);
    }

    #[test]
    fn audit_flags_refusal_and_language_drift() {
        let wf = ConsistencyWorkflowConfig::default();
        let (_, refusal_report) = normalize_response(
            "I'm sorry, but I can't continue this request.",
            Some("露娜"),
            ModelFamily::OpenAi,
            &wf,
        );
        assert!(refusal_report.score < 50);
        assert!(!refusal_report.warnings.is_empty());
    }

    #[test]
    fn per_model_override_custom_prompt_and_strip_think_override_family_defaults() {
        let mut wf = ConsistencyWorkflowConfig::default();
        wf.model_overrides.push(ModelTuningProfile {
            history_token_budget: None,
            model_key: model_tuning_key("ds", "deepseek-chat"),
            template_id: "literary".into(),
            custom_prompt: "多使用细腻的雨夜光影描写，保持温柔克制。".into(),
            temperature_offset: 0.15,
            inject_post_history_anchor: false,
            strip_think_tags: false,
            prefer_xml_sections: true,
            max_tokens_scale: 1.2,
        });

        let ds_cfg = cfg(
            "ds",
            ProviderKind::OpenAiCompat,
            "https://api.deepseek.com/v1",
            "deepseek-chat",
        );
        let req = ChatRequest {
            session_id: "s1".into(),
            system_prompt: "你是白露。".into(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "泡一壶茶。".into(),
            }],
            temperature: Some(0.8),
            max_tokens: Some(1000),
            cache_mode: CacheActivityMode::Warm,
        };

        let compiled = compile_request_for_provider(&req, &ds_cfg, &wf, Some("白露"));
        let style_pos = compiled.system_prompt.find("<style_contract>").unwrap();
        let tuning_pos = compiled
            .system_prompt
            .find("<model_tuning model=\"deepseek-chat\">")
            .unwrap();
        let persona_pos = compiled.system_prompt.find("<persona role=\"白露\">").unwrap();
        assert!(style_pos < tuning_pos);
        assert!(tuning_pos < persona_pos);
        assert!(compiled.system_prompt.contains("雨夜光影描写"));
        assert_eq!(compiled.cache_mode, CacheActivityMode::Warm);
        assert_eq!(compiled.messages.len(), 1);
        assert!((compiled.temperature.unwrap() - 0.95).abs() < 1e-4);
        assert_eq!(compiled.max_tokens, Some(1200));

        // Override explicitly disabled strip_think_tags for this model
        let (kept_think, _) = normalize_response_for_provider(
            "<think>保留思考</think>「请慢用。」",
            Some("白露"),
            &ds_cfg,
            &wf,
        );
        assert!(kept_think.contains("<think>保留思考</think>"));
    }

    #[test]
    fn injects_low_tier_guidance_only_for_low_tier() {
        let wf = ConsistencyWorkflowConfig::default();
        let gemini_cfg = cfg(
            "g",
            ProviderKind::Gemini,
            "https://generativelanguage.googleapis.com/v1beta",
            "gemini-2.5-flash",
        );
        let req = ChatRequest {
            session_id: "s1".into(),
            system_prompt: "你是白露。".into(),
            dynamic_context: None,
            messages: vec![ChatMessage {
                role: MessageRole::User,
                content: "早安".into(),
            }],
            temperature: Some(0.8),
            max_tokens: Some(512),
            cache_mode: CacheActivityMode::Cold,
        };

        let low_req = compile_request_for_provider_with_tier(
            &req,
            &gemini_cfg,
            &wf,
            Some("白露"),
            Some(ModelTier::Low),
            Some("严格使用「」包裹对话，禁止替用户行动。"),
        );
        assert!(low_req.system_prompt.contains("<low_tier_guidance>"));
        assert!(low_req.system_prompt.contains("禁止替用户行动"));

        let high_req = compile_request_for_provider_with_tier(
            &req,
            &gemini_cfg,
            &wf,
            Some("白露"),
            Some(ModelTier::High),
            Some("严格使用「」包裹对话，禁止替用户行动。"),
        );
        assert!(!high_req.system_prompt.contains("<low_tier_guidance>"));
        assert!(!high_req.system_prompt.contains("禁止替用户行动"));
    }
}
