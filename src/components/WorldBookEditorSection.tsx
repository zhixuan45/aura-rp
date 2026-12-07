import {
  AlertTriangle,
  BookOpen,
  Link2,
  Plus,
  Trash2,
  Unlink,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import type {
  CharacterCard,
  WorldBook,
  WorldBookEntry,
  WorldInfoDraft,
} from '../types/models';

export function createStableId(prefix: string): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return `${prefix}-${crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
}

export function cloneWorldBookEntry(entry: WorldBookEntry): WorldBookEntry {
  return {
    ...entry,
    keys: [...(entry.keys ?? [])],
    ...(entry.secondaryKeys !== undefined
      ? { secondaryKeys: [...entry.secondaryKeys] }
      : {}),
  };
}

export function cloneWorldBook(book: WorldBook): WorldBook {
  return {
    ...book,
    entries: (book.entries ?? []).map(cloneWorldBookEntry),
  };
}

function areStringArraysEqual(a?: string[], b?: string[]): boolean {
  const left = a ?? [];
  const right = b ?? [];
  if (left.length !== right.length) return false;
  return left.every((val, idx) => val === right[idx]);
}

export function areWorldBooksEqual(a: WorldBook, b: WorldBook): boolean {
  if (a.id !== b.id || a.title !== b.title) return false;
  const entriesA = a.entries ?? [];
  const entriesB = b.entries ?? [];
  if (entriesA.length !== entriesB.length) return false;

  return entriesA.every((entryA, idx) => {
    const entryB = entriesB[idx];
    if (!entryB) return false;
    return (
      entryA.id === entryB.id &&
      entryA.title === entryB.title &&
      entryA.content === entryB.content &&
      entryA.enabled === entryB.enabled &&
      entryA.useRegex === entryB.useRegex &&
      entryA.caseSensitive === entryB.caseSensitive &&
      entryA.priority === entryB.priority &&
      areStringArraysEqual(entryA.keys, entryB.keys) &&
      areStringArraysEqual(entryA.secondaryKeys, entryB.secondaryKeys)
    );
  });
}

export function buildWorldBookFromDrafts(
  bookId: string,
  characterName: string,
  drafts: WorldInfoDraft[],
  existingBook?: WorldBook,
): WorldBook {
  const trimmedName = characterName.trim();
  const defaultTitle = trimmedName ? `${trimmedName} 的世界书` : 'AI 生成世界书';
  const existingEntries = existingBook?.entries ?? [];

  return {
    id: bookId,
    title: existingBook?.title?.trim() ? existingBook.title : defaultTitle,
    entries: drafts.map((draft, idx) => {
      const existing = existingEntries[idx];
      return {
        ...(existing ? cloneWorldBookEntry(existing) : {}),
        id: existing?.id || `${bookId}-entry-${idx + 1}`,
        title: draft.title.trim() || `词条 ${idx + 1}`,
        keys: [...(draft.keywords ?? [])],
        content: draft.content,
        enabled: existing?.enabled ?? true,
      };
    }),
  };
}

function parseKeysInput(raw: string): string[] {
  return raw
    .split(/[,，、]/)
    .map((item) => item.trim())
    .filter(Boolean);
}

interface WorldBookEditorSectionProps {
  characterName: string;
  editingCharacterId: string | null;
  allCharacters: CharacterCard[];
  persistedWorldBooks: WorldBook[];
  linkedWorldBookIds: string[];
  draftWorldBooksById: Record<string, WorldBook>;
  selectedWorldBookId: string | null;
  unlockedSharedBookIds: string[];
  onSelectBook: (id: string | null) => void;
  onLinkExistingBook: (bookId: string) => void;
  onCreateNewBook: () => void;
  onUnlinkBook: (bookId: string) => void;
  onUpdateBook: (book: WorldBook) => void;
  onUnlockSharedBook: (bookId: string) => void;
}

export function WorldBookEditorSection({
  characterName,
  editingCharacterId,
  allCharacters,
  persistedWorldBooks,
  linkedWorldBookIds,
  draftWorldBooksById,
  selectedWorldBookId,
  unlockedSharedBookIds,
  onSelectBook,
  onLinkExistingBook,
  onCreateNewBook,
  onUnlinkBook,
  onUpdateBook,
  onUnlockSharedBook,
}: WorldBookEditorSectionProps) {
  const [linkPickerOpen, setLinkPickerOpen] = useState(false);

  const persistedById = useMemo(() => {
    const map = new Map<string, WorldBook>();
    for (const book of persistedWorldBooks) {
      map.set(book.id, book);
    }
    return map;
  }, [persistedWorldBooks]);

  const linkedBooks = useMemo(() => {
    const seen = new Set<string>();
    const list: WorldBook[] = [];
    for (const id of linkedWorldBookIds) {
      if (seen.has(id)) continue;
      seen.add(id);
      const resolved = draftWorldBooksById[id] ?? persistedById.get(id);
      if (resolved) {
        list.push(resolved);
      }
    }
    return list;
  }, [linkedWorldBookIds, draftWorldBooksById, persistedById]);

  const availableToLink = useMemo(() => {
    const linkedSet = new Set(linkedWorldBookIds);
    return persistedWorldBooks.filter((book) => !linkedSet.has(book.id));
  }, [persistedWorldBooks, linkedWorldBookIds]);

  const activeBook = useMemo(() => {
    if (linkedBooks.length === 0) return null;
    if (selectedWorldBookId) {
      const found = linkedBooks.find((b) => b.id === selectedWorldBookId);
      if (found) return found;
    }
    return linkedBooks[0];
  }, [linkedBooks, selectedWorldBookId]);

  const getOtherCharactersUsingBook = (bookId: string): CharacterCard[] =>
    allCharacters.filter(
      (char) =>
        char.id !== editingCharacterId &&
        (char.worldInfoIds ?? []).includes(bookId),
    );

  const activeOtherCharacters = activeBook
    ? getOtherCharactersUsingBook(activeBook.id)
    : [];
  const isSharedActiveBook = activeOtherCharacters.length > 0;
  const isEditingLocked =
    Boolean(activeBook) &&
    isSharedActiveBook &&
    !unlockedSharedBookIds.includes(activeBook!.id);

  const currentCharDisplayName = characterName.trim() || '当前角色';

  const handleTitleChange = (nextTitle: string) => {
    if (!activeBook || isEditingLocked) return;
    onUpdateBook({
      ...cloneWorldBook(activeBook),
      title: nextTitle,
    });
  };

  const handleAddEntry = () => {
    if (!activeBook || isEditingLocked) return;
    const nextEntry: WorldBookEntry = {
      id: createStableId('wb-entry'),
      title: '',
      keys: [],
      content: '',
      enabled: true,
    };
    onUpdateBook({
      ...cloneWorldBook(activeBook),
      entries: [...(activeBook.entries ?? []).map(cloneWorldBookEntry), nextEntry],
    });
  };

  const handleUpdateEntry = (entryId: string, updatedEntry: WorldBookEntry) => {
    if (!activeBook || isEditingLocked) return;
    onUpdateBook({
      ...cloneWorldBook(activeBook),
      entries: (activeBook.entries ?? []).map((item) =>
        item.id === entryId ? cloneWorldBookEntry(updatedEntry) : cloneWorldBookEntry(item),
      ),
    });
  };

  const handleRemoveEntry = (entryId: string) => {
    if (!activeBook || isEditingLocked) return;
    onUpdateBook({
      ...cloneWorldBook(activeBook),
      entries: (activeBook.entries ?? [])
        .filter((item) => item.id !== entryId)
        .map(cloneWorldBookEntry),
    });
  };

  return (
    <div className="space-y-4">
      {/* Header & actions */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA]/80 px-4 py-3 dark:border-[#27323f] dark:bg-[#1f2933]/60">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5 text-sm font-semibold text-slate-900 dark:text-slate-100">
            <BookOpen className="text-accent h-4 w-4 shrink-0" />
            <span>关联世界书</span>
            {linkedBooks.length > 0 && (
              <span className="rounded-full bg-teal-500/12 px-2 py-0.5 text-[11px] font-medium text-teal-700 dark:text-teal-300">
                {linkedBooks.length} 本
              </span>
            )}
          </div>
          <p className="mt-0.5 text-[11.5px] text-slate-500 dark:text-slate-400">
            关联的世界书将用于该角色的所有对话
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setLinkPickerOpen((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium transition-colors ${
              linkPickerOpen
                ? 'border-teal-500/50 bg-teal-500/10 text-teal-700 dark:text-teal-300'
                : 'border-[#E5E7EB] bg-white text-slate-700 hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200'
            }`}
          >
            <Link2 className="h-3.5 w-3.5" />
            <span>关联已有书</span>
          </button>
          <button
            type="button"
            onClick={() => {
              setLinkPickerOpen(false);
              onCreateNewBook();
            }}
            className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white transition-colors"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>新建世界书</span>
          </button>
        </div>
      </div>

      {/* Link existing world book picker */}
      {linkPickerOpen && (
        <div className="rounded-2xl border border-teal-500/30 bg-teal-500/5 p-3.5 dark:bg-teal-500/10">
          <div className="mb-2 flex items-center justify-between gap-2">
            <span className="text-xs font-semibold text-slate-800 dark:text-slate-100">
              选择已有世界书关联到「{currentCharDisplayName}」
            </span>
            <button
              type="button"
              onClick={() => setLinkPickerOpen(false)}
              className="text-[11px] text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
            >
              收起
            </button>
          </div>
          {availableToLink.length === 0 ? (
            <p className="text-xs text-slate-500 dark:text-slate-400">
              暂无可额外关联的已有世界书，可点击右上角「新建世界书」。
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {availableToLink.map((book) => {
                const owners = getOtherCharactersUsingBook(book.id);
                return (
                  <div
                    key={book.id}
                    className="flex items-center justify-between gap-2 rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 dark:border-[#27323f] dark:bg-[#161d24]"
                  >
                    <div className="min-w-0">
                      <div className="truncate text-xs font-medium text-slate-800 dark:text-slate-100">
                        {book.title || '未命名世界书'}
                      </div>
                      <div className="mt-0.5 truncate text-[11px] text-slate-500 dark:text-slate-400">
                        {book.entries.length} 条词条
                        {owners.length > 0
                          ? ` · 当前用于 ${owners.map((c) => c.name).join('、')}`
                          : ''}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        onLinkExistingBook(book.id);
                        setLinkPickerOpen(false);
                      }}
                      className="shrink-0 rounded-lg bg-teal-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-teal-700"
                    >
                      关联
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Empty state or list + editor */}
      {linkedBooks.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA]/60 p-8 text-center dark:border-[#27323f] dark:bg-[#1f2933]/40">
          <div className="bg-accent-soft text-accent mx-auto flex h-11 w-11 items-center justify-center rounded-2xl">
            <BookOpen className="h-5 w-5" />
          </div>
          <p className="mt-3 text-sm font-medium text-slate-800 dark:text-slate-100">
            尚未关联世界书
          </p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            关联已有世界书或新建一本专属世界书，用于该角色的所有对话。
          </p>
          <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
            {availableToLink.length > 0 && (
              <button
                type="button"
                onClick={() => setLinkPickerOpen(true)}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
              >
                <Link2 className="h-3.5 w-3.5" />
                <span>关联已有书</span>
              </button>
            )}
            <button
              type="button"
              onClick={onCreateNewBook}
              className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium text-white"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>新建世界书</span>
            </button>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-[260px_minmax(0,1fr)]">
          {/* Linked books list */}
          <div className="space-y-2">
            <div className="px-1 text-[11px] font-medium text-slate-500 dark:text-slate-400">
              已关联列表（{linkedBooks.length}）
            </div>
            <div className="space-y-2">
              {linkedBooks.map((book) => {
                const isSelected = activeBook?.id === book.id;
                const persisted = persistedById.get(book.id);
                const isDirty = !persisted || !areWorldBooksEqual(book, persisted);
                const otherUsers = getOtherCharactersUsingBook(book.id);
                const enabledCount = book.entries.filter((e) => e.enabled).length;

                return (
                  <div
                    key={book.id}
                    role="button"
                    tabIndex={0}
                    onClick={() => onSelectBook(book.id)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        onSelectBook(book.id);
                      }
                    }}
                    className={`w-full cursor-pointer rounded-xl border p-3 text-left transition-colors ${
                      isSelected
                        ? 'border-teal-500 bg-teal-500/8 dark:bg-teal-500/12'
                        : 'border-[#E5E7EB] bg-white hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#161d24]'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-semibold text-slate-900 dark:text-slate-100">
                          {book.title || '未命名世界书'}
                        </div>
                        <div className="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
                          {book.entries.length} 条词条（启用 {enabledCount}）
                        </div>
                      </div>
                      <button
                        type="button"
                        title="解除关联"
                        aria-label={`解除关联 ${book.title || '未命名世界书'}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onUnlinkBook(book.id);
                        }}
                        className="inline-flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-slate-500 hover:bg-rose-50 hover:text-rose-600 dark:text-slate-400 dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                      >
                        <Unlink className="h-3 w-3" />
                        <span>解除关联</span>
                      </button>
                    </div>

                    {(isDirty || otherUsers.length > 0) && (
                      <div className="mt-2 flex flex-wrap gap-1.5">
                        {isDirty && (
                          <span className="rounded-md bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-300">
                            未保存
                          </span>
                        )}
                        {otherUsers.length > 0 && (
                          <span className="rounded-md bg-sky-500/15 px-1.5 py-0.5 text-[10px] font-medium text-sky-700 dark:text-sky-300">
                            共享（共 {otherUsers.length + 1} 个角色）
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          {/* Active book editor */}
          {activeBook && (
            <div className="min-w-0 space-y-3.5 rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-4 dark:border-[#27323f] dark:bg-[#1f2933]/50">
              {/* Shared scope warning */}
              {isSharedActiveBook && (
                <div
                  className={`rounded-xl border p-3 text-xs ${
                    isEditingLocked
                      ? 'border-amber-500/40 bg-amber-500/10 text-amber-900 dark:text-amber-200'
                      : 'border-sky-500/35 bg-sky-500/10 text-sky-900 dark:text-sky-200'
                  }`}
                >
                  <div className="flex items-start gap-2">
                    <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" />
                    <div className="min-w-0 flex-1 space-y-1.5">
                      <div className="font-semibold">
                        共享世界书影响范围：共 {activeOtherCharacters.length + 1} 个角色
                      </div>
                      <p className="text-[11.5px] leading-relaxed opacity-90">
                        当前与{' '}
                        <span className="font-semibold">
                          {activeOtherCharacters.map((c) => c.name).join('、')}
                        </span>{' '}
                        共享。修改书名或词条并保存后，将同步影响「{currentCharDisplayName}」及上述所有角色的所有对话。
                      </p>
                      {isEditingLocked ? (
                        <div className="flex flex-wrap items-center gap-2 pt-1">
                          <button
                            type="button"
                            onClick={() => onUnlockSharedBook(activeBook.id)}
                            className="rounded-lg bg-amber-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-amber-700"
                          >
                            确认影响范围并编辑
                          </button>
                          <button
                            type="button"
                            onClick={() => onUnlinkBook(activeBook.id)}
                            className="rounded-lg border border-amber-600/30 bg-white/80 px-2.5 py-1 text-[11px] font-medium text-amber-800 hover:bg-white dark:bg-slate-900/40 dark:text-amber-200"
                          >
                            仅解除关联
                          </button>
                        </div>
                      ) : (
                        <div className="text-[11px] font-medium opacity-80">
                          已确认影响范围，当前可直接编辑（若放弃修改可点击弹窗底部「取消」）。
                        </div>
                      )}
                    </div>
                  </div>
                </div>
              )}

              {/* Book title */}
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                  世界书名称
                </label>
                <input
                  value={activeBook.title}
                  disabled={isEditingLocked}
                  onChange={(e) => handleTitleChange(e.target.value)}
                  placeholder="例如：星海编年史设定集"
                  className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 disabled:cursor-not-allowed disabled:opacity-65 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                />
              </div>

              {/* Entries header */}
              <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                <span className="text-xs font-semibold text-slate-700 dark:text-slate-200">
                  词条列表（{activeBook.entries.length}）
                </span>
                <button
                  type="button"
                  disabled={isEditingLocked}
                  onClick={handleAddEntry}
                  className="inline-flex items-center gap-1 rounded-xl border border-[#E5E7EB] bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 disabled:cursor-not-allowed disabled:opacity-50 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                >
                  <Plus className="h-3.5 w-3.5" />
                  <span>新增词条</span>
                </button>
              </div>

              {/* Entries list */}
              {activeBook.entries.length === 0 ? (
                <div className="rounded-xl border border-dashed border-[#E5E7EB] bg-white/70 p-5 text-center text-xs text-slate-500 dark:border-[#27323f] dark:bg-[#161d24]/60 dark:text-slate-400">
                  这本书还没有词条，点击「新增词条」添加关键词与设定内容。
                </div>
              ) : (
                <div className="space-y-3">
                  {activeBook.entries.map((entry, idx) => (
                    <WorldBookEntryCard
                      key={entry.id}
                      entry={entry}
                      index={idx}
                      disabled={isEditingLocked}
                      onChange={(updated) => handleUpdateEntry(entry.id, updated)}
                      onRemove={() => handleRemoveEntry(entry.id)}
                    />
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function WorldBookEntryCard({
  entry,
  index,
  disabled,
  onChange,
  onRemove,
}: {
  entry: WorldBookEntry;
  index: number;
  disabled: boolean;
  onChange: (updated: WorldBookEntry) => void;
  onRemove: () => void;
}) {
  const [keysText, setKeysText] = useState(() => (entry.keys ?? []).join(', '));

  useEffect(() => {
    const normalizedCurrent = parseKeysInput(keysText);
    if (!areStringArraysEqual(normalizedCurrent, entry.keys ?? [])) {
      setKeysText((entry.keys ?? []).join(', '));
    }
    // Only sync when external entry.id or entry.keys changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [entry.id, entry.keys]);

  const preservedFlags: string[] = [];
  if (entry.useRegex) preservedFlags.push('正则');
  if (entry.caseSensitive) preservedFlags.push('区分大小写');
  if (entry.priority !== undefined) preservedFlags.push(`优先级 ${entry.priority}`);
  if (entry.secondaryKeys && entry.secondaryKeys.length > 0) {
    preservedFlags.push(`次关键词 ${entry.secondaryKeys.length} 个`);
  }

  return (
    <div className="space-y-2.5 rounded-xl border border-[#E5E7EB] bg-white p-3 dark:border-[#27323f] dark:bg-[#161d24]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0 flex-1">
          <input
            value={entry.title}
            disabled={disabled}
            onChange={(e) =>
              onChange({
                ...cloneWorldBookEntry(entry),
                title: e.target.value,
              })
            }
            placeholder={`词条 ${index + 1} 标题`}
            className="w-full rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/70 px-2.5 py-1.5 text-xs font-semibold text-slate-900 outline-none focus:border-teal-500 disabled:cursor-not-allowed disabled:opacity-65 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
          />
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            role="switch"
            aria-checked={entry.enabled}
            disabled={disabled}
            onClick={() =>
              onChange({
                ...cloneWorldBookEntry(entry),
                enabled: !entry.enabled,
              })
            }
            className={`inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-60 ${
              entry.enabled
                ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                : 'bg-slate-200/80 text-slate-600 dark:bg-slate-700/60 dark:text-slate-300'
            }`}
          >
            <span>{entry.enabled ? '已启用' : '已停用'}</span>
          </button>

          <button
            type="button"
            disabled={disabled}
            title="删除词条"
            aria-label={`删除词条 ${entry.title || index + 1}`}
            onClick={onRemove}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-50 hover:text-rose-600 disabled:cursor-not-allowed disabled:opacity-40 dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div>
        <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
          触发关键词（逗号分隔，留空表示常驻词条）
        </label>
        <input
          value={keysText}
          disabled={disabled}
          onChange={(e) => {
            const raw = e.target.value;
            setKeysText(raw);
            onChange({
              ...cloneWorldBookEntry(entry),
              keys: parseKeysInput(raw),
            });
          }}
          onBlur={() => {
            setKeysText((entry.keys ?? []).join(', '));
          }}
          placeholder="例如：星海, 观测站, 古代遗迹"
          className="w-full rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/70 px-2.5 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 disabled:cursor-not-allowed disabled:opacity-65 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
        />
      </div>

      <div>
        <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
          词条内容
        </label>
        <textarea
          rows={3}
          value={entry.content}
          disabled={disabled}
          onChange={(e) =>
            onChange({
              ...cloneWorldBookEntry(entry),
              content: e.target.value,
            })
          }
          placeholder="命中关键词时注入的世界观、地点或关系设定…"
          className="w-full rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/70 px-2.5 py-1.5 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 disabled:cursor-not-allowed disabled:opacity-65 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
        />
      </div>

      {preservedFlags.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
          {preservedFlags.map((flag) => (
            <span
              key={flag}
              className="rounded-md bg-[#F7F8FA] px-2 py-0.5 text-[10px] text-slate-500 ring-1 ring-[#E5E7EB] dark:bg-[#1f2933] dark:text-slate-400 dark:ring-[#27323f]"
            >
              {flag} · 已保留
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
