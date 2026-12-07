import {
  BookOpen,
  Camera,
  CheckCircle2,
  FileText,
  ImagePlus,
  Loader2,
  MessageCircle,
  RotateCcw,
  Sparkles,
  Tag,
  Upload,
  User,
  Wand2,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { createAvatarSvg, SAMPLE_LORE_DOCUMENT } from '../data/demoData';
import {
  generateCharacterFromDoc,
  generateUserPersona,
  parseSillyTavernCardFile,
  readImageFileAsDataUrl,
} from '../services/tauriBridge';
import type {
  CharacterCard,
  CharacterDraftResult,
  WorldBook,
  WorldInfoDraft,
} from '../types/models';
import { Avatar } from './Avatar';
import {
  areWorldBooksEqual,
  buildWorldBookFromDrafts,
  cloneWorldBook,
  createStableId,
  WorldBookEditorSection,
} from './WorldBookEditorSection';

export type CreatorTab = 'agent' | 'manual' | 'import' | 'worldbooks';

interface CharacterCreatorModalProps {
  open: boolean;
  initialTab?: CreatorTab;
  editingCharacter?: CharacterCard | null;
  characters: CharacterCard[];
  worldBooks: WorldBook[];
  onClose: () => void;
  onSaveCharacter: (
    card: CharacterCard,
    worldBooks?: WorldBook[],
  ) => Promise<CharacterCard>;
  onSaveAndStartChat: (
    card: CharacterCard,
    worldBooks?: WorldBook[],
  ) => Promise<void>;
  onOpenApiSettings?: () => void;
}

const STYLE_HINTS = ['日系治愈', '悬疑推理', '赛博朋克', '古风仙侠'];

export function CharacterCreatorModal({
  open,
  initialTab = 'agent',
  editingCharacter = null,
  characters,
  worldBooks,
  onClose,
  onSaveCharacter,
  onSaveAndStartChat,
  onOpenApiSettings,
}: CharacterCreatorModalProps) {
  const [tab, setTab] = useState<CreatorTab>(initialTab);

  // Agent Creator state
  const [sourceText, setSourceText] = useState('');
  const [docFileName, setDocFileName] = useState<string | null>(null);
  const [styleHint, setStyleHint] = useState<string | null>(null);
  const [genWorldInfo, setGenWorldInfo] = useState(true);
  const [genAppearanceTags, setGenAppearanceTags] = useState(true);
  const [genUserPersona, setGenUserPersona] = useState(true);
  const [genLowTierPrompt, setGenLowTierPrompt] = useState(true);
  const [refineInstruction, setRefineInstruction] = useState('');
  const [generating, setGenerating] = useState(false);
  const [generatingUserPersona, setGeneratingUserPersona] = useState(false);
  const [draftResult, setDraftResult] = useState<CharacterDraftResult | null>(null);

  // WorldBooks draft state
  const [linkedWorldBookIds, setLinkedWorldBookIds] = useState<string[]>([]);
  const [draftWorldBooksById, setDraftWorldBooksById] = useState<
    Record<string, WorldBook>
  >({});
  const [selectedWorldBookId, setSelectedWorldBookId] = useState<string | null>(null);
  const [unlockedSharedBookIds, setUnlockedSharedBookIds] = useState<string[]>([]);
  const [agentWorldBookId, setAgentWorldBookId] = useState<string | null>(null);
  const [importedWorldBookIds, setImportedWorldBookIds] = useState<string[]>([]);

  // Shared editable card fields (used by Agent preview, Manual, and Import)
  const [name, setName] = useState('');
  const [tagline, setTagline] = useState('');
  const [systemPrompt, setSystemPrompt] = useState('');
  const [lowTierPrompt, setLowTierPrompt] = useState('');
  const [firstMessage, setFirstMessage] = useState('');
  const [avatar, setAvatar] = useState('');
  const [referenceImages, setReferenceImages] = useState<string[]>([]);
  const [tagsText, setTagsText] = useState('');
  const [userPersonaName, setUserPersonaName] = useState('');
  const [userPersona, setUserPersona] = useState('');

  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const docInputRef = useRef<HTMLInputElement | null>(null);
  const stInputRef = useRef<HTMLInputElement | null>(null);
  const avatarInputRef = useRef<HTMLInputElement | null>(null);
  const refImagesInputRef = useRef<HTMLInputElement | null>(null);

  const persistedWorldBooksById = useMemo(() => {
    const map = new Map<string, WorldBook>();
    for (const book of worldBooks) {
      map.set(book.id, book);
    }
    return map;
  }, [worldBooks]);

  const resetAll = () => {
    setSourceText('');
    setDocFileName(null);
    setStyleHint(null);
    setRefineInstruction('');
    setDraftResult(null);
    setLinkedWorldBookIds([]);
    setDraftWorldBooksById({});
    setSelectedWorldBookId(null);
    setUnlockedSharedBookIds([]);
    setAgentWorldBookId(null);
    setImportedWorldBookIds([]);
    setName('');
    setTagline('');
    setSystemPrompt('');
    setLowTierPrompt('');
    setFirstMessage('');
    setAvatar('');
    setReferenceImages([]);
    setTagsText('');
    setUserPersonaName('');
    setUserPersona('');
    setErrorMsg(null);
  };

  useEffect(() => {
    if (!open) return;
    setErrorMsg(null);
    if (editingCharacter) {
      setTab(initialTab === 'worldbooks' ? 'worldbooks' : 'manual');
      setName(editingCharacter.name);
      setTagline(editingCharacter.tagline);
      setSystemPrompt(editingCharacter.systemPrompt);
      setLowTierPrompt(editingCharacter.lowTierPrompt ?? '');
      setFirstMessage(editingCharacter.firstMessage);
      setAvatar(editingCharacter.avatar);
      setReferenceImages(editingCharacter.referenceImages ?? []);
      setTagsText(editingCharacter.appearanceTags.join(', '));
      setUserPersonaName(editingCharacter.userPersonaName ?? '');
      setUserPersona(editingCharacter.userPersona ?? '');
      setDraftResult(null);

      const initialLinked = Array.from(new Set(editingCharacter.worldInfoIds ?? []));
      setLinkedWorldBookIds(initialLinked);
      setDraftWorldBooksById({});
      setUnlockedSharedBookIds([]);
      setAgentWorldBookId(null);
      setImportedWorldBookIds([]);
      const firstExisting =
        initialLinked.find((id) => worldBooks.some((b) => b.id === id)) ?? null;
      setSelectedWorldBookId(firstExisting);
    } else {
      setTab(initialTab);
      resetAll();
    }
    // Only re-initialize when opening or switching editingCharacter / initialTab
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, initialTab, editingCharacter]);

  if (!open) return null;

  const handleCancel = () => {
    resetAll();
    onClose();
  };

  const agentWorldBook = agentWorldBookId
    ? draftWorldBooksById[agentWorldBookId] ??
      persistedWorldBooksById.get(agentWorldBookId) ??
      null
    : null;

  const importedBooksPreview = importedWorldBookIds
    .map((id) => draftWorldBooksById[id] ?? persistedWorldBooksById.get(id))
    .filter((book): book is WorldBook => Boolean(book));

  const applyDraftToFields = (res: CharacterDraftResult) => {
    setDraftResult(res);
    setName(res.card.name);
    setTagline(res.card.tagline);
    setSystemPrompt(res.card.systemPrompt);
    setLowTierPrompt(res.card.lowTierPrompt ?? '');
    setFirstMessage(res.card.firstMessage);
    setAvatar((prev) => res.card.avatar || prev);
    setReferenceImages((prev) =>
      prev.length > 0 ? prev : res.card.referenceImages ?? [],
    );
    setTagsText(res.card.appearanceTags.join(', '));
    setUserPersonaName(res.card.userPersonaName ?? '');
    setUserPersona(res.card.userPersona ?? '');

    if (res.worldInfo.length > 0) {
      const bookId = agentWorldBookId ?? createStableId('wb-ai');
      const existingBook =
        draftWorldBooksById[bookId] ?? persistedWorldBooksById.get(bookId);
      const nextBook = buildWorldBookFromDrafts(
        bookId,
        res.card.name,
        res.worldInfo,
        existingBook,
      );
      setAgentWorldBookId(bookId);
      setDraftWorldBooksById((prev) => ({
        ...prev,
        [bookId]: nextBook,
      }));
      setLinkedWorldBookIds((prev) =>
        prev.includes(bookId) ? prev : [...prev, bookId],
      );
      setSelectedWorldBookId(bookId);
    } else if (agentWorldBookId) {
      const removedId = agentWorldBookId;
      setAgentWorldBookId(null);
      setLinkedWorldBookIds((prev) => prev.filter((id) => id !== removedId));
      setDraftWorldBooksById((prev) => {
        const next = { ...prev };
        delete next[removedId];
        return next;
      });
      setSelectedWorldBookId((prev) => (prev === removedId ? null : prev));
    }
  };

  const handleLoadLoreFile = async (file: File) => {
    setErrorMsg(null);
    try {
      const text = await file.text();
      setDocFileName(file.name);
      setSourceText(text);
    } catch {
      setErrorMsg('读取设定文件失败，请确认文件为 UTF-8 文本或 Markdown');
    }
  };

  const handleRunAgent = async (withRefine = false) => {
    if (!sourceText.trim()) {
      setErrorMsg('请先上传设定文档或输入角色背景描述');
      return;
    }
    setErrorMsg(null);
    setGenerating(true);
    try {
      const currentTags = tagsText
        .split(/[,，、]/)
        .map((t) => t.trim())
        .filter(Boolean);
      const currentDraftWorldInfo: WorldInfoDraft[] = (
        agentWorldBook?.entries ?? []
      ).map((entry) => ({
        title: entry.title,
        keywords: [...(entry.keys ?? [])],
        content: entry.content,
      }));
      const res = await generateCharacterFromDoc({
        sourceText,
        fileName: docFileName,
        styleHint,
        generateWorldInfo: genWorldInfo,
        generateAppearanceTags: genAppearanceTags,
        generateUserPersona: genUserPersona,
        generateLowTierPrompt: genLowTierPrompt,
        refineInstruction: withRefine ? refineInstruction.trim() || null : null,
        currentDraft:
          withRefine && (name.trim() || systemPrompt.trim() || firstMessage.trim())
            ? {
                name: name.trim(),
                tagline: tagline.trim(),
                systemPrompt: systemPrompt.trim(),
                lowTierPrompt: lowTierPrompt.trim(),
                firstMessage: firstMessage.trim(),
                appearanceTags: currentTags,
                worldInfo: currentDraftWorldInfo,
                userPersonaName: userPersonaName.trim(),
                userPersona: userPersona.trim(),
              }
            : null,
      });
      applyDraftToFields(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '模型网关智能解析失败');
    } finally {
      setGenerating(false);
    }
  };

  const handleAutoGenerateUserPersona = async () => {
    if (!name.trim() && !systemPrompt.trim() && !sourceText.trim()) {
      setErrorMsg('请先填写角色名称或角色设定，再自动生成对应用户人设');
      return;
    }
    setErrorMsg(null);
    setGeneratingUserPersona(true);
    try {
      const res = await generateUserPersona({
        characterName: name.trim() || '未命名角色',
        tagline: tagline.trim(),
        systemPrompt: systemPrompt.trim(),
        sourceText: sourceText.trim() || undefined,
      });
      setUserPersonaName(res.userPersonaName);
      setUserPersona(res.userPersona);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '自动生成用户人设失败');
    } finally {
      setGeneratingUserPersona(false);
    }
  };

  const handleImportStFile = async (file: File) => {
    setErrorMsg(null);
    try {
      const parsed = await parseSillyTavernCardFile(file);
      setName(parsed.name ?? '');
      setTagline(parsed.tagline ?? '');
      setSystemPrompt(parsed.systemPrompt ?? '');
      setFirstMessage(parsed.firstMessage ?? '');
      setAvatar(parsed.avatar ?? '');
      if (parsed.referenceImages && parsed.referenceImages.length > 0) {
        setReferenceImages((prev) => {
          const combined = [...prev];
          for (const img of parsed.referenceImages ?? []) {
            if (!combined.includes(img) && combined.length < 6) {
              combined.push(img);
            }
          }
          return combined;
        });
      }
      setTagsText((parsed.appearanceTags ?? []).join(', '));

      const parsedBooks = (parsed.worldBooks ?? []).map((book, idx) => {
        const cloned = cloneWorldBook(book);
        return {
          ...cloned,
          id: cloned.id || createStableId(`st-world-${idx}`),
          title:
            cloned.title?.trim() || `${parsed.name ?? '导入角色'} 的世界书`,
        };
      });

      const prevImportedSet = new Set(importedWorldBookIds);
      const nextImportedIds = parsedBooks.map((b) => b.id);

      setDraftWorldBooksById((prev) => {
        const next = { ...prev };
        for (const oldId of prevImportedSet) {
          delete next[oldId];
        }
        for (const book of parsedBooks) {
          next[book.id] = book;
        }
        return next;
      });
      setLinkedWorldBookIds((prev) => {
        const withoutOld = prev.filter((id) => !prevImportedSet.has(id));
        const merged = [...withoutOld];
        for (const id of nextImportedIds) {
          if (!merged.includes(id)) merged.push(id);
        }
        return merged;
      });
      setImportedWorldBookIds(nextImportedIds);
      if (nextImportedIds.length > 0) {
        setSelectedWorldBookId(nextImportedIds[0]);
      } else if (selectedWorldBookId && prevImportedSet.has(selectedWorldBookId)) {
        setSelectedWorldBookId(null);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '解析 SillyTavern 角色卡失败');
    }
  };

  const handleUploadAvatar = async (file: File) => {
    setErrorMsg(null);
    try {
      const dataUrl = await readImageFileAsDataUrl(file, 256);
      setAvatar(dataUrl);
    } catch {
      setErrorMsg('读取头像图片失败');
    }
  };

  const handleUploadReferenceImages = async (files: FileList) => {
    setErrorMsg(null);
    const remaining = Math.max(0, 6 - referenceImages.length);
    if (remaining === 0) {
      setErrorMsg('最多支持上传 6 张角色参考图');
      return;
    }
    const selected = Array.from(files).slice(0, remaining);
    try {
      const encoded = await Promise.all(
        selected.map((file) => readImageFileAsDataUrl(file, 768)),
      );
      setReferenceImages((prev) => [...prev, ...encoded].slice(0, 6));
    } catch {
      setErrorMsg('读取参考图失败，请重试');
    }
  };

  const handleLinkExistingBook = (bookId: string) => {
    setLinkedWorldBookIds((prev) =>
      prev.includes(bookId) ? prev : [...prev, bookId],
    );
    setSelectedWorldBookId(bookId);
  };

  const handleCreateNewBook = () => {
    const baseName = (name.trim() || editingCharacter?.name || '角色').trim();
    const existingTitles = new Set(
      [
        ...worldBooks,
        ...Object.values(draftWorldBooksById),
      ].map((b) => b.title.trim()),
    );
    let candidateTitle = `${baseName} 的世界书`;
    let suffix = 2;
    while (existingTitles.has(candidateTitle)) {
      candidateTitle = `${baseName} 的世界书 ${suffix}`;
      suffix += 1;
    }

    const newBook: WorldBook = {
      id: createStableId('wb'),
      title: candidateTitle,
      entries: [],
    };
    setDraftWorldBooksById((prev) => ({
      ...prev,
      [newBook.id]: newBook,
    }));
    setLinkedWorldBookIds((prev) => [...prev, newBook.id]);
    setSelectedWorldBookId(newBook.id);
  };

  const handleUnlinkBook = (bookId: string) => {
    const remainingIds = linkedWorldBookIds.filter((id) => id !== bookId);
    setLinkedWorldBookIds(remainingIds);
    setDraftWorldBooksById((prev) => {
      if (!(bookId in prev)) return prev;
      const next = { ...prev };
      delete next[bookId];
      return next;
    });
    setUnlockedSharedBookIds((prev) => prev.filter((id) => id !== bookId));
    setImportedWorldBookIds((prev) => prev.filter((id) => id !== bookId));
    if (agentWorldBookId === bookId) {
      setAgentWorldBookId(null);
    }
    if (selectedWorldBookId === bookId) {
      setSelectedWorldBookId(remainingIds[0] ?? null);
    }
  };

  const handleUpdateDraftBook = (book: WorldBook) => {
    setDraftWorldBooksById((prev) => ({
      ...prev,
      [book.id]: cloneWorldBook(book),
    }));
  };

  const handleUnlockSharedBook = (bookId: string) => {
    setUnlockedSharedBookIds((prev) =>
      prev.includes(bookId) ? prev : [...prev, bookId],
    );
  };

  const buildSavePayload = (): {
    card: CharacterCard;
    worldBooks?: WorldBook[];
  } => {
    const now = Date.now();
    const trimmedName = name.trim() || '未命名角色';
    const tags = tagsText
      .split(/[,，、]/)
      .map((t) => t.trim())
      .filter(Boolean);

    const finalWorldInfoIds = Array.from(new Set(linkedWorldBookIds));
    const changedBooks: WorldBook[] = [];
    for (const bookId of finalWorldInfoIds) {
      const draftBook = draftWorldBooksById[bookId];
      if (!draftBook) continue;
      const persisted = persistedWorldBooksById.get(bookId);
      if (!persisted || !areWorldBooksEqual(draftBook, persisted)) {
        const cloned = cloneWorldBook(draftBook);
        changedBooks.push({
          ...cloned,
          title: cloned.title.trim() || '未命名世界书',
        });
      }
    }

    return {
      card: {
        id: editingCharacter?.id ?? `char-${now}`,
        name: trimmedName,
        avatar: avatar || createAvatarSvg(trimmedName, '#0d9488', '#10b981'),
        tagline: tagline.trim() || '自定义 AI 角色',
        systemPrompt:
          systemPrompt.trim() || `你是 ${trimmedName}，请保持自然生动的对话风格。`,
        lowTierPrompt: lowTierPrompt.trim(),
        firstMessage:
          firstMessage.trim() || `你好，我是 ${trimmedName}。很高兴能和你开启这段故事。`,
        appearanceTags: tags,
        worldInfoIds: finalWorldInfoIds,
        referenceImages,
        userPersonaName: userPersonaName.trim(),
        userPersona: userPersona.trim(),
        createdAt: editingCharacter?.createdAt ?? now,
        updatedAt: now,
      },
      worldBooks: changedBooks.length > 0 ? changedBooks : undefined,
    };
  };

  const handleSave = async (startChat: boolean) => {
    if (!name.trim() || saving) {
      setErrorMsg('请填写角色名称后再保存');
      return;
    }
    if (!editingCharacter && !userPersona.trim()) {
      setErrorMsg('请为该角色对话撰写对应的用户人设，或点击「AI 自动生成」/使用文档生成');
      return;
    }
    setSaving(true);
    setErrorMsg(null);
    try {
      const { card, worldBooks: changedWorldBooks } = buildSavePayload();
      if (startChat) {
        await onSaveAndStartChat(card, changedWorldBooks);
      } else {
        await onSaveCharacter(card, changedWorldBooks);
      }
      resetAll();
      onClose();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '保存角色失败');
    } finally {
      setSaving(false);
    }
  };

  const modalTabs: {
    id: CreatorTab;
    label: string;
    icon: typeof Sparkles;
    badge?: number;
  }[] = editingCharacter
    ? [
        { id: 'manual', label: '基础设定', icon: FileText },
        {
          id: 'worldbooks',
          label: '世界书',
          icon: BookOpen,
          badge: linkedWorldBookIds.length,
        },
        { id: 'agent', label: '智能体造卡', icon: Sparkles },
        { id: 'import', label: '导入 ST 角色卡', icon: Upload },
      ]
    : [
        { id: 'agent', label: '智能体造卡', icon: Sparkles },
        { id: 'manual', label: '手动创建', icon: FileText },
        { id: 'import', label: '导入 ST 角色卡', icon: Upload },
        {
          id: 'worldbooks',
          label: '世界书',
          icon: BookOpen,
          badge: linkedWorldBookIds.length,
        },
      ];

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/55 backdrop-blur-xs md:items-center md:p-4"
      onClick={handleCancel}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="pb-safe flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-t-3xl border border-[#E5E7EB] bg-white shadow-2xl md:rounded-2xl dark:border-[#27323f] dark:bg-[#161d24]"
      >
        {/* Top Modal Header + Tabs */}
        <div className="space-y-2.5 border-b border-[#E5E7EB] px-4 py-3 md:px-6 dark:border-[#27323f]">
          <div className="flex items-center justify-between gap-2">
            <h2 className="min-w-0 truncate text-base font-semibold text-slate-900 dark:text-slate-100">
              {editingCharacter ? `编辑角色 · ${editingCharacter.name}` : '添加角色'}
            </h2>
            <button
              type="button"
              onClick={handleCancel}
              aria-label="关闭弹窗"
              className="shrink-0 rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
            >
              <X className="h-4 w-4" />
            </button>
          </div>

          <div className="flex flex-wrap gap-1 rounded-xl bg-[#F7F8FA] p-1 dark:bg-[#1f2933]">
            {modalTabs.map(({ id, label, icon: Icon, badge }) => {
              const active = tab === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => {
                    setTab(id);
                    setErrorMsg(null);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors ${
                    active
                      ? 'bg-white text-slate-900 shadow-xs dark:bg-[#161d24] dark:text-slate-100'
                      : 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'
                  }`}
                >
                  <Icon className={`h-3.5 w-3.5 ${active ? 'text-accent' : ''}`} />
                  <span>{label}</span>
                  {badge !== undefined && badge > 0 && (
                    <span className="rounded-full bg-teal-500/15 px-1.5 py-0.5 text-[10px] leading-none font-semibold text-teal-700 dark:text-teal-300">
                      {badge}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>

        {/* Error banner */}
        {errorMsg && (
          <div className="mx-4 mt-3 flex items-center justify-between gap-2 rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2 text-xs text-rose-700 md:mx-6 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300">
            <span className="flex-1">{errorMsg}</span>
            {onOpenApiSettings &&
              (errorMsg.includes('模型网关') || errorMsg.includes('API Key')) && (
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    onOpenApiSettings();
                  }}
                  className="shrink-0 rounded-lg border border-rose-300/70 bg-white/80 px-2.5 py-1 text-[11px] font-medium text-rose-700 hover:bg-white dark:border-rose-400/30 dark:bg-rose-500/20 dark:text-rose-200"
                >
                  去配置模型网关
                </button>
              )}
            <button type="button" onClick={() => setErrorMsg(null)}>
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Hidden shared image inputs */}
        <input
          ref={avatarInputRef}
          type="file"
          accept="image/*"
          className="hidden"
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (file) void handleUploadAvatar(file);
            e.target.value = '';
          }}
        />
        <input
          ref={refImagesInputRef}
          type="file"
          accept="image/*"
          multiple
          className="hidden"
          onChange={(e) => {
            if (e.target.files && e.target.files.length > 0) {
              void handleUploadReferenceImages(e.target.files);
            }
            e.target.value = '';
          }}
        />

        {/* Modal Body */}
        <div className="ml-scroll flex-1 overflow-y-auto p-4 md:p-6">
          {tab === 'agent' && (
            <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
              {/* Left: Document Input & Agent Controls */}
              <div className="space-y-3.5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-slate-700 dark:text-slate-200">
                    1. 上传或粘贴设定文档
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setDocFileName('白露_人物设定集.md');
                      setSourceText(SAMPLE_LORE_DOCUMENT);
                    }}
                    className="text-accent text-xs font-medium hover:underline"
                  >
                    载入示例设定文档
                  </button>
                </div>

                <input
                  ref={docInputRef}
                  type="file"
                  accept=".md,.txt,.json"
                  className="hidden"
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    if (file) void handleLoadLoreFile(file);
                    e.target.value = '';
                  }}
                />

                <div
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={(e) => {
                    e.preventDefault();
                    const file = e.dataTransfer.files?.[0];
                    if (file) void handleLoadLoreFile(file);
                  }}
                  onClick={() => docInputRef.current?.click()}
                  className="flex cursor-pointer items-center justify-between rounded-xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA] px-3.5 py-2.5 transition-colors hover:border-teal-500/50 dark:border-[#27323f] dark:bg-[#1f2933]"
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <FileText className="text-accent h-4 w-4 shrink-0" />
                    <span className="truncate text-xs text-slate-600 dark:text-slate-300">
                      {docFileName
                        ? `已载入：${docFileName}`
                        : '点击或拖入 .md / .txt / .json 人物设定文档'}
                    </span>
                  </div>
                  <span className="shrink-0 rounded-lg bg-white px-2 py-1 text-[11px] font-medium text-slate-600 shadow-xs dark:bg-[#161d24] dark:text-slate-300">
                    选择文件
                  </span>
                </div>

                <textarea
                  rows={7}
                  value={sourceText}
                  onChange={(e) => setSourceText(e.target.value)}
                  placeholder="也可直接粘贴人物小传、背景设定、外貌描写或对话台词…"
                  className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100"
                />

                {/* Style Hint Pills */}
                <div>
                  <div className="mb-1.5 text-[11.5px] font-medium text-slate-500 dark:text-slate-400">
                    叙事风格倾向（可选）
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {STYLE_HINTS.map((hint) => {
                      const active = styleHint === hint;
                      return (
                        <button
                          key={hint}
                          type="button"
                          onClick={() => setStyleHint(active ? null : hint)}
                          className={`rounded-full px-3 py-1 text-xs font-medium transition-colors ${
                            active
                              ? 'bg-accent text-white'
                              : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300 dark:hover:bg-white/10'
                          }`}
                        >
                          {hint}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Extraction Toggles */}
                <div className="space-y-2 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-3 dark:border-[#27323f] dark:bg-[#1f2933]/70">
                  <ToggleRow
                    label="自动提炼外观生图词"
                    checked={genAppearanceTags}
                    onChange={setGenAppearanceTags}
                  />
                  <ToggleRow
                    label="自动拆解世界书词条"
                    checked={genWorldInfo}
                    onChange={setGenWorldInfo}
                  />
                  <ToggleRow
                    label="自动生成对应用户人设"
                    checked={genUserPersona}
                    onChange={setGenUserPersona}
                  />
                  <ToggleRow
                    label="同时为低档模型编译强化指令"
                    checked={genLowTierPrompt}
                    onChange={setGenLowTierPrompt}
                  />
                </div>

                <button
                  type="button"
                  disabled={generating || !sourceText.trim()}
                  onClick={() => void handleRunAgent(false)}
                  className="bg-accent flex w-full items-center justify-center gap-2 rounded-xl py-2.5 text-xs font-semibold text-white transition-colors disabled:opacity-45"
                >
                  {generating ? (
                    <>
                      <Loader2 className="h-4 w-4 animate-spin" />
                      <span>智能体正在提炼角色设定…</span>
                    </>
                  ) : (
                    <>
                      <Wand2 className="h-4 w-4" />
                      <span>由智能体设计角色</span>
                    </>
                  )}
                </button>

                {/* 4-Step Progress Output */}
                {draftResult && (
                  <div className="space-y-1.5 rounded-xl border border-emerald-500/25 bg-emerald-500/8 p-3">
                    <div className="flex items-center justify-between text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
                      <span>智能体解析完成</span>
                      <span>
                        {draftResult.modelUsed
                          ? `模型网关 · ${draftResult.modelUsed}`
                          : '模型网关生成'}
                      </span>
                    </div>
                    {draftResult.agentSteps.map((step) => (
                      <div
                        key={step}
                        className="flex items-center gap-1.5 text-[11.5px] text-slate-700 dark:text-slate-200"
                      >
                        <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
                        <span>{step}</span>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Right: Live Editable Preview Card */}
              <div className="flex flex-col justify-between rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-4 dark:border-[#27323f] dark:bg-[#1f2933]/50">
                {!draftResult && !name ? (
                  <div className="flex flex-1 flex-col items-center justify-center py-12 text-center">
                    <div className="bg-accent-soft text-accent mb-3 flex h-12 w-12 items-center justify-center rounded-2xl">
                      <Sparkles className="h-6 w-6" />
                    </div>
                    <p className="text-sm font-medium text-slate-700 dark:text-slate-200">
                      实时角色卡预览区
                    </p>
                    <p className="mt-1 max-w-xs text-xs text-slate-400 dark:text-slate-500">
                      点击「载入示例设定文档」并运行智能体造卡，即可自动生成人设、开场白、生图标签与世界书词条。
                    </p>
                  </div>
                ) : (
                  <div className="space-y-3">
                    <div className="flex items-center gap-3">
                      <button
                        type="button"
                        title="点击上传自定义头像"
                        onClick={() => avatarInputRef.current?.click()}
                        className="group relative shrink-0 rounded-2xl focus:outline-none"
                      >
                        <Avatar src={avatar} name={name || '角'} size="lg" online />
                        <span className="absolute inset-0 flex items-center justify-center rounded-2xl bg-black/45 text-white opacity-0 transition-opacity group-hover:opacity-100">
                          <Camera className="h-4 w-4" />
                        </span>
                      </button>
                      <div className="min-w-0 flex-1 space-y-1.5">
                        <input
                          value={name}
                          onChange={(e) => setName(e.target.value)}
                          placeholder="角色名称"
                          className="w-full rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1 text-sm font-semibold text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                        />
                        <input
                          value={tagline}
                          onChange={(e) => setTagline(e.target.value)}
                          placeholder="一句话简介"
                          className="w-full rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1 text-xs text-slate-600 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-300"
                        />
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        onClick={() => avatarInputRef.current?.click()}
                        className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      >
                        <Camera className="h-3 w-3" />
                        <span>上传头像</span>
                      </button>
                      {avatar && (
                        <button
                          type="button"
                          onClick={() => setAvatar('')}
                          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
                        >
                          <RotateCcw className="h-3 w-3" />
                          <span>恢复默认头像</span>
                        </button>
                      )}
                    </div>

                    <ReferenceImagesBlock
                      images={referenceImages}
                      onAddClick={() => refImagesInputRef.current?.click()}
                      onRemove={(idx) =>
                        setReferenceImages((prev) => prev.filter((_, i) => i !== idx))
                      }
                    />

                    <div>
                      <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-slate-500 dark:text-slate-400">
                        <Tag className="h-3 w-3" />
                        <span>外观生图标签（逗号分隔）</span>
                      </label>
                      <input
                        value={tagsText}
                        onChange={(e) => setTagsText(e.target.value)}
                        className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      />
                    </div>

                    <div>
                      <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
                        System Prompt（人设与行为准则）
                      </label>
                      <textarea
                        rows={3}
                        value={systemPrompt}
                        onChange={(e) => setSystemPrompt(e.target.value)}
                        className="w-full rounded-xl border border-[#E5E7EB] bg-white p-2.5 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      />
                    </div>

                    <div>
                      <label className="mb-1 block text-[11px] font-medium text-teal-700 dark:text-teal-300">
                        低档模型强化指令（仅在低档日常聊天注入）
                      </label>
                      <textarea
                        rows={3}
                        value={lowTierPrompt}
                        onChange={(e) => setLowTierPrompt(e.target.value)}
                        placeholder="高档模型提炼的精简性格铁律、Few-Shot 对话示范与防 OOC 禁区…"
                        className="w-full rounded-xl border border-[#E5E7EB] bg-white p-2.5 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      />
                    </div>

                    <div>
                      <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
                        开场白预览
                      </label>
                      <textarea
                        rows={3}
                        value={firstMessage}
                        onChange={(e) => setFirstMessage(e.target.value)}
                        className="w-full rounded-xl border border-[#E5E7EB] bg-white p-2.5 text-xs leading-relaxed text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      />
                    </div>

                    <UserPersonaEditorBlock
                      userPersonaName={userPersonaName}
                      userPersona={userPersona}
                      onChangeName={setUserPersonaName}
                      onChangePersona={setUserPersona}
                      onAutoGenerate={() => void handleAutoGenerateUserPersona()}
                      generating={generatingUserPersona}
                      required={!editingCharacter}
                      compact
                    />

                    {agentWorldBook && agentWorldBook.entries.length > 0 && (
                      <div>
                        <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px] font-medium text-slate-500 dark:text-slate-400">
                          <div className="flex items-center gap-1">
                            <BookOpen className="h-3 w-3" />
                            <span>
                              {agentWorldBook.title} ({agentWorldBook.entries.length} 条词条)
                            </span>
                          </div>
                          <button
                            type="button"
                            onClick={() => {
                              setSelectedWorldBookId(agentWorldBook.id);
                              setTab('worldbooks');
                            }}
                            className="text-accent hover:underline"
                          >
                            前往世界书编辑
                          </button>
                        </div>
                        <div className="space-y-1.5">
                          {agentWorldBook.entries.map((entry) => (
                            <div
                              key={entry.id}
                              className="rounded-xl border border-[#E5E7EB] bg-white p-2.5 text-[11px] dark:border-[#27323f] dark:bg-[#161d24]"
                            >
                              <div className="flex items-center justify-between gap-2">
                                <span className="font-medium text-slate-800 dark:text-slate-200">
                                  {entry.title}
                                </span>
                                <button
                                  type="button"
                                  title="移除该世界书词条"
                                  onClick={() => {
                                    const remaining = agentWorldBook.entries.filter(
                                      (item) => item.id !== entry.id,
                                    );
                                    if (remaining.length === 0) {
                                      handleUnlinkBook(agentWorldBook.id);
                                    } else {
                                      handleUpdateDraftBook({
                                        ...agentWorldBook,
                                        entries: remaining,
                                      });
                                    }
                                  }}
                                  className="rounded p-0.5 text-slate-400 hover:bg-slate-100 hover:text-rose-500 dark:hover:bg-white/10"
                                >
                                  <X className="h-3 w-3" />
                                </button>
                              </div>
                              {entry.keys.length > 0 && (
                                <div className="mt-1 flex flex-wrap gap-1">
                                  {entry.keys.map((kw) => (
                                    <span
                                      key={kw}
                                      className="rounded bg-[#F7F8FA] px-1.5 py-0.5 text-[10px] text-slate-500 dark:bg-[#1f2933] dark:text-slate-400"
                                    >
                                      {kw}
                                    </span>
                                  ))}
                                </div>
                              )}
                              <p className="mt-1 line-clamp-2 text-slate-500 dark:text-slate-400">
                                {entry.content}
                              </p>
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* Quick Refine Bar */}
                    <div className="flex items-center gap-2 pt-1">
                      <input
                        value={refineInstruction}
                        onChange={(e) => setRefineInstruction(e.target.value)}
                        placeholder="智能体微调指令，如：语气更慵懒随性一点"
                        className="flex-1 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200"
                      />
                      <button
                        type="button"
                        disabled={generating || !refineInstruction.trim()}
                        onClick={() => void handleRunAgent(true)}
                        className="shrink-0 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-200 dark:hover:bg-white/10"
                      >
                        重新微调
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'manual' && (
            <div className="mx-auto max-w-xl space-y-3.5">
              <div className="rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-4 space-y-3 dark:border-[#27323f] dark:bg-[#1f2933]/50">
                {/* Custom Avatar row */}
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#E5E7EB] bg-white p-3 dark:border-[#27323f] dark:bg-[#161d24]">
                  <div className="flex items-center gap-3">
                    <button
                      type="button"
                      onClick={() => avatarInputRef.current?.click()}
                      className="group relative shrink-0 rounded-2xl"
                    >
                      <Avatar src={avatar} name={name || '角'} size="lg" online />
                      <span className="absolute inset-0 flex items-center justify-center rounded-2xl bg-black/45 text-white opacity-0 transition-opacity group-hover:opacity-100">
                        <Camera className="h-4 w-4" />
                      </span>
                    </button>
                    <div>
                      <div className="text-xs font-medium text-slate-800 dark:text-slate-100">
                        自定义头像
                      </div>
                      <div className="mt-0.5 text-[11px] text-slate-400">
                        自动缩放至 ≤256px，支持 PNG / JPG / WebP
                      </div>
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => avatarInputRef.current?.click()}
                      className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
                    >
                      <Camera className="h-3.5 w-3.5" />
                      <span>上传头像</span>
                    </button>
                    {avatar && (
                      <button
                        type="button"
                        onClick={() => setAvatar('')}
                        className="inline-flex items-center gap-1 rounded-lg px-2 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-white/10"
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                        <span>恢复默认头像</span>
                      </button>
                    )}
                  </div>
                </div>

                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    角色名称 *
                  </label>
                  <input
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="例如：星野璃音"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    一句话简介
                  </label>
                  <input
                    value={tagline}
                    onChange={(e) => setTagline(e.target.value)}
                    placeholder="例如：雨夜咖啡馆的温柔店长"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    人设提示词 (System Prompt)
                  </label>
                  <textarea
                    rows={4}
                    value={systemPrompt}
                    onChange={(e) => setSystemPrompt(e.target.value)}
                    placeholder="描述角色性格、背景与说话习惯…"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-teal-700 dark:text-teal-300">
                    低档模型强化指令（仅低档日常聊天注入）
                  </label>
                  <textarea
                    rows={3}
                    value={lowTierPrompt}
                    onChange={(e) => setLowTierPrompt(e.target.value)}
                    placeholder="可选：为低档/轻量模型补充精简口癖铁律、Few-Shot 对白示范与禁区…"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-xs leading-relaxed text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    开场白
                  </label>
                  <textarea
                    rows={3}
                    value={firstMessage}
                    onChange={(e) => setFirstMessage(e.target.value)}
                    placeholder="角色发出的第一句问候…"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    外观 / 场景标签（逗号分隔）
                  </label>
                  <input
                    value={tagsText}
                    onChange={(e) => setTagsText(e.target.value)}
                    placeholder="银灰短发, 咖啡馆, 治愈"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-white px-3 py-2 text-sm text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>

                <UserPersonaEditorBlock
                  userPersonaName={userPersonaName}
                  userPersona={userPersona}
                  onChangeName={setUserPersonaName}
                  onChangePersona={setUserPersona}
                  onAutoGenerate={() => void handleAutoGenerateUserPersona()}
                  generating={generatingUserPersona}
                  required={!editingCharacter}
                />

                <ReferenceImagesBlock
                  images={referenceImages}
                  onAddClick={() => refImagesInputRef.current?.click()}
                  onRemove={(idx) =>
                    setReferenceImages((prev) => prev.filter((_, i) => i !== idx))
                  }
                />
              </div>
            </div>
          )}

          {tab === 'import' && (
            <div className="mx-auto max-w-xl space-y-4">
              <input
                ref={stInputRef}
                type="file"
                accept=".json,.png"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (file) void handleImportStFile(file);
                  e.target.value = '';
                }}
              />
              <div
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  const file = e.dataTransfer.files?.[0];
                  if (file) void handleImportStFile(file);
                }}
                onClick={() => stInputRef.current?.click()}
                className="flex cursor-pointer flex-col items-center justify-center rounded-2xl border-2 border-dashed border-[#E5E7EB] bg-[#F7F8FA] px-4 py-8 text-center transition-colors hover:border-teal-500/60 dark:border-[#27323f] dark:bg-[#1f2933]"
              >
                <Upload className="text-accent mb-2 h-7 w-7" />
                <p className="text-sm font-medium text-slate-800 dark:text-slate-100">
                  点击或拖入 SillyTavern V2 角色卡
                </p>
                <p className="mt-1 text-xs text-slate-400 dark:text-slate-500">
                  自动读取 PNG tEXt/chara 块与 JSON 人设字段
                </p>
              </div>

              {name && (
                <div className="space-y-3 rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA]/80 p-4 dark:border-[#27323f] dark:bg-[#1f2933]/60">
                  <div className="flex items-center gap-3">
                    <button
                      type="button"
                      onClick={() => avatarInputRef.current?.click()}
                      className="group relative shrink-0 rounded-2xl"
                    >
                      <Avatar src={avatar} name={name} size="lg" />
                      <span className="absolute inset-0 flex items-center justify-center rounded-2xl bg-black/45 text-white opacity-0 transition-opacity group-hover:opacity-100">
                        <Camera className="h-4 w-4" />
                      </span>
                    </button>
                    <div className="min-w-0 flex-1">
                      <div className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                        {name}
                      </div>
                      <div className="truncate text-xs text-slate-500 dark:text-slate-400">
                        {tagline}
                      </div>
                    </div>
                  </div>
                  <p className="line-clamp-3 text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                    {systemPrompt}
                  </p>
                  {importedBooksPreview.length > 0 && (
                    <div className="rounded-xl border border-[#E5E7EB] bg-white p-3 dark:border-[#27323f] dark:bg-[#161d24]">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5 text-xs font-medium text-slate-800 dark:text-slate-100">
                          <BookOpen className="text-accent h-3.5 w-3.5" />
                          <span>已解析角色世界书（{importedBooksPreview.length} 本）</span>
                        </div>
                        <button
                          type="button"
                          onClick={() => {
                            setSelectedWorldBookId(importedBooksPreview[0]?.id ?? null);
                            setTab('worldbooks');
                          }}
                          className="text-accent text-[11px] font-medium hover:underline"
                        >
                          查看 / 编辑世界书
                        </button>
                      </div>
                      <div className="mt-2 space-y-1">
                        {importedBooksPreview.map((book) => (
                          <div
                            key={book.id}
                            className="flex items-center justify-between text-[11.5px] text-slate-600 dark:text-slate-300"
                          >
                            <span className="truncate font-medium">{book.title}</span>
                            <span className="shrink-0 text-slate-400">
                              {book.entries.length} 条词条
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                  <UserPersonaEditorBlock
                    userPersonaName={userPersonaName}
                    userPersona={userPersona}
                    onChangeName={setUserPersonaName}
                    onChangePersona={setUserPersona}
                    onAutoGenerate={() => void handleAutoGenerateUserPersona()}
                    generating={generatingUserPersona}
                    required={!editingCharacter}
                  />

                  <ReferenceImagesBlock
                    images={referenceImages}
                    onAddClick={() => refImagesInputRef.current?.click()}
                    onRemove={(idx) =>
                      setReferenceImages((prev) => prev.filter((_, i) => i !== idx))
                    }
                  />
                </div>
              )}
            </div>
          )}

          {tab === 'worldbooks' && (
            <div className="mx-auto max-w-4xl">
              <WorldBookEditorSection
                characterName={name}
                editingCharacterId={editingCharacter?.id ?? null}
                allCharacters={characters}
                persistedWorldBooks={worldBooks}
                linkedWorldBookIds={linkedWorldBookIds}
                draftWorldBooksById={draftWorldBooksById}
                selectedWorldBookId={selectedWorldBookId}
                unlockedSharedBookIds={unlockedSharedBookIds}
                onSelectBook={setSelectedWorldBookId}
                onLinkExistingBook={handleLinkExistingBook}
                onCreateNewBook={handleCreateNewBook}
                onUnlinkBook={handleUnlinkBook}
                onUpdateBook={handleUpdateDraftBook}
                onUnlockSharedBook={handleUnlockSharedBook}
              />
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[#E5E7EB] px-4 py-3 md:px-6 dark:border-[#27323f]">
          <button
            type="button"
            onClick={handleCancel}
            className="rounded-xl px-3.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
          >
            取消
          </button>
          <button
            type="button"
            disabled={saving || !name.trim()}
            onClick={() => void handleSave(false)}
            className="rounded-xl border border-[#E5E7EB] bg-white px-4 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-45 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200 dark:hover:bg-white/10"
          >
            保存角色
          </button>
          <button
            type="button"
            disabled={saving || !name.trim()}
            onClick={() => void handleSave(true)}
            className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-45"
          >
            <MessageCircle className="h-3.5 w-3.5" />
            <span>{saving ? '保存中…' : '保存并开始对话'}</span>
          </button>
        </div>
      </div>
    </div>
  );
}

function ToggleRow({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <div className="flex items-center justify-between">
      <span className="text-xs text-slate-700 dark:text-slate-200">{label}</span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors ${
          checked ? 'bg-accent' : 'bg-slate-300 dark:bg-slate-600'
        }`}
      >
        <span
          className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
            checked ? 'translate-x-[18px]' : 'translate-x-1'
          }`}
        />
      </button>
    </div>
  );
}

function ReferenceImagesBlock({
  images,
  onAddClick,
  onRemove,
}: {
  images: string[];
  onAddClick: () => void;
  onRemove: (index: number) => void;
}) {
  return (
    <div className="rounded-xl border border-[#E5E7EB] bg-white p-3 dark:border-[#27323f] dark:bg-[#161d24]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-1.5 text-xs font-medium text-slate-800 dark:text-slate-100">
            <ImagePlus className="text-accent h-3.5 w-3.5" />
            <span>角色参考图（直连图片 / 视频生成）</span>
            <span className="rounded-full bg-[#F7F8FA] px-2 py-0.5 text-[10.5px] text-slate-500 dark:bg-[#1f2933] dark:text-slate-400">
              {images.length}/6
            </span>
          </div>
          <p className="mt-0.5 text-[11px] text-slate-400 dark:text-slate-500">
            在设置 → API 设置 → 多模态供应商列表开启「使用参考图」后，剧情生图/视频将自动传入
          </p>
        </div>
        {images.length < 6 && (
          <button
            type="button"
            onClick={onAddClick}
            className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-200"
          >
            <Upload className="h-3 w-3" />
            <span>上传参考图</span>
          </button>
        )}
      </div>

      {images.length > 0 && (
        <div className="mt-2.5 grid grid-cols-3 gap-2 sm:grid-cols-6">
          {images.map((src, idx) => (
            <div key={`ref-${idx}`} className="group relative">
              <img
                src={src}
                alt={`参考图 ${idx + 1}`}
                className="h-16 w-full rounded-lg border border-[#E5E7EB] object-cover dark:border-[#27323f]"
              />
              <button
                type="button"
                aria-label={`移除参考图 ${idx + 1}`}
                onClick={() => onRemove(idx)}
                className="absolute -right-1.5 -top-1.5 flex h-5 w-5 items-center justify-center rounded-full bg-slate-900/80 text-white hover:bg-rose-600"
              >
                <X className="h-3 w-3" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function UserPersonaEditorBlock({
  userPersonaName,
  userPersona,
  onChangeName,
  onChangePersona,
  onAutoGenerate,
  generating,
  required = false,
  compact = false,
}: {
  userPersonaName: string;
  userPersona: string;
  onChangeName: (v: string) => void;
  onChangePersona: (v: string) => void;
  onAutoGenerate: () => void;
  generating: boolean;
  required?: boolean;
  compact?: boolean;
}) {
  return (
    <div className="rounded-xl border border-[#E5E7EB] bg-white p-3 dark:border-[#27323f] dark:bg-[#161d24]">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-xs font-medium text-slate-800 dark:text-slate-100">
          <User className="text-accent h-3.5 w-3.5" />
          <span>对应用户人设（User Persona）</span>
          {required && <span className="text-rose-500">*</span>}
        </div>
        <button
          type="button"
          disabled={generating}
          onClick={onAutoGenerate}
          className="inline-flex items-center gap-1 rounded-lg border border-teal-500/30 bg-teal-500/10 px-2.5 py-1 text-[11px] font-medium text-teal-700 transition-colors hover:bg-teal-500/20 disabled:opacity-50 dark:text-teal-300"
        >
          {generating ? (
            <Loader2 className="h-3 w-3 animate-spin" />
          ) : (
            <Sparkles className="h-3 w-3" />
          )}
          <span>{generating ? '生成中…' : 'AI 自动生成'}</span>
        </button>
      </div>
      <div className="space-y-2">
        <input
          value={userPersonaName}
          onChange={(e) => onChangeName(e.target.value)}
          placeholder="你在故事中的称呼/身份名（如：常客、见习星象师）"
          className={`w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/60 px-3 text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100 ${
            compact ? 'py-1.5 text-xs' : 'py-2 text-sm'
          }`}
        />
        <textarea
          rows={compact ? 3 : 3}
          value={userPersona}
          onChange={(e) => onChangePersona(e.target.value)}
          placeholder="描述你在该对话中扮演的身份背景、性格特点、与当前角色的关系及互动方式…"
          className={`w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/60 px-3 py-2 leading-relaxed text-slate-900 outline-none focus:border-teal-500 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100 ${
            compact ? 'text-xs' : 'text-sm'
          }`}
        />
      </div>
    </div>
  );
}
