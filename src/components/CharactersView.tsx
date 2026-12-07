import {
  BookOpen,
  Image as ImageIcon,
  MessageCircle,
  Pencil,
  Plus,
  Sparkles,
  Trash2,
  Upload,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CharacterCard, WorldBook } from '../types/models';
import { Avatar } from './Avatar';
import { CharacterCreatorModal, type CreatorTab } from './CharacterCreatorModal';

interface CharactersViewProps {
  characters: CharacterCard[];
  worldBooks: WorldBook[];
  pendingCreatorTab?: CreatorTab | null;
  onClearPendingCreatorTab?: () => void;
  pendingEditRequest?: { characterId: string; tab: CreatorTab } | null;
  onClearPendingEditRequest?: () => void;
  onStartChat: (characterId: string) => Promise<void>;
  onSaveCharacter: (
    card: CharacterCard,
    worldBooks?: WorldBook[],
  ) => Promise<CharacterCard>;
  onDeleteCharacter: (characterId: string) => Promise<void>;
  onOpenApiSettings?: () => void;
}

export function CharactersView({
  characters,
  worldBooks,
  pendingCreatorTab = null,
  onClearPendingCreatorTab,
  pendingEditRequest = null,
  onClearPendingEditRequest,
  onStartChat,
  onSaveCharacter,
  onDeleteCharacter,
  onOpenApiSettings,
}: CharactersViewProps) {
  const [creatorOpen, setCreatorOpen] = useState(false);
  const [creatorTab, setCreatorTab] = useState<CreatorTab>('agent');
  const [editingCharacter, setEditingCharacter] = useState<CharacterCard | null>(null);

  const openCreator = (tab: CreatorTab, charToEdit: CharacterCard | null = null) => {
    setEditingCharacter(charToEdit);
    setCreatorTab(tab);
    setCreatorOpen(true);
  };

  useEffect(() => {
    if (!pendingCreatorTab) return;
    setEditingCharacter(null);
    setCreatorTab(pendingCreatorTab);
    setCreatorOpen(true);
    onClearPendingCreatorTab?.();
  }, [pendingCreatorTab, onClearPendingCreatorTab]);

  useEffect(() => {
    if (!pendingEditRequest) return;
    const target = characters.find(
      (char) => char.id === pendingEditRequest.characterId,
    );
    if (target) {
      setEditingCharacter(target);
      setCreatorTab(pendingEditRequest.tab);
      setCreatorOpen(true);
    }
    onClearPendingEditRequest?.();
  }, [pendingEditRequest, characters, onClearPendingEditRequest]);

  return (
    <div className="ml-scroll flex-1 overflow-y-auto bg-[#F7F8FA] dark:bg-[#0f1419]">
      <div className="pt-safe mx-auto max-w-5xl px-4 py-5 md:px-8 md:py-7">
        {/* Header */}
        <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
              角色与造卡工作台
            </h1>
            <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
              支持 AI 智能体从设定文档自动造卡、手动精修，以及 SillyTavern V2 导入
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => openCreator('import')}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-xs font-medium text-slate-700 transition-colors hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
            >
              <Upload className="h-3.5 w-3.5" />
              <span>导入 ST 角色卡</span>
            </button>
            <button
              type="button"
              onClick={() => openCreator('agent')}
              className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium text-white transition-colors"
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>添加角色 · 智能体造卡</span>
            </button>
          </div>
        </div>

        {/* Character Cards Grid or Empty Guidance */}
        {characters.length === 0 ? (
          <div className="rounded-2xl border border-dashed border-[#E5E7EB] bg-white p-8 text-center dark:border-[#27323f] dark:bg-[#161d24]">
            <div className="bg-accent-soft text-accent mx-auto flex h-12 w-12 items-center justify-center rounded-2xl">
              <Sparkles className="h-6 w-6" />
            </div>
            <h2 className="mt-4 text-base font-semibold text-slate-900 dark:text-slate-100">
              还没有任何角色卡
            </h2>
            <p className="mx-auto mt-1.5 max-w-md text-xs leading-relaxed text-slate-500 dark:text-slate-400">
              你可以直接粘贴设定文档让 AI 智能体生成完整角色卡，导入现有的 SillyTavern V2 角色卡，或手动新建一位专属角色。
            </p>
            <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
              <button
                type="button"
                onClick={() => openCreator('agent')}
                className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
              >
                <Sparkles className="h-3.5 w-3.5" />
                <span>AI 文档智能造卡</span>
              </button>
              <button
                type="button"
                onClick={() => openCreator('import')}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-4 py-2 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
              >
                <Upload className="h-3.5 w-3.5" />
                <span>导入 ST 角色卡</span>
              </button>
              <button
                type="button"
                onClick={() => openCreator('manual')}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-4 py-2 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
              >
                <Pencil className="h-3.5 w-3.5" />
                <span>手动新建角色</span>
              </button>
            </div>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:grid-cols-3">
          {characters.map((char) => (
            <div
              key={char.id}
              className="group flex flex-col justify-between rounded-2xl border border-[#E5E7EB] bg-white p-4 transition-shadow hover:shadow-sm dark:border-[#27323f] dark:bg-[#161d24]"
            >
              <div>
                <div className="flex items-start gap-3">
                  <Avatar src={char.avatar} name={char.name} size="lg" online />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-start justify-between gap-1">
                      <h3 className="truncate text-[15px] font-semibold text-slate-900 dark:text-slate-100">
                        {char.name}
                      </h3>
                      <div className="flex shrink-0 items-center gap-0.5 opacity-80 transition-opacity focus-within:opacity-100 md:opacity-0 md:group-hover:opacity-100">
                        <button
                          type="button"
                          title="编辑角色"
                          aria-label={`编辑 ${char.name}`}
                          onClick={() => openCreator('manual', char)}
                          className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          title="删除角色"
                          aria-label={`删除 ${char.name}`}
                          onClick={() => void onDeleteCharacter(char.id)}
                          className="rounded-lg p-1 text-slate-400 hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                    <p className="mt-1 line-clamp-2 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
                      {char.tagline}
                    </p>
                  </div>
                </div>

                {char.appearanceTags.length > 0 && (
                  <div className="mt-3 flex flex-wrap gap-1.5">
                    {char.appearanceTags.slice(0, 4).map((tag) => (
                      <span
                        key={tag}
                        className="rounded-md bg-[#F7F8FA] px-2 py-0.5 text-[11px] text-slate-600 dark:bg-[#1f2933] dark:text-slate-300"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                )}

                {(() => {
                  const linkedCount = (char.worldInfoIds ?? []).filter((id) =>
                    worldBooks.some((b) => b.id === id),
                  ).length;
                  if (linkedCount === 0) return null;
                  return (
                    <div className="mt-2.5 flex items-center gap-1.5 text-[11px] text-slate-500 dark:text-slate-400">
                      <BookOpen className="text-accent h-3 w-3 shrink-0" />
                      <span>已关联世界书 {linkedCount} 本</span>
                    </div>
                  );
                })()}

                {char.referenceImages && char.referenceImages.length > 0 && (
                  <div className="mt-3 flex items-center justify-between gap-2 rounded-xl bg-[#F7F8FA] px-2.5 py-1.5 dark:bg-[#1f2933]">
                    <span className="inline-flex items-center gap-1 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
                      <ImageIcon className="h-3 w-3" />
                      <span>参考图 {char.referenceImages.length} 张</span>
                    </span>
                    <div className="flex -space-x-1.5">
                      {char.referenceImages.slice(0, 3).map((src, idx) => (
                        <img
                          key={`${char.id}-thumb-${idx}`}
                          src={src}
                          alt={`${char.name} 参考图 ${idx + 1}`}
                          className="h-6 w-6 rounded-md border border-white object-cover dark:border-[#161d24]"
                        />
                      ))}
                    </div>
                  </div>
                )}
              </div>

              <button
                type="button"
                onClick={() => void onStartChat(char.id)}
                className="bg-accent-soft text-accent mt-4 flex w-full items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-medium transition-colors hover:opacity-90"
              >
                <MessageCircle className="h-3.5 w-3.5" />
                <span>开始对话</span>
              </button>
            </div>
          ))}

          {/* Quick Add Tile */}
          <button
            type="button"
            onClick={() => openCreator('agent')}
            className="flex min-h-[168px] flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-[#E5E7EB] bg-white/60 p-4 text-slate-500 transition-colors hover:border-teal-500/50 hover:text-slate-800 dark:border-[#27323f] dark:bg-[#161d24]/50 dark:text-slate-400 dark:hover:text-slate-200"
          >
            <div className="bg-accent-soft text-accent flex h-10 w-10 items-center justify-center rounded-xl">
              <Plus className="h-5 w-5" />
            </div>
            <span className="text-xs font-medium">用设定文档生成新角色</span>
          </button>
        </div>
        )}
      </div>

      <CharacterCreatorModal
        open={creatorOpen}
        initialTab={creatorTab}
        editingCharacter={editingCharacter}
        characters={characters}
        worldBooks={worldBooks}
        onClose={() => {
          setCreatorOpen(false);
          setEditingCharacter(null);
        }}
        onSaveCharacter={onSaveCharacter}
        onSaveAndStartChat={async (card, changedWorldBooks) => {
          const saved = await onSaveCharacter(card, changedWorldBooks);
          await onStartChat(saved.id);
        }}
        onOpenApiSettings={onOpenApiSettings}
      />
    </div>
  );
}
