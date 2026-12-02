import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Cpu,
  GitBranch,
  KeyRound,
  Loader2,
  MessageCircle,
  Pencil,
  ShieldCheck,
  Sliders,
  Sparkles,
  Terminal,
  Upload,
  UserPlus,
  Users,
  X,
  XCircle,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { testProviderConnection } from '../services/tauriBridge';
import type {
  CharacterCard,
  ProviderConfig,
  ProviderKind,
  ProviderTestResult,
} from '../types/models';
import { getLocalizedAppName } from '../utils/appBrand';
import type { CreatorTab } from './CharacterCreatorModal';

interface OnboardingGuideProps {
  open: boolean;
  providers: ProviderConfig[];
  characters: CharacterCard[];
  onSaveProvider: (config: ProviderConfig, apiKey?: string) => Promise<void>;
  onLaunchCharacterCreator: (tab: CreatorTab) => void;
  onOpenApiSettings: () => void;
  onStartChatWithCharacter: (characterId: string) => Promise<void>;
  onComplete: () => void;
}

type ProviderPresetId = 'gemini' | 'deepseek' | 'openai' | 'ollama';

interface ProviderPreset {
  id: ProviderPresetId;
  label: string;
  kind: ProviderKind;
  name: string;
  baseUrl: string;
  modelsText: string;
  safetyBlockNone: boolean;
  requiresKey: boolean;
}

const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    id: 'gemini',
    label: 'Gemini 原生',
    kind: 'gemini',
    name: 'Gemini (主力)',
    baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    modelsText: 'gemini-2.5-flash, gemini-2.5-pro',
    safetyBlockNone: true,
    requiresKey: true,
  },
  {
    id: 'deepseek',
    label: 'DeepSeek',
    kind: 'openAiCompat',
    name: 'DeepSeek',
    baseUrl: 'https://api.deepseek.com/v1',
    modelsText: 'deepseek-chat, deepseek-reasoner',
    safetyBlockNone: false,
    requiresKey: true,
  },
  {
    id: 'openai',
    label: 'OpenAI 兼容',
    kind: 'openAiCompat',
    name: 'OpenAI 兼容接口',
    baseUrl: 'https://api.openai.com/v1',
    modelsText: 'gpt-4o-mini, gpt-4o',
    safetyBlockNone: false,
    requiresKey: true,
  },
  {
    id: 'ollama',
    label: '本地 Ollama',
    kind: 'openAiCompat',
    name: '本地 Ollama',
    baseUrl: 'http://127.0.0.1:11434/v1',
    modelsText: 'qwen2.5:14b',
    safetyBlockNone: false,
    requiresKey: false,
  },
];

const STEP_LABELS = ['欢迎', '配置模型', '创建角色', '开始体验'];

export function OnboardingGuide({
  open,
  providers,
  characters,
  onSaveProvider,
  onLaunchCharacterCreator,
  onOpenApiSettings,
  onStartChatWithCharacter,
  onComplete,
}: OnboardingGuideProps) {
  const [step, setStep] = useState(0);
  const [presetId, setPresetId] = useState<ProviderPresetId>('gemini');
  const [provName, setProvName] = useState(PROVIDER_PRESETS[0].name);
  const [provBaseUrl, setProvBaseUrl] = useState(PROVIDER_PRESETS[0].baseUrl);
  const [provModels, setProvModels] = useState(PROVIDER_PRESETS[0].modelsText);
  const [provApiKey, setProvApiKey] = useState('');
  const [showAddAnotherProvider, setShowAddAnotherProvider] = useState(false);

  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<ProviderTestResult | null>(null);
  const [savingProvider, setSavingProvider] = useState(false);
  const [providerError, setProviderError] = useState<string | null>(null);
  const [startingChat, setStartingChat] = useState(false);

  useEffect(() => {
    if (!open) return;
    setStep(0);
    setShowAddAnotherProvider(false);
    setTestResult(null);
    setProviderError(null);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onComplete();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, onComplete]);

  if (!open) return null;

  const appName = getLocalizedAppName();
  const currentPreset =
    PROVIDER_PRESETS.find((p) => p.id === presetId) ?? PROVIDER_PRESETS[0];

  const applyPreset = (id: ProviderPresetId) => {
    const preset = PROVIDER_PRESETS.find((p) => p.id === id) ?? PROVIDER_PRESETS[0];
    setPresetId(id);
    setProvName(preset.name);
    setProvBaseUrl(preset.baseUrl);
    setProvModels(preset.modelsText);
    setTestResult(null);
    setProviderError(null);
  };

  const buildProviderDraft = (): ProviderConfig | null => {
    const parsedModels = provModels
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!provName.trim() || !provBaseUrl.trim() || parsedModels.length === 0) {
      setProviderError('请完整填写节点名称、Base URL 和至少一个 Model ID');
      return null;
    }
    return {
      id: `prov-${Date.now()}`,
      name: provName.trim(),
      kind: currentPreset.kind,
      baseUrl: provBaseUrl.trim(),
      model: parsedModels[0],
      models: parsedModels,
      rpmLimit: 60,
      tpmLimit: 120_000,
      rpdLimit: 0,
      modelRateLimits: {},
      safetyBlockNone: currentPreset.safetyBlockNone,
      priority: providers.length + 1,
      enabled: true,
    };
  };

  const handleTest = async () => {
    const draft = buildProviderDraft();
    if (!draft) return;
    setTesting(true);
    setProviderError(null);
    try {
      const res = await testProviderConnection(draft, provApiKey || undefined);
      setTestResult(res);
    } catch (err) {
      setProviderError(err instanceof Error ? err.message : '测试连接失败');
    } finally {
      setTesting(false);
    }
  };

  const handleSaveAndNext = async (e: React.FormEvent) => {
    e.preventDefault();
    const draft = buildProviderDraft();
    if (!draft) return;
    setSavingProvider(true);
    setProviderError(null);
    try {
      await onSaveProvider(draft, provApiKey || undefined);
      setProvApiKey('');
      setShowAddAnotherProvider(false);
      setStep(2);
    } catch (err) {
      setProviderError(err instanceof Error ? err.message : '保存供应商失败');
    } finally {
      setSavingProvider(false);
    }
  };

  const hasProviders = providers.length > 0;
  const hasCharacters = characters.length > 0;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="新手引导"
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-3 backdrop-blur-xs sm:p-5"
    >
      <div className="flex max-h-[92vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-[#E5E7EB] bg-white shadow-2xl dark:border-[#27323f] dark:bg-[#161d24]">
        {/* Header with step indicator */}
        <div className="flex items-center justify-between border-b border-[#E5E7EB] bg-[#F7F8FA] px-5 py-3.5 dark:border-[#27323f] dark:bg-[#11171e]">
          <div className="flex items-center gap-2.5">
            <div className="bg-accent flex h-8 w-8 items-center justify-center rounded-xl text-white">
              <Sparkles className="h-4 w-4" />
            </div>
            <div>
              <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                {appName} · 新手引导
              </h2>
              <p className="text-[11px] text-slate-500 dark:text-slate-400">
                第 {step + 1} / {STEP_LABELS.length} 步 · {STEP_LABELS[step]}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onComplete}
            aria-label="关闭引导"
            className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-400 transition-colors hover:bg-slate-200/70 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Progress Bar */}
        <div className="grid grid-cols-4 gap-1.5 border-b border-[#E5E7EB] bg-white px-5 py-2.5 dark:border-[#27323f] dark:bg-[#161d24]">
          {STEP_LABELS.map((label, idx) => {
            const active = idx === step;
            const passed = idx < step;
            return (
              <button
                key={label}
                type="button"
                onClick={() => setStep(idx)}
                className="flex flex-col items-start gap-1 text-left"
              >
                <span
                  className={`h-1.5 w-full rounded-full transition-colors ${
                    active || passed
                      ? 'bg-accent'
                      : 'bg-slate-200 dark:bg-[#27323f]'
                  }`}
                />
                <span
                  className={`text-[11px] font-medium ${
                    active
                      ? 'text-accent'
                      : passed
                        ? 'text-slate-700 dark:text-slate-300'
                        : 'text-slate-400 dark:text-slate-500'
                  }`}
                >
                  {idx + 1}. {label}
                </span>
              </button>
            );
          })}
        </div>

        {/* Body */}
        <div className="ml-scroll flex-1 overflow-y-auto p-5 sm:p-6">
          {/* Step 1: Welcome */}
          {step === 0 && (
            <div className="space-y-5">
              <div className="rounded-2xl bg-gradient-to-br from-teal-500/12 via-emerald-500/8 to-transparent p-5 ring-1 ring-teal-500/20">
                <h3 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
                  欢迎来到 {appName}
                </h3>
                <p className="mt-1.5 text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                  这是一款注重隐私与沉浸感的跨端角色扮演工作台。应用默认保持干净空库，你可以自由接入自己的模型接口，并用三步完成初始化设置。
                </p>
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
                  <Cpu className="text-accent h-5 w-5" />
                  <h4 className="mt-2.5 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    多供应商自动容灾
                  </h4>
                  <p className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    支持 Gemini、OpenAI 兼容接口与本地 Ollama，限流或故障自动无缝切换。
                  </p>
                </div>

                <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
                  <Users className="text-accent h-5 w-5" />
                  <h4 className="mt-2.5 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    智能造卡与多分支
                  </h4>
                  <p className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    支持设定文档一键生成角色卡、SillyTavern V2 导入及多分支重新生成。
                  </p>
                </div>

                <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
                  <ShieldCheck className="text-accent h-5 w-5" />
                  <h4 className="mt-2.5 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    本地加密密钥库
                  </h4>
                  <p className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    对话记录与 API Key 均存储在本地加密库，完全由你掌控。
                  </p>
                </div>
              </div>
            </div>
          )}

          {/* Step 2: API Setup */}
          {step === 1 && (
            <div className="space-y-4">
              <div>
                <h3 className="text-base font-semibold text-slate-900 dark:text-slate-100">
                  连接你的首个模型供应商
                </h3>
                <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
                  选择常用模型预设并填入 API Key（本地 Ollama 可留空）；如果暂时只想先浏览界面，也可以跳过。
                </p>
              </div>

              {hasProviders && !showAddAnotherProvider ? (
                <div className="space-y-3">
                  <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-4">
                    <div className="flex items-center gap-2 text-xs font-semibold text-emerald-700 dark:text-emerald-300">
                      <CheckCircle2 className="h-4 w-4" />
                      <span>已配置 {providers.length} 个模型供应商节点</span>
                    </div>
                    <ul className="mt-2.5 space-y-1.5">
                      {providers.map((p) => (
                        <li
                          key={p.id}
                          className="flex items-center justify-between rounded-lg bg-white/80 px-3 py-1.5 text-xs text-slate-700 dark:bg-[#161d24] dark:text-slate-200"
                        >
                          <span className="font-medium">{p.name}</span>
                          <span className="font-mono text-[11px] text-slate-500 dark:text-slate-400">
                            {p.model}
                          </span>
                        </li>
                      ))}
                    </ul>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      onClick={() => setShowAddAnotherProvider(true)}
                      className="rounded-xl border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
                    >
                      再添加一个备用节点
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        onComplete();
                        onOpenApiSettings();
                      }}
                      className="text-accent px-2 py-1.5 text-xs font-medium hover:underline"
                    >
                      前往完整 API 设置 →
                    </button>
                  </div>
                </div>
              ) : (
                <form
                  id="onboarding-provider-form"
                  onSubmit={(e) => void handleSaveAndNext(e)}
                  className="space-y-3.5"
                >
                  <div className="flex flex-wrap gap-1.5">
                    {PROVIDER_PRESETS.map((preset) => (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() => applyPreset(preset.id)}
                        className={`rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors ${
                          presetId === preset.id
                            ? 'bg-accent text-white'
                            : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300 dark:hover:bg-white/10'
                        }`}
                      >
                        {preset.label}
                      </button>
                    ))}
                  </div>

                  <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                    <label className="space-y-1">
                      <span className="text-[11px] text-slate-500 dark:text-slate-400">
                        节点名称
                      </span>
                      <input
                        required
                        value={provName}
                        onChange={(e) => setProvName(e.target.value)}
                        placeholder="如 Gemini 主力节点"
                        className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-slate-500 dark:text-slate-400">
                        Model ID（逗号分隔可填多个）
                      </span>
                      <input
                        required
                        value={provModels}
                        onChange={(e) => setProvModels(e.target.value)}
                        placeholder="如 gemini-2.5-flash"
                        className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-slate-500 dark:text-slate-400">
                        Base URL
                      </span>
                      <input
                        required
                        value={provBaseUrl}
                        onChange={(e) => setProvBaseUrl(e.target.value)}
                        placeholder="https://..."
                        className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-slate-500 dark:text-slate-400">
                        API Key{currentPreset.requiresKey ? '' : '（本地可留空）'}
                      </span>
                      <div className="relative flex items-center">
                        <KeyRound className="pointer-events-none absolute left-3 h-3.5 w-3.5 text-slate-400" />
                        <input
                          type="password"
                          value={provApiKey}
                          onChange={(e) => setProvApiKey(e.target.value)}
                          placeholder={
                            currentPreset.requiresKey ? '输入 API Key' : '可留空'
                          }
                          className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] py-2 pl-8 pr-3 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
                        />
                      </div>
                    </label>
                  </div>

                  {providerError && (
                    <p className="text-xs text-rose-500">{providerError}</p>
                  )}

                  {testResult && (
                    <div
                      className={`flex items-center gap-2 rounded-xl px-3 py-2 text-xs ${
                        testResult.ok
                          ? 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
                          : 'bg-rose-500/10 text-rose-700 dark:text-rose-300'
                      }`}
                    >
                      {testResult.ok ? (
                        <CheckCircle2 className="h-4 w-4 shrink-0" />
                      ) : (
                        <XCircle className="h-4 w-4 shrink-0" />
                      )}
                      <span>
                        {testResult.message} ({testResult.latencyMs}ms)
                      </span>
                    </div>
                  )}

                  <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                    <button
                      type="button"
                      disabled={testing}
                      onClick={() => void handleTest()}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-50 dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
                    >
                      {testing ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Sliders className="h-3.5 w-3.5" />
                      )}
                      <span>测试连接</span>
                    </button>

                    <div className="flex items-center gap-2">
                      {hasProviders && (
                        <button
                          type="button"
                          onClick={() => setShowAddAnotherProvider(false)}
                          className="rounded-xl px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
                        >
                          取消添加
                        </button>
                      )}
                      <button
                        type="submit"
                        disabled={savingProvider}
                        className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                      >
                        {savingProvider && (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        )}
                        <span>保存并继续</span>
                      </button>
                    </div>
                  </div>
                </form>
              )}
            </div>
          )}

          {/* Step 3: Character Setup */}
          {step === 2 && (
            <div className="space-y-4">
              <div>
                <h3 className="text-base font-semibold text-slate-900 dark:text-slate-100">
                  创建或导入第一位角色
                </h3>
                <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
                  选一种你喜欢的方式创建角色卡；创建弹窗将在主工作区打开，完成后可随时回来继续对话。
                </p>
              </div>

              {hasCharacters && (
                <div className="flex items-center gap-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                  <CheckCircle2 className="h-4 w-4 shrink-0" />
                  <span>当前已拥有 {characters.length} 位角色，你可以直接进入下一步开始对话。</span>
                </div>
              )}

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('agent')}
                  className="flex flex-col items-start rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA] p-4 text-left transition-colors hover:border-teal-500/50 hover:bg-white dark:border-[#27323f] dark:bg-[#1f2933] dark:hover:bg-[#161d24]"
                >
                  <div className="bg-accent-soft text-accent flex h-9 w-9 items-center justify-center rounded-xl">
                    <Sparkles className="h-4 w-4" />
                  </div>
                  <span className="mt-3 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    AI 文档智能造卡
                  </span>
                  <span className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    粘贴人设草稿或上传 Markdown，自动提炼人设、开场白与世界书。
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('import')}
                  className="flex flex-col items-start rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA] p-4 text-left transition-colors hover:border-teal-500/50 hover:bg-white dark:border-[#27323f] dark:bg-[#1f2933] dark:hover:bg-[#161d24]"
                >
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-500/12 text-sky-600 dark:text-sky-400">
                    <Upload className="h-4 w-4" />
                  </div>
                  <span className="mt-3 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    导入 SillyTavern 卡
                  </span>
                  <span className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    支持 PNG 角色卡与 JSON V2 格式一键导入并微调。
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('manual')}
                  className="flex flex-col items-start rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA] p-4 text-left transition-colors hover:border-teal-500/50 hover:bg-white dark:border-[#27323f] dark:bg-[#1f2933] dark:hover:bg-[#161d24]"
                >
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
                    <Pencil className="h-4 w-4" />
                  </div>
                  <span className="mt-3 text-xs font-semibold text-slate-900 dark:text-slate-100">
                    手动创建角色
                  </span>
                  <span className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    自由编写头像、系统提示词、外貌标签与专属开场白。
                  </span>
                </button>
              </div>
            </div>
          )}

          {/* Step 4: Ready & Tips */}
          {step === 3 && (
            <div className="space-y-4">
              <div>
                <h3 className="text-base font-semibold text-slate-900 dark:text-slate-100">
                  准备就绪，随时开始
                </h3>
                <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
                  以下为当前配置状态与常用交互技巧，之后也可在「设置 → 通用」重新打开本引导。
                </p>
              </div>

              <div className="space-y-2 rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
                <div className="flex items-center justify-between text-xs">
                  <span className="text-slate-700 dark:text-slate-200">模型供应商</span>
                  <span
                    className={`font-medium ${
                      hasProviders
                        ? 'text-emerald-600 dark:text-emerald-400'
                        : 'text-amber-600 dark:text-amber-400'
                    }`}
                  >
                    {hasProviders
                      ? `已配置 ${providers.length} 个节点`
                      : '未配置（可先用本地预览或稍后配置）'}
                  </span>
                </div>
                <div className="flex items-center justify-between text-xs">
                  <span className="text-slate-700 dark:text-slate-200">角色库</span>
                  <span
                    className={`font-medium ${
                      hasCharacters
                        ? 'text-emerald-600 dark:text-emerald-400'
                        : 'text-amber-600 dark:text-amber-400'
                    }`}
                  >
                    {hasCharacters ? `已创建 ${characters.length} 位角色` : '暂无角色'}
                  </span>
                </div>
                <div className="flex items-center justify-between text-xs">
                  <span className="text-slate-700 dark:text-slate-200">
                    多模态生图与密钥保护
                  </span>
                  <span className="text-slate-500 dark:text-slate-400">
                    可在设置中按需启用
                  </span>
                </div>
              </div>

              <div className="space-y-2">
                <div className="flex items-start gap-2.5 rounded-xl border border-[#E5E7EB] p-3 text-xs dark:border-[#27323f]">
                  <Terminal className="text-accent mt-0.5 h-4 w-4 shrink-0" />
                  <div>
                    <span className="font-semibold text-slate-800 dark:text-slate-100">
                      输入框输入 <code className="rounded bg-slate-100 px-1 dark:bg-white/10">/</code> 呼出快捷指令
                    </span>
                    <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                      快速触发场景插画、剧情画廊 PV 或切换模型节点。
                    </p>
                  </div>
                </div>

                <div className="flex items-start gap-2.5 rounded-xl border border-[#E5E7EB] p-3 text-xs dark:border-[#27323f]">
                  <GitBranch className="text-accent mt-0.5 h-4 w-4 shrink-0" />
                  <div>
                    <span className="font-semibold text-slate-800 dark:text-slate-100">
                      支持多分支重写与消息编辑
                    </span>
                    <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                      对不满意的回复可随时重新生成新分支，或切换高档模型补强。
                    </p>
                  </div>
                </div>

                <div className="flex items-start gap-2.5 rounded-xl border border-[#E5E7EB] p-3 text-xs dark:border-[#27323f]">
                  <UserPlus className="text-accent mt-0.5 h-4 w-4 shrink-0" />
                  <div>
                    <span className="font-semibold text-slate-800 dark:text-slate-100">
                      右上角详情抽屉管理用户人设
                    </span>
                    <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                      每段对话可单独设定你在剧情中的身份与低档模型强化指令。
                    </p>
                  </div>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E5E7EB] bg-[#F7F8FA] px-5 py-3.5 dark:border-[#27323f] dark:bg-[#11171e]">
          {step === 0 ? (
            <button
              type="button"
              onClick={onComplete}
              className="rounded-xl px-3 py-1.5 text-xs font-medium text-slate-500 hover:bg-slate-200/70 dark:text-slate-400 dark:hover:bg-white/10"
            >
              跳过引导
            </button>
          ) : (
            <button
              type="button"
              onClick={() => setStep((s) => Math.max(0, s - 1))}
              className="inline-flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-white/10"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              <span>上一步</span>
            </button>
          )}

          <div className="flex items-center gap-2">
            {step === 0 && (
              <button
                type="button"
                onClick={() => setStep(1)}
                className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
              >
                <span>开始快速配置</span>
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            )}

            {step === 1 && (
              <>
                <button
                  type="button"
                  onClick={() => setStep(2)}
                  className="rounded-xl px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-white/10"
                >
                  {hasProviders && !showAddAnotherProvider ? '下一步' : '暂不配置，跳过'}
                </button>
                {hasProviders && !showAddAnotherProvider && (
                  <button
                    type="button"
                    onClick={() => setStep(2)}
                    className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
                  >
                    <span>继续创建角色</span>
                    <ArrowRight className="h-3.5 w-3.5" />
                  </button>
                )}
              </>
            )}

            {step === 2 && (
              <button
                type="button"
                onClick={() => setStep(3)}
                className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
              >
                <span>{hasCharacters ? '下一步' : '稍后创建，下一步'}</span>
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            )}

            {step === 3 && (
              <>
                {!hasCharacters && (
                  <button
                    type="button"
                    onClick={() => onLaunchCharacterCreator('agent')}
                    className="rounded-xl border border-[#E5E7EB] bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 dark:border-[#343840] dark:bg-[#1f2933] dark:text-slate-200"
                  >
                    去创建第一位角色
                  </button>
                )}
                {hasCharacters ? (
                  <button
                    type="button"
                    disabled={startingChat}
                    onClick={async () => {
                      setStartingChat(true);
                      try {
                        await onStartChatWithCharacter(characters[0].id);
                        onComplete();
                      } finally {
                        setStartingChat(false);
                      }
                    }}
                    className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white disabled:opacity-50"
                  >
                    <MessageCircle className="h-3.5 w-3.5" />
                    <span>立即与「{characters[0].name}」开始对话</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={onComplete}
                    className="bg-accent rounded-xl px-4 py-2 text-xs font-medium text-white"
                  >
                    完成并进入主界面
                  </button>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
