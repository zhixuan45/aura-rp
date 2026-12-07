use mellowlight_core_types::{
    CacheActivityMode, CharacterCard, ChatMessage, ChatRequest, ConsistencyWorkflowConfig,
    CoreError, CoreResult, MessageRole, ModelTuningProfile, ProviderConfig,
};
use serde::Deserialize;

use crate::character_agent::{extract_json_object, strip_think_blocks};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LlmLowTierGuidePayload {
    #[serde(default, alias = "low_tier_prompt")]
    low_tier_prompt: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LlmModelTuningPayload {
    #[serde(default, alias = "custom_prompt")]
    custom_prompt: Option<String>,
    #[serde(default, alias = "temperature_offset")]
    temperature_offset: Option<f32>,
    #[serde(default, alias = "inject_post_history_anchor")]
    inject_post_history_anchor: Option<bool>,
    #[serde(default, alias = "strip_think_tags")]
    strip_think_tags: Option<bool>,
    #[serde(default, alias = "prefer_xml_sections")]
    prefer_xml_sections: Option<bool>,
    #[serde(default, alias = "max_tokens_scale")]
    max_tokens_scale: Option<f32>,
    #[serde(default)]
    rationale: String,
}

pub fn build_low_tier_guide_prompt(
    card: &CharacterCard,
    feedback: Option<&str>,
) -> ChatRequest {
    let system_prompt = r#"你是一名专精 AI 角色扮演的提示词架构师（高档导演模型）。
请根据给定的完整角色设定，为参数较小或注意力有限的「低档日常聊天模型」提炼一份精简、高密度的执行强化指令（Low-Tier Execution Guide）。
目标：让低档模型在日常高频对话中牢牢守住人设、不 OOC、不抢用户台词、说话口癖和节奏稳定。

输出要求（严格只输出合法 JSON，不要输出 <think> 或多余解释）：
{
  "lowTierPrompt": "180~350字的执行强化指令，包含：\n1. 3~5条不可违背的性格与说话语气铁律；\n2. 2~3组简短标准的 Few-Shot 对话示范；\n3. 具象禁区（严禁替用户行动、严禁说教/跳出角色）。"
}"#
    .to_string();

    let mut parts = vec![
        format!("角色名称：{}", card.name.trim()),
        format!("角色定位：{}", card.tagline.trim()),
        format!("完整系统设定：\n{}", card.system_prompt.trim()),
    ];
    if !card.first_message.trim().is_empty() {
        parts.push(format!("参考开场白：\n{}", card.first_message.trim()));
    }
    if !card.low_tier_prompt.trim().is_empty() {
        parts.push(format!("当前已有低档强化指令：\n{}", card.low_tier_prompt.trim()));
    }
    if let Some(fb) = feedback.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("用户反馈需要重点改进的问题：{fb}"));
    }

    ChatRequest {
        session_id: "low-tier-guide-compiler".to_string(),
        system_prompt,
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: parts.join("\n\n"),
        }],
        temperature: Some(0.4),
        max_tokens: Some(1536),
        cache_mode: CacheActivityMode::Cold,
    }
}

pub fn parse_low_tier_guide_result(raw: &str) -> CoreResult<String> {
    let stripped = strip_think_blocks(raw);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Serialization("模型未返回有效的低档强化指令".into()));
    }

    if let Some(json_slice) = extract_json_object(trimmed) {
        if let Ok(parsed) = serde_json::from_str::<LlmLowTierGuidePayload>(json_slice) {
            let guide = parsed.low_tier_prompt.trim();
            if !guide.is_empty() {
                return Ok(guide.to_string());
            }
        }
    }

    // Fallback: unwrap fenced code block if the model returned plain text guidance
    let unfenced = if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest
            .split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(rest);
        rest.trim_end_matches("```").trim()
    } else {
        trimmed
    };

    if unfenced.is_empty() {
        return Err(CoreError::Serialization("解析后的低档强化指令为空".into()));
    }
    Ok(unfenced.to_string())
}

pub fn build_model_tuning_prompt(
    target_provider: &ProviderConfig,
    target_model: &str,
    current_tuning: &ModelTuningProfile,
    workflow: &ConsistencyWorkflowConfig,
    feedback: &str,
    sample_exchanges: &[String],
) -> ChatRequest {
    let system_prompt = r#"你是一名 AI 角色扮演网关调优专家（高档架构模型）。
你需要根据用户对目标低档模型在实际日常聊天中的反馈问题，微调该低档模型的专属 Prompt 注入指令与采样/格式参数（ModelTuningProfile）。

调优原则：
1. customPrompt 应直接、可执行、短小精悍（80~220字），专治该模型暴露出的具体毛病（如啰嗦、书面腔、OOC、替用户说话、复读、思考标签泄露等）。
2. temperatureOffset 范围为 -0.50 ~ +0.50（发散/复读/跳戏时适当降负；呆板枯燥时适当加正）。
3. injectPostHistoryAnchor 建议对指令遵循弱、易忘设定的小模型/本地模型设为 true。
4. stripThinkTags：若模型可能输出 <think> 思考过程，设为 true。
5. preferXmlSections：对擅长 XML 标签边界的模型设为 true，普通模型设为 false。
6. maxTokensScale 范围为 0.50 ~ 1.50（回复过长/水字数时调低，如 0.75；过短敷衍时调高，如 1.20）。

你必须严格只输出一个合法 JSON 对象（不要输出 <think> 或多余解释文字），格式如下：
{
  "customPrompt": "注入到该模型 system 提示词中的专属微调指令",
  "temperatureOffset": -0.05,
  "injectPostHistoryAnchor": true,
  "stripThinkTags": true,
  "preferXmlSections": false,
  "maxTokensScale": 1.0,
  "rationale": "简明说明为什么做这些调整（30~100字）"
}"#
    .to_string();

    let current_json = serde_json::to_string_pretty(current_tuning).unwrap_or_default();
    let mut parts = vec![
        format!(
            "目标模型：{} :: {}（供应商类型：{:?}）",
            target_provider.name, target_model, target_provider.kind
        ),
        format!(
            "全局一致性契约：语言={}，目标篇幅={:?}，对话引号={:?}，禁OOC={}，禁代写用户={}",
            workflow.enforce_language,
            workflow.target_length,
            workflow.quote_style,
            workflow.forbid_ooc,
            workflow.forbid_speaking_for_user
        ),
        format!("当前模型微调配置：\n{current_json}"),
        format!(
            "用户反馈与预期改进方向：{}",
            if feedback.trim().is_empty() {
                "整体提升日常角色扮演自然度、防OOC与指令遵循稳定性"
            } else {
                feedback.trim()
            }
        ),
    ];

    if !sample_exchanges.is_empty() {
        let joined = sample_exchanges
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .take(8)
            .collect::<Vec<_>>()
            .join("\n---\n");
        if !joined.is_empty() {
            parts.push(format!("近期对话问题样本：\n{joined}"));
        }
    }

    ChatRequest {
        session_id: "model-auto-tuner".to_string(),
        system_prompt,
        dynamic_context: None,
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: parts.join("\n\n"),
        }],
        temperature: Some(0.3),
        max_tokens: Some(1536),
        cache_mode: CacheActivityMode::Cold,
    }
}

pub fn parse_model_tuning_result(
    raw: &str,
    base_profile: &ModelTuningProfile,
) -> CoreResult<(ModelTuningProfile, String)> {
    let stripped = strip_think_blocks(raw);
    let cleaned = extract_json_object(&stripped)
        .ok_or_else(|| CoreError::Serialization("高档模型未返回有效的微调 JSON 对象".into()))?;
    let parsed: LlmModelTuningPayload = serde_json::from_str(cleaned)?;

    let custom_prompt = parsed
        .custom_prompt
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| base_profile.custom_prompt.clone());

    let temp_offset = parsed
        .temperature_offset
        .unwrap_or(base_profile.temperature_offset);
    let temp_offset = if temp_offset.is_finite() {
        temp_offset.clamp(-0.5, 0.5)
    } else {
        base_profile.temperature_offset.clamp(-0.5, 0.5)
    };

    let scale = parsed
        .max_tokens_scale
        .unwrap_or(base_profile.max_tokens_scale);
    let scale = if scale.is_finite() {
        scale.clamp(0.5, 1.5)
    } else {
        base_profile.max_tokens_scale.clamp(0.5, 1.5)
    };

    let profile = ModelTuningProfile {
        history_token_budget: base_profile.history_token_budget,
        model_key: base_profile.model_key.clone(),
        template_id: "high_tier_tuned".to_string(),
        custom_prompt,
        temperature_offset: (temp_offset * 100.0).round() / 100.0,
        inject_post_history_anchor: parsed
            .inject_post_history_anchor
            .unwrap_or(base_profile.inject_post_history_anchor),
        strip_think_tags: parsed
            .strip_think_tags
            .unwrap_or(base_profile.strip_think_tags),
        prefer_xml_sections: parsed
            .prefer_xml_sections
            .unwrap_or(base_profile.prefer_xml_sections),
        max_tokens_scale: (scale * 100.0).round() / 100.0,
    };

    let rationale = if parsed.rationale.trim().is_empty() {
        "已由高档模型结合目标模型特性完成指令与参数微调。".to_string()
    } else {
        parsed.rationale.trim().to_string()
    };

    Ok((profile, rationale))
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::ProviderKind;

    use super::*;

    fn sample_base_profile() -> ModelTuningProfile {
        ModelTuningProfile {
            history_token_budget: None,
            model_key: "p1::gemini-2.5-flash".into(),
            template_id: "balanced".into(),
            custom_prompt: String::new(),
            temperature_offset: 0.0,
            inject_post_history_anchor: false,
            strip_think_tags: true,
            prefer_xml_sections: true,
            max_tokens_scale: 1.0,
        }
    }

    #[test]
    fn parses_model_tuning_json_and_clamps_values() {
        let raw = r#"<think>分析模型问题：话太多且爱替用户行动</think>
```json
{
  "customPrompt": "回复控制在两段以内，禁止描写用户的动作与台词。",
  "temperatureOffset": -1.2,
  "injectPostHistoryAnchor": true,
  "stripThinkTags": true,
  "preferXmlSections": false,
  "maxTokensScale": 2.8,
  "rationale": "压低采样发散度并开启后置锚点强化边界。"
}
```"#;

        let (profile, rationale) = parse_model_tuning_result(raw, &sample_base_profile()).unwrap();
        assert_eq!(profile.model_key, "p1::gemini-2.5-flash");
        assert_eq!(profile.template_id, "high_tier_tuned");
        assert!(profile.custom_prompt.contains("禁止描写用户的动作与台词"));
        assert!((profile.temperature_offset - (-0.5)).abs() < 1e-4);
        assert!((profile.max_tokens_scale - 1.5).abs() < 1e-4);
        assert!(profile.inject_post_history_anchor);
        assert!(!profile.prefer_xml_sections);
        assert!(rationale.contains("后置锚点"));
    }

    #[test]
    fn parses_low_tier_guide_json_and_text_fallback() {
        let json_raw = r#"<thought>draft</thought>{"lowTierPrompt":"1. 语气慵懒；2. 严禁代写用户。"}"#;
        let parsed_json = parse_low_tier_guide_result(json_raw).unwrap();
        assert_eq!(parsed_json, "1. 语气慵懒；2. 严禁代写用户。");

        let text_raw = "```\n1. 保持冷峻短句\n2. 使用「」包裹台词\n```";
        let parsed_text = parse_low_tier_guide_result(text_raw).unwrap();
        assert!(parsed_text.contains("保持冷峻短句"));
    }

    #[test]
    fn builds_tuning_prompt_with_feedback_and_samples() {
        let prov = ProviderConfig {
            id: "p1".into(),
            name: "Local".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "http://127.0.0.1:11434/v1".into(),
            model: "qwen2.5:7b".into(),
            models: vec!["qwen2.5:7b".into()],
            rpm_limit: 60,
            tpm_limit: 120_000,
            rpd_limit: 0,
            model_rate_limits: Default::default(),
            safety_block_none: false,
            priority: 1,
            enabled: true,
        };
        let req = build_model_tuning_prompt(
            &prov,
            "qwen2.5:7b",
            &sample_base_profile(),
            &ConsistencyWorkflowConfig::default(),
            "总爱替我说话，语气像客服",
            &["用户：早安\n角色：早安！请问今天有什么我可以帮您的？".into()],
        );
        assert!(req.messages[0].content.contains("总爱替我说话"));
        assert!(req.messages[0].content.contains("请问今天有什么我可以帮您的"));
    }
}
