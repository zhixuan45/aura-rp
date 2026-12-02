import {
  ArrowDown,
  ArrowUp,
  Bell,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Compass,
  Cpu,
  Download,
  Film,
  FolderOpen,
  HardDrive,
  Info,
  Keyboard,
  KeyRound,
  Loader2,
  Palette,
  Plus,
  RefreshCw,
  Settings2,
  Shield,
  Sliders,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import {
  effectiveModels,
  hasDemoApiKey,
  isTauriRuntime,
  testProviderConnection,
} from '../services/tauriBridge';
import type {
  AccentTheme,
  AppSettings,
  LayoutMode,
  MediaProviderConfig,
  PlatformInfo,
  ProviderConfig,
  ProviderKind,
  ProviderTestResult,
  ThemePreference,
} from '../types/models';
import { ConsistencyWorkflowPanel } from './ConsistencyWorkflowPanel';
import { getLocalizedAppName } from '../utils/appBrand';
import { MediaProvidersSection } from './MediaProvidersSection';
import { ModelTierRoutingPanel } from './ModelTierRoutingPanel';
import { ProviderModelsRow } from './ProviderModelsRow';
import { VaultSecurityPanel } from './VaultSecurityPanel';

export type SettingsCategory =
  | 'general'
  | 'api'
  | 'notifications'
  | 'storage'
  | 'shortcuts'
  | 'security'
  | 'sync'
  | 'palette'
  | 'about';

interface SettingsViewProps {
  settings: AppSettings;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  providers: ProviderConfig[];
  mediaProviders: MediaProviderConfig[];
  platform: PlatformInfo | null;
  initialCategory?: SettingsCategory;
  onSaveProvider: (config: ProviderConfig, apiKey?: string) => Promise<void>;
  onDeleteProvider: (providerId: string) => Promise<void>;
  onMoveProviderPriority: (providerId: string, direction: 'up' | 'down') => Promise<void>;
  onSaveMediaProvider: (config: MediaProviderConfig, apiKey?: string) => Promise<void>;
  onDeleteMediaProvider: (providerId: string) => Promise<void>;
  onMoveMediaProviderPriority: (providerId: string, direction: 'up' | 'down') => Promise<void>;
  onExportBackup: () => void;
  onOpenOnboarding?: () => void;
  onShowToast: (msg: string) => void;
}

const CATEGORIES: Array<{
  id: SettingsCategory;
  label: string;
  icon: typeof Settings2;
}> = [
  { id: 'general', label: '通用', icon: Settings2 },
  { id: 'api', label: 'API 设置', icon: Cpu },
  { id: 'notifications', label: '消息通知', icon: Bell },
  { id: 'storage', label: '存储管理', icon: HardDrive },
  { id: 'shortcuts', label: '快捷键', icon: Keyboard },
  { id: 'security', label: '权限与安全', icon: Shield },
  { id: 'sync', label: '多端同步', icon: RefreshCw },
  { id: 'palette', label: '主题调色盘', icon: Palette },
  { id: 'about', label: `关于 ${getLocalizedAppName()}`, icon: Info },
];

const ACCENT_THEMES: Array<{
  id: AccentTheme;
  name: string;
  desc: string;
  swatch: string;
  secondary: string;
}> = [
  {
    id: 'teal',
    name: '翡翠青 (默认)',
    desc: '清新克制 · 日夜通用',
    swatch: '#0D9488',
    secondary: '#10B981',
  },
  {
    id: 'qqBlue',
    name: 'QQ 蔚蓝',
    desc: '经典桌面通讯质感',
    swatch: '#0099FF',
    secondary: '#38BDF8',
  },
  {
    id: 'violet',
    name: '暮光紫',
    desc: '夜间沉浸剧情氛围',
    swatch: '#7C3AED',
    secondary: '#A78BFA',
  },
  {
    id: 'amber',
    name: '琥珀橙',
    desc: '暖意咖啡馆灯影',
    swatch: '#D97706',
    secondary: '#F59E0B',
  },
];

export function SettingsView({
  settings,
  onUpdateSettings,
  providers,
  mediaProviders,
  platform,
  initialCategory = 'general',
  onSaveProvider,
  onDeleteProvider,
  onMoveProviderPriority,
  onSaveMediaProvider,
  onDeleteMediaProvider,
  onMoveMediaProviderPriority,
  onExportBackup,
  onOpenOnboarding,
  onShowToast,
}: SettingsViewProps) {
  const [activeCategory, setActiveCategory] = useState<SettingsCategory>(initialCategory);
  const [mobileDetailOpen, setMobileDetailOpen] = useState(false);

  // API Studio states
  const [addingProvider, setAddingProvider] = useState(false);
  const [newProvPreset, setNewProvPreset] = useState<'gemini' | 'openai' | 'ollama'>('openai');
  const [newProvName, setNewProvName] = useState('');
  const [newProvBaseUrl, setNewProvBaseUrl] = useState('https://api.openai.com/v1');
  const [newProvModel, setNewProvModel] = useState('gpt-4o-mini');
  const [newProvApiKey, setNewProvApiKey] = useState('');

  const [editingKeyId, setEditingKeyId] = useState<string | null>(null);
  const [keyDraft, setKeyDraft] = useState('');
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, ProviderTestResult>>({});
  const [cacheCleared, setCacheCleared] = useState(false);

  useEffect(() => {
    setActiveCategory(initialCategory);
    if (initialCategory !== 'general') {
      setMobileDetailOpen(true);
    }
  }, [initialCategory]);

  const sortedProviders = [...providers].sort((a, b) => a.priority - b.priority);
  const currentCategoryLabel =
    CATEGORIES.find((c) => c.id === activeCategory)?.label ?? '通用';

  const applyPreset = (preset: 'gemini' | 'openai' | 'ollama') => {
    setNewProvPreset(preset);
    if (preset === 'gemini') {
      setNewProvName('Gemini 2.5 Flash');
      setNewProvBaseUrl('https://generativelanguage.googleapis.com');
      setNewProvModel('gemini-2.5-flash');
    } else if (preset === 'ollama') {
      setNewProvName('本地 Ollama');
      setNewProvBaseUrl('http://127.0.0.1:11434/v1');
      setNewProvModel('qwen2.5:14b');
    } else {
      setNewProvName('OpenAI 兼容节点');
      setNewProvBaseUrl('https://api.openai.com/v1');
      setNewProvModel('gpt-4o-mini');
    }
  };

  const handleCreateProvider = async (e: React.FormEvent) => {
    e.preventDefault();
    const parsedModels = newProvModel
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!newProvName.trim() || parsedModels.length === 0) return;
    const kind: ProviderKind = newProvPreset === 'gemini' ? 'gemini' : 'openAiCompat';
    const nextPriority =
      providers.reduce((max, p) => Math.max(max, p.priority), 0) + 1;
    const config: ProviderConfig = {
      id: `prov-${Date.now()}`,
      name: newProvName.trim(),
      kind,
      baseUrl: newProvBaseUrl.trim(),
      model: parsedModels[0],
      models: parsedModels,
      rpmLimit: 60,
      tpmLimit: 120000,
      rpdLimit: 0,
      modelRateLimits: {},
      safetyBlockNone: kind === 'gemini',
      priority: nextPriority,
      enabled: true,
    };
    await onSaveProvider(config, newProvApiKey || undefined);
    setAddingProvider(false);
    setNewProvApiKey('');
  };

  const handleTestProvider = async (prov: ProviderConfig) => {
    setTestingId(prov.id);
    try {
      const pendingKey = editingKeyId === prov.id ? keyDraft : undefined;
      const res = await testProviderConnection(prov, pendingKey);
      setTestResults((prev) => ({ ...prev, [prov.id]: res }));
    } finally {
      setTestingId(null);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-1 overflow-hidden bg-[#F2F3F5] dark:bg-[#141619]">
      {/* Left QQ NT Category Sidebar (always visible on md+, master list on mobile) */}
      <aside
        aria-label="设置分类"
        className={`${
          mobileDetailOpen ? 'hidden md:flex' : 'flex'
        } pt-safe w-full md:w-[212px] shrink-0 flex-col border-r border-[#E5E7EB] bg-[#F7F8FA] dark:border-[#25282e] dark:bg-[#18191c]`}
      >
        <div className="px-4 pb-2 pt-4 md:hidden">
          <h1 className="text-base font-semibold text-slate-900 dark:text-slate-100">
            设置
          </h1>
        </div>

        <nav className="ml-scroll flex-1 space-y-1 overflow-y-auto px-2.5 py-3">
          {CATEGORIES.map(({ id, label, icon: Icon }) => {
            const active = activeCategory === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setActiveCategory(id);
                  setMobileDetailOpen(true);
                }}
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2.5 text-[13.5px] transition-colors ${
                  active
                    ? 'bg-white font-medium text-slate-900 shadow-xs dark:bg-[#2b2e34] dark:text-white'
                    : 'text-slate-600 hover:bg-black/5 hover:text-slate-900 dark:text-slate-300 dark:hover:bg-white/5 dark:hover:text-white'
                }`}
              >
                <div className="flex items-center gap-2.5">
                  <Icon
                    className={`h-4 w-4 ${active ? 'text-accent' : 'opacity-75'}`}
                    strokeWidth={1.85}
                  />
                  <span>{label}</span>
                </div>
                <ChevronRight className="h-4 w-4 text-slate-400 md:hidden" />
              </button>
            );
          })}
        </nav>
      </aside>

      {/* Right Detail Content */}
      <main
        className={`${
          mobileDetailOpen ? 'flex' : 'hidden md:flex'
        } min-w-0 flex-1 flex-col overflow-hidden`}
      >
        {/* Mobile Back Header */}
        <div className="pt-safe flex shrink-0 items-center gap-2 border-b border-[#E5E7EB] bg-white px-3 py-2.5 md:hidden dark:border-[#25282e] dark:bg-[#18191c]">
          <button
            type="button"
            onClick={() => setMobileDetailOpen(false)}
            className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
          >
            <ChevronLeft className="h-5 w-5" />
          </button>
          <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
            {currentCategoryLabel}
          </h2>
        </div>

        <div className="ml-scroll flex-1 overflow-y-auto px-4 py-5 md:px-8 md:py-6">
          <div className="mx-auto max-w-3xl space-y-5">
            <h1 className="hidden text-lg font-semibold text-slate-900 md:block dark:text-slate-100">
              {currentCategoryLabel}
            </h1>

            {/* 1. 通用 */}
            {activeCategory === 'general' && (
              <div className="space-y-5">
                {/* 界面模式 */}
                <div>
                  <SectionTitle>界面模式</SectionTitle>
                  <SettingsCard className="p-4">
                    <div className="flex flex-wrap gap-4">
                      <ModePreviewCard
                        selected={settings.layoutMode === 'efficiency'}
                        label="效率模式"
                        hint="三栏宽屏"
                        onClick={() =>
                          onUpdateSettings({ layoutMode: 'efficiency' as LayoutMode })
                        }
                        variant="efficiency"
                      />
                      <ModePreviewCard
                        selected={settings.layoutMode === 'classic'}
                        label="经典模式"
                        hint="紧凑对话"
                        onClick={() =>
                          onUpdateSettings({ layoutMode: 'classic' as LayoutMode })
                        }
                        variant="classic"
                      />
                    </div>
                  </SettingsCard>
                </div>

                {/* 外观设置 */}
                <div>
                  <SectionTitle>外观设置</SectionTitle>
                  <SettingsCard className="p-4">
                    <div className="flex flex-wrap gap-4">
                      <ThemePreviewCard
                        selected={settings.themePreference === 'light'}
                        label="白天"
                        variant="light"
                        onClick={() =>
                          onUpdateSettings({ themePreference: 'light' as ThemePreference })
                        }
                      />
                      <ThemePreviewCard
                        selected={settings.themePreference === 'dark'}
                        label="夜间"
                        variant="dark"
                        onClick={() =>
                          onUpdateSettings({ themePreference: 'dark' as ThemePreference })
                        }
                      />
                      <ThemePreviewCard
                        selected={settings.themePreference === 'system'}
                        label="跟随系统"
                        variant="system"
                        onClick={() =>
                          onUpdateSettings({ themePreference: 'system' as ThemePreference })
                        }
                      />
                    </div>
                    <button
                      type="button"
                      onClick={() => setActiveCategory('palette')}
                      className="text-accent mt-3.5 inline-block text-xs font-medium hover:underline"
                    >
                      切换色彩主题
                    </button>
                  </SettingsCard>
                </div>

                {/* 聊天 */}
                <div>
                  <SectionTitle>聊天</SectionTitle>
                  <SettingsCard>
                    <SettingRow label="发送消息">
                      <select
                        value={settings.sendKey}
                        onChange={(e) =>
                          onUpdateSettings({
                            sendKey: e.target.value as AppSettings['sendKey'],
                          })
                        }
                        className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                      >
                        <option value="enter">Enter</option>
                        <option value="ctrlEnter">Ctrl + Enter</option>
                      </select>
                    </SettingRow>

                    <SettingRow
                      label="双击会话打开独立窗口"
                      subtitle="仅效率模式生效"
                    >
                      <ToggleSwitch
                        checked={settings.doubleClickSeparateWindow}
                        onChange={(v) =>
                          onUpdateSettings({ doubleClickSeparateWindow: v })
                        }
                      />
                    </SettingRow>

                    <SettingRow label="打开新聊天窗口的方式">
                      <select
                        value={settings.newWindowBehavior}
                        onChange={(e) =>
                          onUpdateSettings({
                            newWindowBehavior: e.target.value as 'merge' | 'separate',
                          })
                        }
                        className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                      >
                        <option value="merge">自动合并窗口</option>
                        <option value="separate">独立窗口</option>
                      </select>
                    </SettingRow>

                    <SettingRow label="根据对话情绪推荐生成插画">
                      <ToggleSwitch
                        checked={settings.autoSuggestIllustration}
                        onChange={(v) =>
                          onUpdateSettings({ autoSuggestIllustration: v })
                        }
                      />
                    </SettingRow>

                    <SettingRow label={'使用 "/" 快捷打开'}>
                      <ToggleSwitch
                        checked={settings.slashShortcutEnabled}
                        onChange={(v) =>
                          onUpdateSettings({ slashShortcutEnabled: v })
                        }
                      />
                    </SettingRow>

                    <SettingRow label="- 指令内容" last>
                      <select
                        value={settings.slashCommandScope}
                        onChange={(e) =>
                          onUpdateSettings({
                            slashCommandScope: e.target.value as 'roleplay' | 'system',
                          })
                        }
                        className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                      >
                        <option value="roleplay">角色 / 剧情指令</option>
                        <option value="system">系统指令</option>
                      </select>
                    </SettingRow>
                  </SettingsCard>
                </div>

                {/* 文件 */}
                <div>
                  <SectionTitle>文件</SectionTitle>
                  <SettingsCard>
                    <SettingRow
                      label="剧情插画与 PV 自动归档位置"
                      subtitle={
                        platform?.isMobile
                          ? '/data/user/0/com.mellowlight.app/files/media/'
                          : 'AppLocalData\\mellowlight\\media\\'
                      }
                      last={!onOpenOnboarding}
                    >
                      <span className="inline-flex items-center gap-1 rounded-lg bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                        <FolderOpen className="h-3.5 w-3.5" />
                        <span>自动管理</span>
                      </span>
                    </SettingRow>
                    {onOpenOnboarding && (
                      <SettingRow
                        label="新手引导"
                        subtitle="重新查看模型配置、角色创建与快捷操作指南"
                        last
                      >
                        <button
                          type="button"
                          onClick={onOpenOnboarding}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-200"
                        >
                          <Compass className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
                          <span>重新打开引导</span>
                        </button>
                      </SettingRow>
                    )}
                  </SettingsCard>
                </div>
              </div>
            )}

            {/* 2. API 设置 */}
            {activeCategory === 'api' && (
              <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <SectionTitle className="mb-0">供应商列表</SectionTitle>
                    <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
                      按序号顺序请求，遇到限流或超时自动无缝切换下一个供应商
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => setAddingProvider((v) => !v)}
                    className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    <span>添加供应商</span>
                  </button>
                </div>

                {/* Inline Add Provider Panel */}
                {addingProvider && (
                  <SettingsCard className="p-4">
                    <form onSubmit={handleCreateProvider} className="space-y-3">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs font-semibold text-slate-800 dark:text-slate-100">
                          新增供应商
                        </span>
                        <div className="flex gap-1.5">
                          {(
                            [
                              { id: 'gemini', label: 'Gemini 原生' },
                              { id: 'openai', label: 'OpenAI 兼容' },
                              { id: 'ollama', label: '本地 Ollama' },
                            ] as const
                          ).map((preset) => (
                            <button
                              key={preset.id}
                              type="button"
                              onClick={() => applyPreset(preset.id)}
                              className={`rounded-lg px-2.5 py-1 text-[11px] font-medium ${
                                newProvPreset === preset.id
                                  ? 'bg-accent text-white'
                                  : 'bg-[#F7F8FA] text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300'
                              }`}
                            >
                              {preset.label}
                            </button>
                          ))}
                        </div>
                      </div>

                      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                        <input
                          required
                          value={newProvName}
                          onChange={(e) => setNewProvName(e.target.value)}
                          placeholder="显示名称，如 DeepSeek V3"
                          className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                        />
                        <input
                          required
                          value={newProvModel}
                          onChange={(e) => setNewProvModel(e.target.value)}
                          placeholder="Model ID（支持逗号分隔多个，如 gemini-2.5-pro, gemini-2.5-flash）"
                          className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                        />
                        <input
                          required
                          value={newProvBaseUrl}
                          onChange={(e) => setNewProvBaseUrl(e.target.value)}
                          placeholder="Base URL"
                          className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                        />
                        <input
                          type="password"
                          value={newProvApiKey}
                          onChange={(e) => setNewProvApiKey(e.target.value)}
                          placeholder="API Key（本地 Ollama 可留空）"
                          className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                        />
                      </div>

                      <div className="flex justify-end gap-2">
                        <button
                          type="button"
                          onClick={() => setAddingProvider(false)}
                          className="rounded-lg px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
                        >
                          取消
                        </button>
                        <button
                          type="submit"
                          className="bg-accent rounded-lg px-3.5 py-1.5 text-xs font-medium text-white"
                        >
                          添加到供应商列表
                        </button>
                      </div>
                    </form>
                  </SettingsCard>
                )}

                {/* Provider Cards */}
                <div className="space-y-3">
                  {sortedProviders.length === 0 && !addingProvider ? (
                    <SettingsCard className="border-dashed p-6 text-center">
                      <Cpu className="mx-auto h-7 w-7 text-slate-400" />
                      <p className="mt-2.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
                        尚未配置任何模型供应商
                      </p>
                      <p className="mt-1 text-[11.5px] text-slate-500 dark:text-slate-400">
                        添加 Gemini、OpenAI 兼容接口或本地 Ollama 节点后即可开启实时 AI 对话。
                      </p>
                      <button
                        type="button"
                        onClick={() => {
                          applyPreset('gemini');
                          setAddingProvider(true);
                        }}
                        className="bg-accent mt-4 inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
                      >
                        <Plus className="h-3.5 w-3.5" />
                        <span>添加第一个供应商</span>
                      </button>
                    </SettingsCard>
                  ) : (
                    sortedProviders.map((prov, index) => {
                    const isGemini = prov.kind === 'gemini';
                    const isEditingKey = editingKeyId === prov.id;
                    const isKeyConfigured = !isTauriRuntime()
                      ? hasDemoApiKey(prov.id)
                      : true;
                    const testResult = testResults[prov.id];
                    const isTesting = testingId === prov.id;

                    return (
                      <SettingsCard key={prov.id} className="p-4">
                        <div className="flex flex-wrap items-center justify-between gap-3">
                          <div className="flex items-center gap-3">
                            <span className="bg-accent-soft text-accent flex h-7 w-7 items-center justify-center rounded-lg text-xs font-bold">
                              {index + 1}
                            </span>
                            <div>
                              <div className="flex flex-wrap items-center gap-2">
                                <span
                                  className={`h-2 w-2 rounded-full ${
                                    prov.enabled ? 'bg-emerald-500' : 'bg-slate-400'
                                  }`}
                                />
                                <span className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                                  {prov.name}
                                </span>
                                {isGemini && prov.safetyBlockNone && (
                                  <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10.5px] font-medium text-emerald-700 dark:text-emerald-300">
                                    BLOCK_NONE
                                  </span>
                                )}
                                {testResult && (
                                  <span
                                    className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium ${
                                      testResult.ok
                                        ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                                        : 'bg-rose-500/12 text-rose-700 dark:text-rose-300'
                                    }`}
                                  >
                                    {testResult.ok ? (
                                      <CheckCircle2 className="h-3 w-3" />
                                    ) : (
                                      <XCircle className="h-3 w-3" />
                                    )}
                                    <span>{testResult.latencyMs}ms</span>
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>

                          <div className="flex items-center gap-1.5">
                            <button
                              type="button"
                              disabled={isTesting}
                              onClick={() => void handleTestProvider(prov)}
                              className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1 text-[11.5px] font-medium text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-50 dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
                            >
                              {isTesting ? (
                                <Loader2 className="h-3 w-3 animate-spin" />
                              ) : (
                                <Sliders className="h-3 w-3" />
                              )}
                              <span>测试连接</span>
                            </button>
                            <button
                              type="button"
                              disabled={index === 0}
                              onClick={() => void onMoveProviderPriority(prov.id, 'up')}
                              title="上移优先级"
                              className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-500 hover:bg-[#F7F8FA] disabled:opacity-30 dark:border-[#343840] dark:hover:bg-white/5"
                            >
                              <ArrowUp className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              disabled={index === sortedProviders.length - 1}
                              onClick={() => void onMoveProviderPriority(prov.id, 'down')}
                              title="下移优先级"
                              className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-500 hover:bg-[#F7F8FA] disabled:opacity-30 dark:border-[#343840] dark:hover:bg-white/5"
                            >
                              <ArrowDown className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              onClick={() => void onDeleteProvider(prov.id)}
                              title="删除供应商节点"
                              aria-label={`删除 ${prov.name}`}
                              className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-400 hover:border-rose-200 hover:bg-rose-50 hover:text-rose-600 dark:border-[#343840] dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
                            <ToggleSwitch
                              checked={prov.enabled}
                              onChange={() =>
                                void onSaveProvider({ ...prov, enabled: !prov.enabled })
                              }
                            />
                          </div>
                        </div>

                        {testResult && (
                          <div
                            className={`mt-2.5 rounded-xl px-3 py-1.5 text-[11.5px] ${
                              testResult.ok
                                ? 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
                                : 'bg-rose-500/10 text-rose-700 dark:text-rose-300'
                            }`}
                          >
                            {testResult.message}
                          </div>
                        )}

                        {/* Editable Base URL & Interactive Multi-Model Pills */}
                        <div className="mt-3 space-y-2.5">
                          <label className="block">
                            <span className="mb-1 block text-[11px] text-slate-400">
                              Base URL
                            </span>
                            <input
                              defaultValue={prov.baseUrl}
                              onBlur={(e) => {
                                const val = e.target.value.trim();
                                if (val && val !== prov.baseUrl) {
                                  void onSaveProvider({ ...prov, baseUrl: val });
                                }
                              }}
                              className="w-full rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                            />
                          </label>

                          <ProviderModelsRow
                            models={effectiveModels(prov)}
                            activeModel={prov.model}
                            enableRateLimitCard
                            defaultRateLimit={{
                              rpmLimit: prov.rpmLimit,
                              tpmLimit: prov.tpmLimit,
                              rpdLimit: prov.rpdLimit ?? 0,
                            }}
                            modelRateLimits={prov.modelRateLimits}
                            onUpdateModelRateLimit={(modelId, limit) => {
                              const nextLimits = { ...(prov.modelRateLimits ?? {}) };
                              if (limit === null) {
                                delete nextLimits[modelId];
                              } else {
                                nextLimits[modelId] = limit;
                              }
                              void onSaveProvider({
                                ...prov,
                                modelRateLimits: nextLimits,
                              });
                            }}
                            onSelectModel={(modelId) => {
                              if (modelId !== prov.model) {
                                void onSaveProvider({ ...prov, model: modelId });
                              }
                            }}
                            onAddModel={(modelId) => {
                              const list = effectiveModels(prov);
                              if (list.includes(modelId)) {
                                void onSaveProvider({ ...prov, model: modelId });
                                return;
                              }
                              void onSaveProvider({
                                ...prov,
                                models: [...list, modelId],
                              });
                            }}
                            onRemoveModel={(modelId) => {
                              const remaining = effectiveModels(prov).filter(
                                (m) => m !== modelId,
                              );
                              if (remaining.length === 0) return;
                              const nextLimits = { ...(prov.modelRateLimits ?? {}) };
                              delete nextLimits[modelId];
                              void onSaveProvider({
                                ...prov,
                                model:
                                  prov.model === modelId
                                    ? remaining[0]
                                    : prov.model,
                                models: remaining,
                                modelRateLimits: nextLimits,
                              });
                            }}
                          />
                        </div>

                        {/* RPM / TPM / RPD / BLOCK_NONE / Key */}
                        <div className="mt-3 flex flex-wrap items-center gap-3 border-t border-[#E5E7EB] pt-3 text-xs dark:border-[#2e3239]">
                          <label className="flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
                            <span>默认 RPM</span>
                            <input
                              type="number"
                              min={0}
                              defaultValue={prov.rpmLimit}
                              onBlur={(e) => {
                                const v = Number.parseInt(e.target.value, 10);
                                if (Number.isFinite(v) && v >= 0 && v !== prov.rpmLimit) {
                                  void onSaveProvider({ ...prov, rpmLimit: v });
                                }
                              }}
                              className="w-16 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2 py-1 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                            />
                          </label>

                          <label className="flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
                            <span>默认 TPM</span>
                            <input
                              type="number"
                              min={0}
                              defaultValue={prov.tpmLimit}
                              onBlur={(e) => {
                                const v = Number.parseInt(e.target.value, 10);
                                if (Number.isFinite(v) && v >= 0 && v !== prov.tpmLimit) {
                                  void onSaveProvider({ ...prov, tpmLimit: v });
                                }
                              }}
                              className="w-22 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2 py-1 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                            />
                          </label>

                          <label className="flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
                            <span>默认 RPD</span>
                            <input
                              type="number"
                              min={0}
                              defaultValue={prov.rpdLimit ?? 0}
                              title="每日请求上限（0 表示不限）"
                              onBlur={(e) => {
                                const v = Number.parseInt(e.target.value, 10);
                                const cur = prov.rpdLimit ?? 0;
                                if (Number.isFinite(v) && v >= 0 && v !== cur) {
                                  void onSaveProvider({ ...prov, rpdLimit: v });
                                }
                              }}
                              className="w-18 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2 py-1 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                            />
                          </label>

                          {isGemini && (
                            <button
                              type="button"
                              onClick={() =>
                                void onSaveProvider({
                                  ...prov,
                                  safetyBlockNone: !prov.safetyBlockNone,
                                })
                              }
                              className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium ${
                                prov.safetyBlockNone
                                  ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                                  : 'bg-[#F7F8FA] text-slate-500 dark:bg-[#2b2e34] dark:text-slate-400'
                              }`}
                            >
                              <Shield className="h-3.5 w-3.5" />
                              <span>
                                BLOCK_NONE {prov.safetyBlockNone ? '已开启' : '已关闭'}
                              </span>
                            </button>
                          )}

                          <button
                            type="button"
                            onClick={() => {
                              setEditingKeyId(isEditingKey ? null : prov.id);
                              setKeyDraft('');
                            }}
                            className="text-accent ml-auto inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/5"
                          >
                            <KeyRound className="h-3.5 w-3.5" />
                            <span>{isKeyConfigured ? '更新 API Key' : '配置 API Key'}</span>
                          </button>
                        </div>

                        {isEditingKey && (
                          <div className="mt-3 flex items-center gap-2">
                            <input
                              type="password"
                              value={keyDraft}
                              onChange={(e) => setKeyDraft(e.target.value)}
                              placeholder={`输入 ${prov.name} API Key（写入应用内加密密钥库）`}
                              className="flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                            />
                            <button
                              type="button"
                              onClick={async () => {
                                await onSaveProvider(prov, keyDraft);
                                setEditingKeyId(null);
                                setKeyDraft('');
                              }}
                              className="bg-accent inline-flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
                            >
                              <Check className="h-3.5 w-3.5" />
                              <span>保存</span>
                            </button>
                          </div>
                        )}
                      </SettingsCard>
                    );
                  })
                  )}
                </div>

                {/* 高/低两档模型分层路由 */}
                <ModelTierRoutingPanel
                  providers={providers}
                  onSaveProvider={onSaveProvider}
                  onShowToast={onShowToast}
                />

                {/* 跨模型一致性工作流 */}
                <ConsistencyWorkflowPanel providers={providers} />

                {/* 故障转移触发条件 */}
                <div>
                  <SectionTitle>自动容灾触发条件</SectionTitle>
                  <SettingsCard>
                    <SettingRow label="HTTP 429 限流时自动切换下一节点">
                      <ToggleSwitch
                        checked={settings.failoverOn429}
                        onChange={(v) => onUpdateSettings({ failoverOn429: v })}
                      />
                    </SettingRow>
                    <SettingRow label="HTTP 5xx 服务端错误 / 请求超时容灾">
                      <ToggleSwitch
                        checked={settings.failoverOn5xx}
                        onChange={(v) => onUpdateSettings({ failoverOn5xx: v })}
                      />
                    </SettingRow>
                    <SettingRow label="检测到模板化拒答时自动切线重试" last>
                      <ToggleSwitch
                        checked={settings.failoverOnRefusal}
                        onChange={(v) => onUpdateSettings({ failoverOnRefusal: v })}
                      />
                    </SettingRow>
                  </SettingsCard>
                </div>

                {/* 多模态供应商列表 */}
                <MediaProvidersSection
                  mediaProviders={mediaProviders}
                  onSaveMediaProvider={onSaveMediaProvider}
                  onDeleteMediaProvider={onDeleteMediaProvider}
                  onMoveMediaProviderPriority={onMoveMediaProviderPriority}
                />

                {/* 自动 PV 导出参数 */}
                <SettingsCard>
                  <SettingRow label="自动 PV 导出帧率" last>
                    <div className="inline-flex items-center gap-1.5 text-xs text-slate-600 dark:text-slate-300">
                      <Film className="h-3.5 w-3.5 text-emerald-500" />
                      <select
                        value={settings.mediaApi.pvFps}
                        onChange={(e) =>
                          onUpdateSettings({
                            mediaApi: {
                              ...settings.mediaApi,
                              pvFps: Number(e.target.value),
                            },
                          })
                        }
                        className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2 py-1 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                      >
                        <option value={24}>24 fps (电影感)</option>
                        <option value={30}>30 fps (标准)</option>
                        <option value={60}>60 fps (丝滑)</option>
                      </select>
                    </div>
                  </SettingRow>
                </SettingsCard>
              </div>
            )}

            {/* 3. 消息通知 */}
            {activeCategory === 'notifications' && (
              <SettingsCard>
                <SettingRow label="新剧情消息通知">
                  <ToggleSwitch
                    checked={settings.notifyNewMessage}
                    onChange={(v) => onUpdateSettings({ notifyNewMessage: v })}
                  />
                </SettingRow>
                <SettingRow label="场景插画 / PV 渲染完成提醒">
                  <ToggleSwitch
                    checked={settings.notifyMediaReady}
                    onChange={(v) => onUpdateSettings({ notifyMediaReady: v })}
                  />
                </SettingRow>
                <SettingRow label="提示音">
                  <ToggleSwitch
                    checked={settings.notifySound}
                    onChange={(v) => onUpdateSettings({ notifySound: v })}
                  />
                </SettingRow>
                <SettingRow label="夜间免打扰 (23:00 - 07:00)" last>
                  <ToggleSwitch
                    checked={settings.nightDnd}
                    onChange={(v) => onUpdateSettings({ nightDnd: v })}
                  />
                </SettingRow>
              </SettingsCard>
            )}

            {/* 4. 存储管理 */}
            {activeCategory === 'storage' && (
              <div className="space-y-4">
                <SettingsCard className="p-4">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium text-slate-800 dark:text-slate-100">
                      本地存储空间占用
                    </span>
                    <span className="text-slate-500 dark:text-slate-400">
                      {cacheCleared ? '14.2 MB' : '48.6 MB'} / 无限制
                    </span>
                  </div>
                  <div className="mt-2.5 flex h-2.5 overflow-hidden rounded-full bg-slate-200 dark:bg-[#2b2e34]">
                    <div className="bg-accent w-[28%]" title="SQLite 对话与角色库" />
                    {!cacheCleared && (
                      <div
                        className="w-[42%] bg-emerald-400"
                        title="剧情插画与 PV 缓存"
                      />
                    )}
                  </div>
                  <div className="mt-2.5 flex flex-wrap gap-4 text-[11.5px] text-slate-500 dark:text-slate-400">
                    <span className="flex items-center gap-1.5">
                      <span className="bg-accent h-2 w-2 rounded-full" />
                      SQLite 会话与角色卡 (14.2 MB)
                    </span>
                    <span className="flex items-center gap-1.5">
                      <span className="h-2 w-2 rounded-full bg-emerald-400" />
                      插画与 PV 临时缓存 ({cacheCleared ? '0 MB' : '34.4 MB'})
                    </span>
                  </div>
                </SettingsCard>

                <SettingsCard>
                  <SettingRow label="清理插画与 PV 临时缓存">
                    <button
                      type="button"
                      onClick={() => {
                        setCacheCleared(true);
                        onShowToast('已清理临时媒体缓存（保留对话与角色卡）');
                      }}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      <span>立即清理</span>
                    </button>
                  </SettingRow>
                  <SettingRow label="导出全量角色与对话备份 (JSON)" last>
                    <button
                      type="button"
                      onClick={onExportBackup}
                      className="bg-accent inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium text-white"
                    >
                      <Download className="h-3.5 w-3.5" />
                      <span>导出备份</span>
                    </button>
                  </SettingRow>
                </SettingsCard>
              </div>
            )}

            {/* 5. 快捷键 */}
            {activeCategory === 'shortcuts' && (
              <SettingsCard>
                <SettingRow label="发送消息">
                  <Kbd>
                    {settings.sendKey === 'enter' ? 'Enter' : 'Ctrl + Enter'}
                  </Kbd>
                </SettingRow>
                <SettingRow label="对话内换行">
                  <Kbd>
                    {settings.sendKey === 'enter' ? 'Shift + Enter' : 'Enter'}
                  </Kbd>
                </SettingRow>
                <SettingRow label="全局搜索角色与聊天记录">
                  <Kbd>Ctrl + K</Kbd>
                </SettingRow>
                <SettingRow label="输入框唤起快捷指令菜单">
                  <Kbd>/</Kbd>
                </SettingRow>
                <SettingRow label="为当前剧情生成场景插画" last>
                  <Kbd>Ctrl + G</Kbd>
                </SettingRow>
              </SettingsCard>
            )}

            {/* 6. 权限与安全 */}
            {activeCategory === 'security' && (
              <div className="space-y-4">
                <VaultSecurityPanel onShowToast={onShowToast} />

                <SettingsCard>
                  <SettingRow
                    label="SQLCipher 本地数据库加密"
                    subtitle="对本地 SQLite 角色卡与聊天分支落盘加密"
                  >
                    <ToggleSwitch
                      checked={settings.sqlCipherEnabled}
                      onChange={(v) => onUpdateSettings({ sqlCipherEnabled: v })}
                    />
                  </SettingRow>
                  <SettingRow
                    label="默认安全内容策略护栏"
                    subtitle="关闭时仅遵循各供应商自身或 BLOCK_NONE 设置"
                    last
                  >
                    <ToggleSwitch
                      checked={settings.defaultSafePolicy}
                      onChange={(v) => onUpdateSettings({ defaultSafePolicy: v })}
                    />
                  </SettingRow>
                </SettingsCard>
              </div>
            )}

            {/* 7. 多端同步 */}
            {activeCategory === 'sync' && (
              <div className="space-y-4">
                <SettingsCard>
                  <SettingRow
                    label="Loro CRDT 无冲突状态同步"
                    subtitle="SHA-256 内容寻址，支持多分支并行合并"
                  >
                    <ToggleSwitch
                      checked={settings.sync.crdtEnabled}
                      onChange={(v) =>
                        onUpdateSettings({
                          sync: { ...settings.sync, crdtEnabled: v },
                        })
                      }
                    />
                  </SettingRow>
                  <SettingRow
                    label="局域网 mDNS 自动发现 (Windows ↔ Android)"
                    subtitle="同一 Wi-Fi 下免配置秒级同步会话与插画"
                  >
                    <ToggleSwitch
                      checked={settings.sync.lanMdns}
                      onChange={(v) =>
                        onUpdateSettings({
                          sync: { ...settings.sync, lanMdns: v },
                        })
                      }
                    />
                  </SettingRow>
                  <SettingRow label="端到端加密 (E2EE)" last>
                    <ToggleSwitch
                      checked={settings.sync.e2eeEnabled}
                      onChange={(v) =>
                        onUpdateSettings({
                          sync: { ...settings.sync, e2eeEnabled: v },
                        })
                      }
                    />
                  </SettingRow>
                </SettingsCard>

                <SettingsCard className="space-y-3 p-4">
                  <div className="text-xs font-semibold text-slate-800 dark:text-slate-100">
                    云端 WebDAV / S3 备份端点
                  </div>
                  <input
                    value={settings.sync.webdavUrl}
                    onChange={(e) =>
                      onUpdateSettings({
                        sync: { ...settings.sync, webdavUrl: e.target.value },
                      })
                    }
                    placeholder="WebDAV 地址，例如 https://dav.example.com/mellowlight/"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  />
                  <input
                    value={settings.sync.s3Endpoint}
                    onChange={(e) =>
                      onUpdateSettings({
                        sync: { ...settings.sync, s3Endpoint: e.target.value },
                      })
                    }
                    placeholder="S3 / Cloudflare R2 Endpoint（可选）"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  />
                </SettingsCard>
              </div>
            )}

            {/* 8. 主题调色盘 */}
            {activeCategory === 'palette' && (
              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                {ACCENT_THEMES.map((item) => {
                  const selected = settings.accentTheme === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => onUpdateSettings({ accentTheme: item.id })}
                      className={`flex items-center justify-between rounded-2xl border bg-white p-4 text-left transition-all dark:bg-[#222429] ${
                        selected
                          ? 'ring-accent border-transparent'
                          : 'border-[#E5E7EB] hover:border-slate-300 dark:border-[#2e3239]'
                      }`}
                    >
                      <div className="flex items-center gap-3">
                        <span
                          className="h-10 w-10 rounded-xl shadow-xs"
                          style={{
                            background: `linear-gradient(135deg, ${item.swatch}, ${item.secondary})`,
                          }}
                        />
                        <div>
                          <div className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                            {item.name}
                          </div>
                          <div className="text-xs text-slate-500 dark:text-slate-400">
                            {item.desc}
                          </div>
                        </div>
                      </div>
                      {selected && (
                        <CheckCircle2 className="text-accent h-5 w-5 shrink-0" />
                      )}
                    </button>
                  );
                })}
              </div>
            )}

            {/* 关于应用 */}
            {activeCategory === 'about' && (
              <SettingsCard className="p-5">
                <div className="flex items-center gap-3.5">
                  <div className="bg-accent flex h-12 w-12 items-center justify-center rounded-2xl text-lg font-bold text-white shadow-sm">
                    M
                  </div>
                  <div>
                    <h2 className="text-base font-semibold text-slate-900 dark:text-slate-100">
                      {getLocalizedAppName()}
                    </h2>
                    <p className="text-xs text-slate-500 dark:text-slate-400">
                      版本 {platform?.appVersion ?? '0.1.0'} ·{' '}
                      {isTauriRuntime() ? 'Tauri v2 原生壳' : 'Web 预览模式'}
                    </p>
                  </div>
                </div>
                <div className="mt-4 space-y-2 border-t border-[#E5E7EB] pt-4 text-xs leading-relaxed text-slate-600 dark:border-[#2e3239] dark:text-slate-300">
                  <p>
                    运行内核：Rust Core Workspace (<code>mellowlight-gateway</code> /{' '}
                    <code>mellowlight-storage</code> / <code>mellowlight-context-engine</code> /{' '}
                    <code>mellowlight-media-pipeline</code> / <code>mellowlight-sync-engine</code>)
                  </p>
                  <p>
                    当前平台：{platform ? `${platform.os} (${platform.arch})` : '检测中…'} ·
                    支持 Windows 11 桌面端与 Android 原生安全区适配。
                  </p>
                </div>
              </SettingsCard>
            )}
          </div>
        </div>
      </main>
    </div>
  );
}

function SectionTitle({
  children,
  className = 'mb-2',
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <h2
      className={`${className} text-[13px] font-semibold text-slate-800 dark:text-slate-200`}
    >
      {children}
    </h2>
  );
}

function SettingsCard({
  children,
  className = '',
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`rounded-2xl border border-[#E5E7EB] bg-white dark:border-[#2b2e34] dark:bg-[#222429] ${className}`}
    >
      {children}
    </div>
  );
}

function SettingRow({
  label,
  subtitle,
  children,
  last = false,
}: {
  label: string;
  subtitle?: string;
  children: React.ReactNode;
  last?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-4 px-4 py-3 ${
        last ? '' : 'border-b border-[#E5E7EB] dark:border-[#2b2e34]'
      }`}
    >
      <div className="min-w-0">
        <div className="text-[13px] text-slate-800 dark:text-slate-100">{label}</div>
        {subtitle && (
          <div className="mt-0.5 truncate text-[11.5px] text-slate-400 dark:text-slate-500">
            {subtitle}
          </div>
        )}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

function ToggleSwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-5 w-10 shrink-0 items-center rounded-full transition-colors ${
        checked ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
      }`}
    >
      <span
        className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
          checked ? 'translate-x-[22px]' : 'translate-x-1'
        }`}
      />
    </button>
  );
}

function Kbd({ children }: { children: React.ReactNode }) {
  return (
    <kbd className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1 font-mono text-[11.5px] text-slate-700 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-200">
      {children}
    </kbd>
  );
}

function ModePreviewCard({
  selected,
  label,
  hint,
  variant,
  onClick,
}: {
  selected: boolean;
  label: string;
  hint: string;
  variant: 'efficiency' | 'classic';
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex flex-col items-center gap-1.5 text-center"
    >
      <div
        className={`h-20 w-32 overflow-hidden rounded-xl border bg-[#ECEEF2] p-2 transition-all dark:bg-[#2b2e34] ${
          selected
            ? 'ring-accent border-transparent'
            : 'border-[#E5E7EB] dark:border-[#343840]'
        }`}
      >
        {variant === 'efficiency' ? (
          <div className="flex h-full gap-1 rounded-md bg-white p-1 dark:bg-[#1b1d22]">
            <div className="w-2 rounded-xs bg-slate-200 dark:bg-slate-700" />
            <div className="w-8 space-y-1 rounded-xs bg-slate-100 p-0.5 dark:bg-slate-800">
              <div className="h-1.5 rounded-xs bg-slate-300 dark:bg-slate-600" />
              <div className="h-1.5 rounded-xs bg-slate-200 dark:bg-slate-700" />
              <div className="h-1.5 rounded-xs bg-slate-200 dark:bg-slate-700" />
            </div>
            <div className="flex-1 space-y-1 p-0.5">
              <div className="h-2 w-10 rounded-xs bg-slate-200 dark:bg-slate-700" />
              <div className="ml-auto h-2.5 w-11 rounded-xs bg-sky-200 dark:bg-teal-600/60" />
            </div>
          </div>
        ) : (
          <div className="mx-auto flex h-full w-12 flex-col gap-1 rounded-md bg-white p-1 dark:bg-[#1b1d22]">
            <div className="h-2 rounded-xs bg-slate-300 dark:bg-slate-600" />
            <div className="h-1.5 rounded-xs bg-slate-200 dark:bg-slate-700" />
            <div className="h-1.5 rounded-xs bg-slate-200 dark:bg-slate-700" />
            <div className="h-1.5 rounded-xs bg-slate-200 dark:bg-slate-700" />
          </div>
        )}
      </div>
      <span
        className={`text-xs ${
          selected
            ? 'font-semibold text-slate-900 dark:text-white'
            : 'text-slate-600 dark:text-slate-300'
        }`}
      >
        {label}
      </span>
      <span className="text-[10.5px] text-slate-400">{hint}</span>
    </button>
  );
}

function ThemePreviewCard({
  selected,
  label,
  variant,
  onClick,
}: {
  selected: boolean;
  label: string;
  variant: 'light' | 'dark' | 'system';
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex flex-col items-center gap-1.5 text-center"
    >
      <div
        className={`relative h-20 w-32 overflow-hidden rounded-xl border transition-all ${
          selected
            ? 'ring-accent border-transparent'
            : 'border-[#E5E7EB] dark:border-[#343840]'
        }`}
      >
        {variant === 'light' && <MiniWindow dark={false} />}
        {variant === 'dark' && <MiniWindow dark />}
        {variant === 'system' && (
          <div className="flex h-full w-full">
            <div className="w-1/2 overflow-hidden">
              <MiniWindow dark={false} />
            </div>
            <div className="w-1/2 overflow-hidden">
              <MiniWindow dark />
            </div>
          </div>
        )}
      </div>
      <span
        className={`text-xs ${
          selected
            ? 'font-semibold text-slate-900 dark:text-white'
            : 'text-slate-600 dark:text-slate-300'
        }`}
      >
        {label}
      </span>
    </button>
  );
}

function MiniWindow({ dark }: { dark: boolean }) {
  return (
    <div
      className={`flex h-full w-32 gap-1 p-1.5 ${
        dark ? 'bg-[#181a1f]' : 'bg-[#f4f6f9]'
      }`}
    >
      <div
        className={`w-7 space-y-1 rounded p-1 ${
          dark ? 'bg-[#22252c]' : 'bg-white'
        }`}
      >
        <div className={`h-1.5 rounded ${dark ? 'bg-slate-600' : 'bg-slate-300'}`} />
        <div className={`h-1.5 rounded ${dark ? 'bg-slate-700' : 'bg-slate-200'}`} />
      </div>
      <div
        className={`flex-1 space-y-1 rounded p-1 ${
          dark ? 'bg-[#1f2228]' : 'bg-white'
        }`}
      >
        <div className={`h-2 w-10 rounded ${dark ? 'bg-slate-700' : 'bg-slate-200'}`} />
        <div
          className={`ml-auto h-2.5 w-10 rounded ${
            dark ? 'bg-teal-600/70' : 'bg-sky-200'
          }`}
        />
      </div>
    </div>
  );
}
