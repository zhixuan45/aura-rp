import {
  CheckCircle2,
  Compass,
  Cpu,
  MessageCircle,
  Pencil,
  Sparkles,
  Upload,
  Users,
} from 'lucide-react';
import type { CharacterCard, ProviderConfig } from '../types/models';
import { getLocalizedAppName } from '../utils/appBrand';
import { Avatar } from './Avatar';
import type { CreatorTab } from './CharacterCreatorModal';

interface WelcomeGuidePanelProps {
  providers: ProviderConfig[];
  characters: CharacterCard[];
  onOpenOnboarding: () => void;
  onOpenApiSettings: () => void;
  onLaunchCharacterCreator: (tab: CreatorTab) => void;
  onStartChat: (characterId: string) => Promise<void>;
}

export function WelcomeGuidePanel({
  providers,
  characters,
  onOpenOnboarding,
  onOpenApiSettings,
  onLaunchCharacterCreator,
  onStartChat,
}: WelcomeGuidePanelProps) {
  const appName = getLocalizedAppName();
  const hasEnabledProvider = providers.some((p) => p.enabled) || providers.length > 0;
  const hasCharacters = characters.length > 0;

  return (
    <div className="ml-scroll flex flex-1 items-center justify-center overflow-y-auto bg-[#F7F8FA] p-6 dark:bg-[#0f1419]">
      <div className="w-full max-w-2xl space-y-5">
        {/* Hero */}
        <div className="rounded-2xl border border-[#E5E7EB] bg-white p-6 shadow-xs dark:border-[#27323f] dark:bg-[#161d24]">
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="flex items-start gap-3.5">
              <div className="bg-accent flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl text-white shadow-sm">
                <Sparkles className="h-5 w-5" />
              </div>
              <div>
                <h2 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
                  开始使用 {appName}
                </h2>
                <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
                  当前没有预置演示数据。按照下方三步完成配置，即可开启属于你的沉浸式角色对话。
                </p>
              </div>
            </div>

            <button
              type="button"
              onClick={onOpenOnboarding}
              className="bg-accent-soft text-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium transition-opacity hover:opacity-90"
            >
              <Compass className="h-3.5 w-3.5" />
              <span>打开分步新手引导</span>
            </button>
          </div>

          {/* 3-Step Checklist */}
          <div className="mt-5 space-y-3">
            {/* Step 1: API Provider */}
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
              <div className="flex items-start gap-3">
                <span
                  className={`mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-semibold ${
                    hasEnabledProvider
                      ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                      : 'bg-accent-soft text-accent'
                  }`}
                >
                  {hasEnabledProvider ? <CheckCircle2 className="h-4 w-4" /> : '1'}
                </span>
                <div>
                  <div className="flex items-center gap-2">
                    <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                      配置模型 API 供应商
                    </span>
                    <span
                      className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                        hasEnabledProvider
                          ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                          : 'bg-amber-500/12 text-amber-700 dark:text-amber-300'
                      }`}
                    >
                      {hasEnabledProvider ? `已就绪 (${providers.length})` : '待配置'}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                    接入 Gemini、DeepSeek、OpenAI 兼容接口或本地 Ollama，支持多节点自动故障转移。
                  </p>
                </div>
              </div>

              <button
                type="button"
                onClick={onOpenApiSettings}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-200"
              >
                <Cpu className="h-3.5 w-3.5" />
                <span>{hasEnabledProvider ? '管理供应商' : '前往配置'}</span>
              </button>
            </div>

            {/* Step 2: Character Card */}
            <div className="flex flex-col gap-3 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-start gap-3">
                  <span
                    className={`mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-semibold ${
                      hasCharacters
                        ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                        : 'bg-accent-soft text-accent'
                    }`}
                  >
                    {hasCharacters ? <CheckCircle2 className="h-4 w-4" /> : '2'}
                  </span>
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                        创建或导入角色卡
                      </span>
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          hasCharacters
                            ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                            : 'bg-amber-500/12 text-amber-700 dark:text-amber-300'
                        }`}
                      >
                        {hasCharacters ? `已有 ${characters.length} 位角色` : '待创建'}
                      </span>
                    </div>
                    <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                      支持从设定文档智能造卡、导入 SillyTavern V2 角色卡或手动填写设定。
                    </p>
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap gap-2 pl-9">
                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('agent')}
                  className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  <span>AI 智能造卡</span>
                </button>
                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('import')}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-200"
                >
                  <Upload className="h-3.5 w-3.5" />
                  <span>导入 ST 卡</span>
                </button>
                <button
                  type="button"
                  onClick={() => onLaunchCharacterCreator('manual')}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  <span>手动创建</span>
                </button>
              </div>
            </div>

            {/* Step 3: Start Chat */}
            <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3.5 dark:border-[#27323f] dark:bg-[#1f2933]">
              <div className="flex items-start gap-3">
                <span className="bg-accent-soft text-accent mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-semibold">
                  3
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                      发起第一段对话
                    </span>
                  </div>
                  {hasCharacters ? (
                    <div className="mt-2.5 flex flex-wrap gap-2">
                      {characters.slice(0, 6).map((char) => (
                        <button
                          key={char.id}
                          type="button"
                          onClick={() => void onStartChat(char.id)}
                          className="inline-flex items-center gap-2 rounded-xl border border-[#E5E7EB] bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 transition-colors hover:border-teal-500/50 hover:text-teal-700 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-200 dark:hover:text-teal-300"
                        >
                          <Avatar src={char.avatar} name={char.name} size="sm" />
                          <span className="max-w-[120px] truncate">{char.name}</span>
                          <MessageCircle className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
                        </button>
                      ))}
                    </div>
                  ) : (
                    <p className="mt-0.5 flex items-center gap-1.5 text-[11.5px] text-slate-500 dark:text-slate-400">
                      <Users className="h-3.5 w-3.5 shrink-0" />
                      <span>完成第 2 步创建角色后，即可在此一键开启剧情对话。</span>
                    </p>
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
