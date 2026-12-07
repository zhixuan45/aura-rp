import {
  BookOpen,
  Check,
  Image as ImageIcon,
  Layers,
  Loader2,
  Pencil,
  ShieldCheck,
  Sparkles,
  User,
  Wand2,
  X,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import {
  compileCharacterLowTierGuide,
  generateUserPersona,
} from '../services/tauriBridge';
import type {
  CharacterCard,
  ProviderConfig,
  Session,
  WorldBook,
} from '../types/models';
import { Avatar } from './Avatar';

interface CharacterDetailDrawerProps {
  open: boolean;
  character: CharacterCard | undefined;
  session?: Session;
  providers: ProviderConfig[];
  worldBooks: WorldBook[];
  onClose: () => void;
  onOpenSettings: () => void;
  onManageWorldBooks?: (characterId: string) => void;
  onUpdateSessionPersona?: (
    sessionId: string,
    userPersonaName: string,
    userPersona: string,
  ) => Promise<void>;
  onCharacterUpdated?: (updated: CharacterCard) => void;
}

export function CharacterDetailDrawer({
  open,
  character,
  session,
  providers,
  worldBooks,
  onClose,
  onOpenSettings,
  onManageWorldBooks,
  onUpdateSessionPersona,
  onCharacterUpdated,
}: CharacterDetailDrawerProps) {
  const effectiveName = (
    session?.userPersonaName ||
    character?.userPersonaName ||
    ''
  ).trim();
  const effectivePersona = (
    session?.userPersona ||
    character?.userPersona ||
    ''
  ).trim();

  const [editingPersona, setEditingPersona] = useState(false);
  const [draftName, setDraftName] = useState(effectiveName);
  const [draftPersona, setDraftPersona] = useState(effectivePersona);
  const [savingPersona, setSavingPersona] = useState(false);
  const [generatingPersona, setGeneratingPersona] = useState(false);
  const [personaError, setPersonaError] = useState<string | null>(null);
  const [compilingLowGuide, setCompilingLowGuide] = useState(false);
  const [lowGuideError, setLowGuideError] = useState<string | null>(null);

  useEffect(() => {
    setDraftName(effectiveName);
    setDraftPersona(effectivePersona);
    setEditingPersona(false);
    setPersonaError(null);
    setLowGuideError(null);
  }, [session?.id, character?.id, effectiveName, effectivePersona]);

  if (!open || !character) return null;

  const handleSavePersona = async () => {
    if (!session || !onUpdateSessionPersona) return;
    setSavingPersona(true);
    setPersonaError(null);
    try {
      await onUpdateSessionPersona(session.id, draftName.trim(), draftPersona.trim());
      setEditingPersona(false);
    } catch (err) {
      setPersonaError(err instanceof Error ? err.message : '保存用户人设失败');
    } finally {
      setSavingPersona(false);
    }
  };

  const handleGeneratePersona = async () => {
    setGeneratingPersona(true);
    setPersonaError(null);
    try {
      const res = await generateUserPersona({
        characterName: character.name,
        tagline: character.tagline,
        systemPrompt: character.systemPrompt,
      });
      setDraftName(res.userPersonaName);
      setDraftPersona(res.userPersona);
      setEditingPersona(true);
    } catch (err) {
      setPersonaError(err instanceof Error ? err.message : '生成用户人设失败');
    } finally {
      setGeneratingPersona(false);
    }
  };

  const handleCompileLowTierGuide = async () => {
    if (!character || compilingLowGuide) return;
    setCompilingLowGuide(true);
    setLowGuideError(null);
    try {
      const updated = await compileCharacterLowTierGuide(character.id);
      onCharacterUpdated?.(updated);
    } catch (err) {
      setLowGuideError(
        err instanceof Error ? err.message : '高档编译低档强化指令失败',
      );
    } finally {
      setCompilingLowGuide(false);
    }
  };

  const linkedWorldBooks: WorldBook[] = [];
  const seenBookIds = new Set<string>();
  for (const id of character.worldInfoIds ?? []) {
    if (seenBookIds.has(id)) continue;
    seenBookIds.add(id);
    const found = worldBooks.find((b) => b.id === id);
    if (found) linkedWorldBooks.push(found);
  }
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

      <div className="ml-scroll flex-1 space-y-5 overflow-y-auto p-4">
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

        {/* Current Session User Persona */}
        <div>
          <div className="mb-2 flex items-center justify-between">
            <div className="flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
              <User className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
              <span>当前对话 · 用户人设</span>
            </div>
            {session && onUpdateSessionPersona && !editingPersona && (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={generatingPersona}
                  onClick={() => void handleGeneratePersona()}
                  className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] font-medium text-teal-600 hover:bg-teal-500/10 disabled:opacity-50 dark:text-teal-400"
                >
                  {generatingPersona ? (
                    <Loader2 className="h-3 w-3 animate-spin" />
                  ) : (
                    <Sparkles className="h-3 w-3" />
                  )}
                  <span>{effectivePersona ? '重新生成' : 'AI 生成'}</span>
                </button>
                <button
                  type="button"
                  onClick={() => setEditingPersona(true)}
                  className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] font-medium text-slate-500 hover:bg-slate-100 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-white/10 dark:hover:text-slate-200"
                >
                  <Pencil className="h-3 w-3" />
                  <span>编辑</span>
                </button>
              </div>
            )}
          </div>

          {editingPersona ? (
            <div className="space-y-2 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70">
              <input
                value={draftName}
                onChange={(e) => setDraftName(e.target.value)}
                placeholder="你的称呼/身份名"
                className="w-full rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1.5 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
              />
              <textarea
                rows={4}
                value={draftPersona}
                onChange={(e) => setDraftPersona(e.target.value)}
                placeholder="描述你在本对话中的身份背景、性格与互动关系…"
                className="w-full rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1.5 text-xs leading-relaxed text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
              />
              {personaError && (
                <p className="text-[11px] text-rose-500">{personaError}</p>
              )}
              <div className="flex items-center justify-between gap-1.5 pt-1">
                <button
                  type="button"
                  disabled={generatingPersona}
                  onClick={() => void handleGeneratePersona()}
                  className="inline-flex items-center gap-1 rounded-lg bg-teal-500/10 px-2 py-1 text-[11px] font-medium text-teal-700 hover:bg-teal-500/20 disabled:opacity-50 dark:text-teal-300"
                >
                  {generatingPersona ? (
                    <Loader2 className="h-3 w-3 animate-spin" />
                  ) : (
                    <Sparkles className="h-3 w-3" />
                  )}
                  <span>AI 补全</span>
                </button>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => {
                      setDraftName(effectiveName);
                      setDraftPersona(effectivePersona);
                      setEditingPersona(false);
                      setPersonaError(null);
                    }}
                    className="rounded-lg px-2 py-1 text-[11px] text-slate-500 hover:bg-slate-200/70 dark:text-slate-400 dark:hover:bg-white/10"
                  >
                    取消
                  </button>
                  <button
                    type="button"
                    disabled={savingPersona}
                    onClick={() => void handleSavePersona()}
                    className="bg-accent inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium text-white disabled:opacity-50"
                  >
                    {savingPersona ? (
                      <Loader2 className="h-3 w-3 animate-spin" />
                    ) : (
                      <Check className="h-3 w-3" />
                    )}
                    <span>保存</span>
                  </button>
                </div>
              </div>
            </div>
          ) : effectiveName || effectivePersona ? (
            <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70">
              {effectiveName && (
                <div className="mb-1 text-xs font-semibold text-slate-800 dark:text-slate-100">
                  身份：{effectiveName}
                </div>
              )}
              <p className="text-[11.5px] leading-relaxed text-slate-600 dark:text-slate-300">
                {effectivePersona || '已设置身份称呼，暂无详细描述。'}
              </p>
            </div>
          ) : (
            <div className="rounded-xl border border-dashed border-amber-500/40 bg-amber-500/5 p-3 text-xs text-amber-700 dark:text-amber-300">
              当前对话尚未设置用户人设，点击上方「AI 生成」或「编辑」即可快速补充。
            </div>
          )}
        </div>

        {/* Low-tier Guidance compiled by High-tier model */}
        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
              <Layers className="h-3.5 w-3.5 text-amber-500" />
              <span>低档模型强化指令</span>
            </div>
            <button
              type="button"
              disabled={compilingLowGuide}
              onClick={() => void handleCompileLowTierGuide()}
              className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] font-medium text-amber-600 hover:bg-amber-500/10 disabled:opacity-50 dark:text-amber-400"
            >
              {compilingLowGuide ? (
                <Loader2 className="h-3 w-3 animate-spin" />
              ) : (
                <Wand2 className="h-3 w-3" />
              )}
              <span>
                {character.lowTierPrompt?.trim() ? '高档优化' : '高档一键编译'}
              </span>
            </button>
          </div>
          {lowGuideError && (
            <p className="mb-1.5 text-[11px] text-rose-500">{lowGuideError}</p>
          )}
          {character.lowTierPrompt?.trim() ? (
            <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 text-[11.5px] leading-relaxed whitespace-pre-wrap text-slate-600 dark:border-[#27323f] dark:bg-[#1f2933]/70 dark:text-slate-300">
              {character.lowTierPrompt}
            </div>
          ) : (
            <div className="rounded-xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA]/50 p-3 text-[11.5px] text-slate-400 dark:border-[#27323f] dark:bg-[#1f2933]/40 dark:text-slate-500">
              暂未编译低档强化指令。点击上方「高档一键编译」，由高档模型提炼铁律与对话示范，仅在低档日常聊天时自动注入。
            </div>
          )}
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
          <div className="mb-1 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
              <BookOpen className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
              <span>关联世界书</span>
            </div>
            {onManageWorldBooks && (
              <button
                type="button"
                onClick={() => onManageWorldBooks(character.id)}
                className="text-[11px] font-medium text-teal-600 hover:underline dark:text-teal-400"
              >
                管理
              </button>
            )}
          </div>
          <p className="mb-2 text-[11px] text-slate-400 dark:text-slate-500">
            用于该角色的所有对话
          </p>
          {linkedWorldBooks.length === 0 ? (
            <div className="rounded-xl bg-[#F7F8FA] p-3 text-xs text-slate-400 dark:bg-[#1f2933] dark:text-slate-500">
              尚未关联世界书
            </div>
          ) : (
            <div className="space-y-2">
              {linkedWorldBooks.map((book) => {
                const enabledCount = book.entries.filter((e) => e.enabled).length;
                return (
                  <div
                    key={book.id}
                    className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-xs font-medium text-slate-800 dark:text-slate-200">
                        {book.title || '未命名世界书'}
                      </span>
                      <span className="shrink-0 rounded-full bg-teal-500/12 px-2 py-0.5 text-[10px] font-medium text-teal-700 dark:text-teal-300">
                        已关联
                      </span>
                    </div>
                    <p className="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
                      共 {book.entries.length} 条词条 · 已启用 {enabledCount} 条
                    </p>
                  </div>
                );
              })}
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
