import { BookOpen, Image as ImageIcon, ShieldCheck, Sparkles, X } from 'lucide-react';
import { DEMO_WORLD_INFO } from '../data/demoData';
import type { CharacterCard, ProviderConfig } from '../types/models';
import { Avatar } from './Avatar';

interface CharacterDetailDrawerProps {
  open: boolean;
  character: CharacterCard | undefined;
  providers: ProviderConfig[];
  onClose: () => void;
  onOpenSettings: () => void;
}

export function CharacterDetailDrawer({
  open,
  character,
  providers,
  onClose,
  onOpenSettings,
}: CharacterDetailDrawerProps) {
  if (!open || !character) return null;

  const worldInfos = DEMO_WORLD_INFO[character.id] ?? [];
  const primaryProvider =
    [...providers].filter((p) => p.enabled).sort((a, b) => a.priority - b.priority)[0] ??
    providers[0];

  return (
    <aside
      aria-label="角色详情"
      className="fixed inset-y-0 right-0 z-30 flex w-[300px] flex-col border-l border-[#E5E7EB] bg-white shadow-xl md:static md:z-auto md:shadow-none dark:border-[#27323f] dark:bg-[#161d24]"
    >
      <div className="pt-safe flex items-center justify-between border-b border-[#E5E7EB] px-4 py-3 dark:border-[#27323f]">
        <span className="text-sm font-semibold text-slate-900 dark:text-slate-100">
          角色与世界书
        </span>
        <button
          type="button"
          onClick={onClose}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="aura-scroll flex-1 space-y-5 overflow-y-auto p-4">
        {/* Character summary */}
        <div className="flex flex-col items-center text-center">
          <Avatar src={character.avatar} name={character.name} size="xl" online />
          <h3 className="mt-2.5 text-base font-semibold text-slate-900 dark:text-slate-100">
            {character.name}
          </h3>
          <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
            {character.tagline}
          </p>
        </div>

        {/* Appearance tags */}
        {character.appearanceTags.length > 0 && (
          <div>
            <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
              <Sparkles className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
              <span>人物特征</span>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {character.appearanceTags.map((tag) => (
                <span
                  key={tag}
                  className="rounded-lg bg-[#F7F8FA] px-2.5 py-1 text-xs text-slate-700 ring-1 ring-[#E5E7EB] dark:bg-[#1f2933] dark:text-slate-300 dark:ring-[#27323f]"
                >
                  {tag}
                </span>
              ))}
            </div>
          </div>
        )}

        {/* Reference images */}
        {character.referenceImages && character.referenceImages.length > 0 && (
          <div>
            <div className="mb-2 flex items-center justify-between text-xs font-medium text-slate-500 dark:text-slate-400">
              <div className="flex items-center gap-1.5">
                <ImageIcon className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
                <span>角色参考图</span>
              </div>
              <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10.5px] text-emerald-700 dark:text-emerald-300">
                参考图 {character.referenceImages.length} 张
              </span>
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {character.referenceImages.slice(0, 6).map((src, idx) => (
                <img
                  key={`${character.id}-ref-${idx}`}
                  src={src}
                  alt={`${character.name} 参考图 ${idx + 1}`}
                  className="h-16 w-full rounded-lg border border-[#E5E7EB] object-cover dark:border-[#27323f]"
                />
              ))}
            </div>
          </div>
        )}

        {/* World Info */}
        <div>
          <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
            <BookOpen className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
            <span>关联世界书</span>
          </div>
          {worldInfos.length === 0 ? (
            <div className="rounded-xl bg-[#F7F8FA] p-3 text-xs text-slate-400 dark:bg-[#1f2933] dark:text-slate-500">
              当前角色未挂载额外词条，使用默认剧情上下文窗口。
            </div>
          ) : (
            <div className="space-y-2">
              {worldInfos.map((wi) => (
                <div
                  key={wi.id}
                  className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-medium text-slate-800 dark:text-slate-200">
                      {wi.title}
                    </span>
                    <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-700 dark:text-emerald-300">
                      已激活
                    </span>
                  </div>
                  <p className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
                    {wi.summary}
                  </p>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Gateway quick status */}
        <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-1.5 text-xs font-medium text-slate-700 dark:text-slate-200">
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
              <span>供应商列表状态</span>
            </div>
            <button
              type="button"
              onClick={onOpenSettings}
              className="text-[11px] font-medium text-teal-600 hover:underline dark:text-teal-400"
            >
              管理
            </button>
          </div>
          <p className="mt-1.5 text-[12px] text-slate-500 dark:text-slate-400">
            当前主力：{primaryProvider?.name ?? '未配置'}
          </p>
          <p className="mt-0.5 text-[11px] text-slate-400 dark:text-slate-500">
            {primaryProvider?.safetyBlockNone
              ? 'BLOCK_NONE 全放行已启用 · 429 自动故障转移'
              : '供应商自动故障转移已就绪'}
          </p>
        </div>
      </div>
    </aside>
  );
}
