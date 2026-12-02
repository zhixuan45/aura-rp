import {
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Loader2,
  Play,
  RotateCcw,
  Sparkles,
  Wand2,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import {
  DEFAULT_CONSISTENCY_CONFIG,
  MODEL_TUNING_TEMPLATES,
} from '../data/demoData';
import {
  autoTuneLowTierModel,
  effectiveModels,
  getConsistencyConfig,
  previewConsistencyWorkflow,
  updateConsistencyConfig,
} from '../services/tauriBridge';
import type {
  ConsistencyPreviewResult,
  ConsistencyWorkflowConfig,
  DialogueQuoteStyle,
  ModelFamily,
  ModelTuningProfile,
  ProviderConfig,
  TargetLength,
} from '../types/models';

interface ConsistencyWorkflowPanelProps {
  providers: ProviderConfig[];
}

const PIPELINE_STAGES = [
  '1. 统一人设契约',
  '2. 分模型 Prompt 编译',
  '3. 输出清洗归一化',
  '4. 一致性审计容灾',
];

function inferFamily(prov: ProviderConfig, modelId: string): ModelFamily {
  if (prov.kind === 'gemini') return 'gemini';
  const hay = `${prov.name} ${modelId} ${prov.baseUrl}`.toLowerCase();
  if (hay.includes('deepseek')) return 'deepSeek';
  if (hay.includes('claude') || hay.includes('anthropic')) return 'claude';
  if (hay.includes('127.0.0.1') || hay.includes('localhost') || hay.includes('ollama')) {
    return 'localOllama';
  }
  if (hay.includes('gpt') || hay.includes('openai')) return 'openAi';
  return 'generic';
}

function defaultTuningFor(
  prov: ProviderConfig,
  modelId: string,
  config: ConsistencyWorkflowConfig,
): ModelTuningProfile {
  const key = `${prov.id}::${modelId}`;
  const existing =
    (config.modelOverrides ?? []).find((o) => o.modelKey === key) ??
    (config.modelOverrides ?? []).find((o) => o.modelKey === modelId);
  if (existing) return existing;

  const family = inferFamily(prov, modelId);
  const cal = config.profiles.find((p) => p.family === family) ?? config.profiles[0];
  const isReasoner = modelId.toLowerCase().includes('reasoner') || modelId.toLowerCase().includes('r1');
  const defaultTemplateId = isReasoner
    ? 'thinking_clean'
    : family === 'localOllama'
      ? 'anti_ooc_strict'
      : 'balanced';
  const tpl =
    MODEL_TUNING_TEMPLATES.find((t) => t.id === defaultTemplateId) ??
    MODEL_TUNING_TEMPLATES[0];

  return {
    modelKey: key,
    templateId: defaultTemplateId,
    customPrompt: tpl.customPrompt,
    temperatureOffset: cal?.temperatureOffset ?? tpl.temperatureOffset,
    injectPostHistoryAnchor:
      cal?.injectPostHistoryAnchor ?? tpl.injectPostHistoryAnchor,
    stripThinkTags: cal?.stripThinkTags ?? tpl.stripThinkTags,
    preferXmlSections: cal?.preferXmlSections ?? tpl.preferXmlSections,
    maxTokensScale: cal?.maxTokensScale ?? tpl.maxTokensScale,
  };
}

export function ConsistencyWorkflowPanel({
  providers,
}: ConsistencyWorkflowPanelProps) {
  const [config, setConfig] = useState<ConsistencyWorkflowConfig>(
    DEFAULT_CONSISTENCY_CONFIG,
  );
  const [expandedKey, setExpandedKey] = useState<string | null>(null);
  const [draftOverrides, setDraftOverrides] = useState<
    Record<string, ModelTuningProfile>
  >({});
  const [savedKeyNotice, setSavedKeyNotice] = useState<string | null>(null);
  const [previewByKey, setPreviewByKey] = useState<
    Record<string, ConsistencyPreviewResult>
  >({});
  const [previewingKey, setPreviewingKey] = useState<string | null>(null);
  const [tuneFeedbackByKey, setTuneFeedbackByKey] = useState<Record<string, string>>({});
  const [tuningKey, setTuningKey] = useState<string | null>(null);
  const [tuneResultByKey, setTuneResultByKey] = useState<
    Record<string, { rationale: string; highTierModelUsed?: string | null; error?: string }>
  >({});

  useEffect(() => {
    void getConsistencyConfig()
      .then(setConfig)
      .catch(() => {});
  }, []);

  const enabledModelEntries = useMemo(() => {
    const enabled = [...providers]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority);
    const entries: Array<{
      key: string;
      provider: ProviderConfig;
      modelId: string;
    }> = [];
    for (const prov of enabled) {
      for (const modelId of effectiveModels(prov)) {
        entries.push({
          key: `${prov.id}::${modelId}`,
          provider: prov,
          modelId,
        });
      }
    }
    return entries;
  }, [providers]);

  const persist = async (next: ConsistencyWorkflowConfig) => {
    setConfig(next);
    try {
      const saved = await updateConsistencyConfig(next);
      setConfig(saved);
    } catch {
      // keep optimistic UI state
    }
  };

  const getActiveTuning = (
    prov: ProviderConfig,
    modelId: string,
  ): ModelTuningProfile => {
    const key = `${prov.id}::${modelId}`;
    return draftOverrides[key] ?? defaultTuningFor(prov, modelId, config);
  };

  const updateDraft = (key: string, nextProfile: ModelTuningProfile) => {
    setDraftOverrides((prev) => ({ ...prev, [key]: nextProfile }));
  };

  const saveModelTuning = async (
    key: string,
    profileToSave: ModelTuningProfile,
  ) => {
    const others = (config.modelOverrides ?? []).filter(
      (o) => o.modelKey !== key,
    );
    const nextConfig: ConsistencyWorkflowConfig = {
      ...config,
      modelOverrides: [...others, profileToSave],
    };
    await persist(nextConfig);
    setDraftOverrides((prev) => {
      const copy = { ...prev };
      delete copy[key];
      return copy;
    });
    setSavedKeyNotice(key);
    setTimeout(() => {
      setSavedKeyNotice((cur) => (cur === key ? null : cur));
    }, 1800);
  };

  const resetModelTuning = async (key: string) => {
    const nextConfig: ConsistencyWorkflowConfig = {
      ...config,
      modelOverrides: (config.modelOverrides ?? []).filter(
        (o) => o.modelKey !== key,
      ),
    };
    await persist(nextConfig);
    setDraftOverrides((prev) => {
      const copy = { ...prev };
      delete copy[key];
      return copy;
    });
  };

  const handlePreviewModel = async (
    prov: ProviderConfig,
    modelId: string,
  ) => {
    const key = `${prov.id}::${modelId}`;
    setPreviewingKey(key);
    try {
      // Save pending draft first so preview reflects live customPrompt & switches
      if (draftOverrides[key]) {
        await saveModelTuning(key, draftOverrides[key]);
      }
      const res = await previewConsistencyWorkflow({
        providerId: prov.id,
        modelId,
      });
      setPreviewByKey((prev) => ({ ...prev, [key]: res }));
    } finally {
      setPreviewingKey(null);
    }
  };

  const handleAutoTuneModel = async (prov: ProviderConfig, modelId: string) => {
    const key = `${prov.id}::${modelId}`;
    setTuningKey(key);
    setTuneResultByKey((prev) => {
      const next = { ...prev };
      delete next[key];
      return next;
    });
    try {
      const res = await autoTuneLowTierModel({
        providerId: prov.id,
        modelId,
        feedback: tuneFeedbackByKey[key] ?? '',
      });
      updateDraft(key, {
        ...res.profile,
        modelKey: key,
      });
      setTuneResultByKey((prev) => ({
        ...prev,
        [key]: {
          rationale: res.rationale,
          highTierModelUsed: res.highTierModelUsed,
        },
      }));
    } catch (err) {
      setTuneResultByKey((prev) => ({
        ...prev,
        [key]: {
          rationale: '',
          error: err instanceof Error ? err.message : '高档智能微调失败',
        },
      }));
    } finally {
      setTuningKey(null);
    }
  };

  return (
    <div className="space-y-4 rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
      {/* Header + Master Toggle */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <Sparkles className="text-accent h-4 w-4" />
            <h3 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              跨模型一致性工作流
            </h3>
          </div>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            在 Gemini / DeepSeek / Claude / 本地 Ollama 之间切换时，保持角色口吻、文风与格式统一
          </p>
        </div>

        <button
          type="button"
          role="switch"
          aria-checked={config.enabled}
          onClick={() => void persist({ ...config, enabled: !config.enabled })}
          className={`relative inline-flex h-5 w-10 shrink-0 items-center rounded-full transition-colors ${
            config.enabled ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
          }`}
        >
          <span
            className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
              config.enabled ? 'translate-x-[22px]' : 'translate-x-1'
            }`}
          />
        </button>
      </div>

      {/* 4-Stage Visual Pipeline Strip */}
      <div className="flex flex-wrap items-center gap-1.5 rounded-xl bg-[#F7F8FA] p-2.5 dark:bg-[#1a1c21]">
        {PIPELINE_STAGES.map((stage, idx) => (
          <div key={stage} className="flex items-center gap-1.5">
            <span
              className={`rounded-lg px-2.5 py-1 text-[11px] font-medium ${
                config.enabled
                  ? 'bg-white text-slate-800 shadow-xs dark:bg-[#2b2e34] dark:text-slate-100'
                  : 'text-slate-400'
              }`}
            >
              {stage}
            </span>
            {idx < PIPELINE_STAGES.length - 1 && (
              <span className="text-xs text-slate-400">→</span>
            )}
          </div>
        ))}
      </div>

      {/* Core Style Contract Controls */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <label className="block">
          <span className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
            输出语言
          </span>
          <select
            value={config.enforceLanguage}
            onChange={(e) =>
              void persist({ ...config, enforceLanguage: e.target.value })
            }
            className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
          >
            <option value="zh-CN">简体中文 (zh-CN)</option>
            <option value="zh-TW">繁體中文 (zh-TW)</option>
            <option value="en-US">English (en-US)</option>
            <option value="ja-JP">日本語 (ja-JP)</option>
          </select>
        </label>

        <label className="block">
          <span className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
            目标篇幅
          </span>
          <select
            value={config.targetLength}
            onChange={(e) =>
              void persist({
                ...config,
                targetLength: e.target.value as TargetLength,
              })
            }
            className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
          >
            <option value="short">精简（快节奏对话）</option>
            <option value="medium">适中（日常 RP 推荐）</option>
            <option value="detailed">细腻（沉浸心理与动作）</option>
          </select>
        </label>

        <label className="block">
          <span className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
            对话引号规范
          </span>
          <select
            value={config.quoteStyle}
            onChange={(e) =>
              void persist({
                ...config,
                quoteStyle: e.target.value as DialogueQuoteStyle,
              })
            }
            className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
          >
            <option value="cornerBrackets">「直角引号」</option>
            <option value="doubleQuotes">“双引号”</option>
            <option value="preserve">保持原样</option>
          </select>
        </label>
      </div>

      {/* Normalization & Guardrail Switches */}
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        <SwitchChip
          label="过滤 <think> 思考块"
          checked={config.stripThinkBlocks}
          onChange={(v) => void persist({ ...config, stripThinkBlocks: v })}
        />
        <SwitchChip
          label="剥离角色名前缀"
          checked={config.stripSpeakerPrefix}
          onChange={(v) => void persist({ ...config, stripSpeakerPrefix: v })}
        />
        <SwitchChip
          label="禁止 OOC 跳戏与代写用户"
          checked={config.forbidOoc && config.forbidSpeakingForUser}
          onChange={(v) =>
            void persist({
              ...config,
              forbidOoc: v,
              forbidSpeakingForUser: v,
            })
          }
        />
        <SwitchChip
          label="严重偏离时自动切换备用节点"
          checked={config.autoFailoverOnDrift}
          onChange={(v) => void persist({ ...config, autoFailoverOnDrift: v })}
        />
      </div>

      {/* Expandable Available Model Tuning Accordion */}
      <div className="space-y-2.5 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]">
        <div className="flex items-center justify-between">
          <div>
            <div className="text-xs font-semibold text-slate-800 dark:text-slate-100">
              可用模型微调卡片
            </div>
            <p className="mt-0.5 text-[11px] text-slate-400 dark:text-slate-500">
              点击任意已启用模型展开，可选择微调模板或编写模型专属提示词
            </p>
          </div>
          <span className="rounded-full bg-[#F7F8FA] px-2.5 py-0.5 text-[11px] font-medium text-slate-500 dark:bg-[#2b2e34] dark:text-slate-300">
            {enabledModelEntries.length} 个可用模型
          </span>
        </div>

        {enabledModelEntries.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[#E5E7EB] p-4 text-center text-xs text-slate-400 dark:border-[#343840]">
            请先在上方供应商列表中启用至少一个模型节点
          </div>
        ) : (
          <div className="space-y-2">
            {enabledModelEntries.map(({ key, provider, modelId }) => {
              const expanded = expandedKey === key;
              const tuning = getActiveTuning(provider, modelId);
              const tplLabel =
                tuning.templateId === 'high_tier_tuned'
                  ? '高档智能微调'
                  : MODEL_TUNING_TEMPLATES.find((t) => t.id === tuning.templateId)
                      ?.label ?? '自定义';
              const offsetStr =
                tuning.temperatureOffset > 0
                  ? `+${tuning.temperatureOffset.toFixed(2)}`
                  : tuning.temperatureOffset.toFixed(2);
              const preview = previewByKey[key];
              const isPreviewing = previewingKey === key;
              const isActiveModel = provider.model === modelId;

              return (
                <div
                  key={key}
                  className="overflow-hidden rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/70 dark:border-[#343840] dark:bg-[#1a1c21]"
                >
                  {/* Collapsed Header Bar */}
                  <button
                    type="button"
                    onClick={() =>
                      setExpandedKey((cur) => (cur === key ? null : key))
                    }
                    className="flex w-full items-center justify-between gap-2 px-3.5 py-2.5 text-left transition-colors hover:bg-black/[0.02] dark:hover:bg-white/[0.03]"
                  >
                    <div className="flex min-w-0 flex-wrap items-center gap-2">
                      <span className="truncate font-mono text-xs font-bold text-slate-900 dark:text-white">
                        {modelId}
                      </span>
                      <span className="rounded-md bg-white px-2 py-0.5 text-[10.5px] text-slate-500 shadow-2xs dark:bg-[#2b2e34] dark:text-slate-300">
                        {provider.name}
                      </span>
                      {isActiveModel && (
                        <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-700 dark:text-emerald-300">
                          当前启用
                        </span>
                      )}
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                      <span className="bg-accent-soft text-accent rounded-full px-2 py-0.5 text-[10.5px] font-medium">
                        {tplLabel}
                      </span>
                      <span className="rounded-md bg-white px-1.5 py-0.5 font-mono text-[10.5px] text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                        温偏 {offsetStr}
                      </span>
                      {expanded ? (
                        <ChevronUp className="h-4 w-4 text-slate-400" />
                      ) : (
                        <ChevronDown className="h-4 w-4 text-slate-400" />
                      )}
                    </div>
                  </button>

                  {/* Expanded Area */}
                  {expanded && (
                    <div className="space-y-3 border-t border-[#E5E7EB] bg-white p-3.5 dark:border-[#2e3239] dark:bg-[#222429]">
                      {/* Template Selector Chips */}
                      <div>
                        <div className="mb-1.5 text-[11px] font-medium text-slate-500 dark:text-slate-400">
                          微调模板选择
                        </div>
                        <div className="flex flex-wrap gap-1.5">
                          {MODEL_TUNING_TEMPLATES.map((tpl) => {
                            const selected = tuning.templateId === tpl.id;
                            return (
                              <button
                                key={tpl.id}
                                type="button"
                                title={tpl.description}
                                onClick={() => {
                                  const next: ModelTuningProfile = {
                                    ...tuning,
                                    modelKey: key,
                                    templateId: tpl.id,
                                    customPrompt:
                                      tpl.id === 'custom'
                                        ? tuning.customPrompt
                                        : tpl.customPrompt,
                                    temperatureOffset: tpl.temperatureOffset,
                                    injectPostHistoryAnchor:
                                      tpl.injectPostHistoryAnchor,
                                    stripThinkTags: tpl.stripThinkTags,
                                    preferXmlSections: tpl.preferXmlSections,
                                    maxTokensScale: tpl.maxTokensScale,
                                  };
                                  updateDraft(key, next);
                                }}
                                className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors ${
                                  selected
                                    ? 'bg-accent text-white'
                                    : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#2b2e34] dark:text-slate-300 dark:hover:bg-white/10'
                                }`}
                              >
                                {tpl.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>

                      {/* Custom Prompt Textarea */}
                      <div>
                        <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
                          模型专属自定义提示词（customPrompt）
                        </label>
                        <textarea
                          rows={3}
                          value={tuning.customPrompt}
                          onChange={(e) =>
                            updateDraft(key, {
                              ...tuning,
                              modelKey: key,
                              templateId: 'custom',
                              customPrompt: e.target.value,
                            })
                          }
                          placeholder={`为 ${modelId} 编写专属微调指令，如语气、篇幅或防跳戏约束…`}
                          className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-2.5 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-100"
                        />
                      </div>

                      {/* High-tier Smart Tuning Card */}
                      <div className="space-y-2 rounded-xl border border-amber-500/30 bg-amber-500/5 p-3 dark:border-amber-400/25 dark:bg-amber-500/8">
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex items-center gap-1.5 text-[11px] font-semibold text-amber-800 dark:text-amber-300">
                            <Wand2 className="h-3.5 w-3.5" />
                            <span>高档模型智能微调（生成并回填上方指令与参数）</span>
                          </div>
                        </div>
                        <div className="flex flex-col gap-2 sm:flex-row">
                          <input
                            value={tuneFeedbackByKey[key] ?? ''}
                            onChange={(e) =>
                              setTuneFeedbackByKey((prev) => ({
                                ...prev,
                                [key]: e.target.value,
                              }))
                            }
                            placeholder="例：对话偏短、偶尔跳出角色、容易替我决定行动"
                            className="flex-1 rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1.5 text-xs text-slate-800 outline-none focus:border-amber-500 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-100"
                          />
                          <button
                            type="button"
                            disabled={tuningKey === key}
                            onClick={() => void handleAutoTuneModel(provider, modelId)}
                            className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-amber-600 disabled:opacity-50"
                          >
                            {tuningKey === key ? (
                              <Loader2 className="h-3.5 w-3.5 animate-spin" />
                            ) : (
                              <Wand2 className="h-3.5 w-3.5" />
                            )}
                            <span>
                              {tuningKey === key
                                ? '高档推演中…'
                                : '请高档模型生成微调指令'}
                            </span>
                          </button>
                        </div>
                        {tuneResultByKey[key]?.error && (
                          <p className="text-[11px] text-rose-600 dark:text-rose-400">
                            {tuneResultByKey[key].error}
                          </p>
                        )}
                        {tuneResultByKey[key]?.rationale && (
                          <div className="rounded-lg bg-white/85 px-2.5 py-1.5 text-[11px] leading-relaxed text-slate-700 dark:bg-[#1a1c21]/85 dark:text-slate-200">
                            <span className="font-semibold text-amber-700 dark:text-amber-300">
                              调优说明
                              {tuneResultByKey[key].highTierModelUsed
                                ? `（${tuneResultByKey[key].highTierModelUsed}）`
                                : ''}
                              ：
                            </span>
                            {tuneResultByKey[key].rationale}
                            <span className="ml-1 text-slate-400">
                              （已回填到草稿，点击下方「保存微调」即可生效）
                            </span>
                          </div>
                        )}
                      </div>

                      {/* Per-Model Calibration Switches & Temperature Slider */}
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 px-3 py-2 dark:border-[#343840] dark:bg-[#1a1c21]">
                          <div className="flex items-center justify-between text-[11px] text-slate-600 dark:text-slate-300">
                            <span>温度偏移</span>
                            <span className="font-mono font-semibold">
                              {offsetStr}
                            </span>
                          </div>
                          <input
                            type="range"
                            min={-0.4}
                            max={0.4}
                            step={0.05}
                            value={tuning.temperatureOffset}
                            onChange={(e) =>
                              updateDraft(key, {
                                ...tuning,
                                modelKey: key,
                                temperatureOffset: Number(e.target.value),
                              })
                            }
                            className="mt-1.5 w-full accent-teal-600"
                          />
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                          <MiniToggle
                            label="深度-1 锚点"
                            checked={tuning.injectPostHistoryAnchor}
                            onChange={(v) =>
                              updateDraft(key, {
                                ...tuning,
                                modelKey: key,
                                injectPostHistoryAnchor: v,
                              })
                            }
                          />
                          <MiniToggle
                            label="XML 分段"
                            checked={tuning.preferXmlSections}
                            onChange={(v) =>
                              updateDraft(key, {
                                ...tuning,
                                modelKey: key,
                                preferXmlSections: v,
                              })
                            }
                          />
                          <MiniToggle
                            label="剥离 <think>"
                            checked={tuning.stripThinkTags}
                            onChange={(v) =>
                              updateDraft(key, {
                                ...tuning,
                                modelKey: key,
                                stripThinkTags: v,
                              })
                            }
                          />
                        </div>
                      </div>

                      {/* Actions Row */}
                      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E5E7EB] pt-2.5 dark:border-[#2e3239]">
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => void saveModelTuning(key, tuning)}
                            className="bg-accent inline-flex items-center gap-1 rounded-lg px-3 py-1.5 text-xs font-medium text-white"
                          >
                            <Check className="h-3.5 w-3.5" />
                            <span>
                              {savedKeyNotice === key ? '已保存' : '保存微调'}
                            </span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void resetModelTuning(key)}
                            className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1.5 text-xs text-slate-600 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-300 dark:hover:bg-white/5"
                          >
                            <RotateCcw className="h-3 w-3" />
                            <span>重置默认</span>
                          </button>
                        </div>

                        <button
                          type="button"
                          disabled={isPreviewing}
                          onClick={() =>
                            void handlePreviewModel(provider, modelId)
                          }
                          className="inline-flex items-center gap-1.5 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-200/70 disabled:opacity-50 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-200 dark:hover:bg-white/10"
                        >
                          {isPreviewing ? (
                            <Loader2 className="h-3.5 w-3.5 animate-spin" />
                          ) : (
                            <Play className="h-3.5 w-3.5" />
                          )}
                          <span>预览该模型效果</span>
                        </button>
                      </div>

                      {/* Per-model Live Preview Result */}
                      {preview && (
                        <div className="space-y-2.5 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3 text-xs dark:border-[#343840] dark:bg-[#1a1c21]">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                              <span className="font-semibold text-slate-800 dark:text-slate-100">
                                {preview.providerName}
                              </span>
                              <span className="rounded bg-white px-2 py-0.5 text-[11px] text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                                校准温度 {preview.calibratedTemperature}
                              </span>
                            </div>
                            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                              <CheckCircle2 className="h-3.5 w-3.5" />
                              <span>一致性评分 {preview.report.score}/100</span>
                            </span>
                          </div>

                          <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                            <div>
                              <div className="mb-1 text-[11px] font-medium text-slate-500">
                                阶段 2 · 编译后契约片段
                              </div>
                              <pre className="max-h-32 overflow-auto rounded-lg bg-white p-2 font-mono text-[11px] leading-relaxed text-slate-700 dark:bg-[#222429] dark:text-slate-200">
                                {preview.compiledSystemExcerpt}
                              </pre>
                            </div>
                            <div>
                              <div className="mb-1 text-[11px] font-medium text-slate-500">
                                阶段 3 · 清洗归一化示例输出
                              </div>
                              <div className="max-h-32 overflow-auto rounded-lg bg-white p-2 text-[11.5px] leading-relaxed text-slate-800 dark:bg-[#222429] dark:text-slate-100">
                                {preview.sampleNormalizedOutput}
                              </div>
                            </div>
                          </div>

                          {preview.report.appliedRules.length > 0 && (
                            <div className="flex flex-wrap gap-1.5">
                              {preview.report.appliedRules.map((rule) => (
                                <span
                                  key={rule}
                                  className="rounded-md bg-white px-2 py-0.5 text-[10.5px] text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300"
                                >
                                  ✓ {rule}
                                </span>
                              ))}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

function SwitchChip({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="flex items-center justify-between rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 px-3 py-2 text-left text-xs text-slate-700 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-200"
    >
      <span>{label}</span>
      <span
        className={`relative inline-flex h-4 w-8 shrink-0 items-center rounded-full transition-colors ${
          checked ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
        }`}
      >
        <span
          className={`inline-block h-3 w-3 transform rounded-full bg-white transition-transform ${
            checked ? 'translate-x-[18px]' : 'translate-x-0.5'
          }`}
        />
      </span>
    </button>
  );
}

function MiniToggle({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-medium transition-colors ${
        checked
          ? 'border-teal-500/40 bg-teal-500/10 text-teal-800 dark:text-teal-200'
          : 'border-[#E5E7EB] bg-[#F7F8FA] text-slate-500 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-400'
      }`}
    >
      <span>{label}</span>
      <span>{checked ? '开' : '关'}</span>
    </button>
  );
}
