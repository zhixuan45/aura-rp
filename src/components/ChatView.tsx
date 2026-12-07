import {
  BookOpen,
  Check,
  ChevronLeft,
  ChevronRight,
  Cpu,
  Crown,
  Film,
  ImagePlus,
  Maximize2,
  PanelRight,
  Pencil,
  Plus,
  RefreshCw,
  Send,
  Smile,
  Sparkles,
  Trash2,
  User,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { effectiveModels } from '../services/tauriBridge';
import type {
  CharacterCard,
  MediaAttachment,
  Message,
  ModelTier,
  ProviderConfig,
  SendKeyMode,
  Session,
  Sticker,
} from '../types/models';
import { Avatar } from './Avatar';
import { MessageContentWithStickers } from './MessageContentWithStickers';
import { StickerPickerPopover } from './StickerPickerPopover';

interface ChatViewProps {
  session: Session;
  character: CharacterCard | undefined;
  messages: Message[];
  providers: ProviderConfig[];
  sending: boolean;
  illustratingMsgId: string | null;
  regeneratingMsgId: string | null;
  detailOpen: boolean;
  sendKey?: SendKeyMode;
  slashShortcutEnabled?: boolean;
  chatStickersEnabled: boolean;
  stickerLibraryVersion: number;
  onBackMobile: () => void;
  onToggleDetail: () => void;
  onSendMessage: (content: string, tierOverride?: ModelTier) => Promise<void>;
  onSwitchBranch: (messageId: string, branchIndex: number) => Promise<void>;
  onEditMessage: (messageId: string, content: string) => Promise<void>;
  onRegenerateMessage: (messageId: string, tierOverride?: ModelTier) => Promise<void>;
  onDeleteMessage: (messageId: string) => Promise<void>;
  onTriggerIllustration: (messageId: string) => Promise<void>;
  onOpenPvComposer: () => void;
  onSwitchPrimaryProvider: (providerId: string, modelId?: string) => Promise<void>;
  onOpenGatewaySettings: () => void;
  onOpenExperimentalSettings: () => void;
}

function formatMessageTime(ts: number): string {
  return new Date(ts).toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
  });
}

function shortModelLabel(provider?: ProviderConfig): string {
  if (!provider) return '未配置模型 · 去设置';
  return `${provider.model || provider.name} · 自动容灾`;
}

export function ChatView({
  session,
  character,
  messages,
  providers,
  sending,
  illustratingMsgId,
  regeneratingMsgId,
  detailOpen,
  sendKey = 'enter',
  slashShortcutEnabled = true,
  chatStickersEnabled,
  stickerLibraryVersion,
  onBackMobile,
  onToggleDetail,
  onSendMessage,
  onSwitchBranch,
  onEditMessage,
  onRegenerateMessage,
  onDeleteMessage,
  onTriggerIllustration,
  onOpenPvComposer,
  onSwitchPrimaryProvider,
  onOpenGatewaySettings,
  onOpenExperimentalSettings,
}: ChatViewProps) {
  const [draft, setDraft] = useState('');
  const [tierMode, setTierMode] = useState<'default' | 'high'>('default');
  const [plusMenuOpen, setPlusMenuOpen] = useState(false);
  const [stickerPickerOpen, setStickerPickerOpen] = useState(false);
  const [modelPopoverOpen, setModelPopoverOpen] = useState(false);
  const [previewImage, setPreviewImage] = useState<MediaAttachment | null>(null);
  const [editingMsgId, setEditingMsgId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState('');
  const [editError, setEditError] = useState<string | null>(null);
  const [savingEdit, setSavingEdit] = useState(false);

  const bottomRef = useRef<HTMLDivElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const selectionRef = useRef<{ start: number; end: number }>({
    start: 0,
    end: 0,
  });

  const primaryProvider = useMemo(
    () =>
      [...providers].filter((p) => p.enabled).sort((a, b) => a.priority - b.priority)[0] ??
      providers[0],
    [providers],
  );

  const latestAssistantMessage = useMemo(
    () => [...messages].reverse().find((m) => m.role === 'assistant'),
    [messages],
  );

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages.length, session.id, sending]);

  useEffect(() => {
    setPlusMenuOpen(false);
    setStickerPickerOpen(false);
    setModelPopoverOpen(false);
  }, [session.id]);

  useEffect(() => {
    if (!chatStickersEnabled) {
      setStickerPickerOpen(false);
    }
  }, [chatStickersEnabled]);

  const syncSelectionFromTextarea = () => {
    const el = textareaRef.current;
    if (!el) return;
    selectionRef.current = {
      start: el.selectionStart ?? draft.length,
      end: el.selectionEnd ?? draft.length,
    };
  };

  const handleInsertSticker = (sticker: Sticker) => {
    if (!chatStickersEnabled) return;
    const marker = `[[sticker:${sticker.id}]]`;
    const el = textareaRef.current;
    const rawStart = el?.selectionStart ?? selectionRef.current.start;
    const rawEnd = el?.selectionEnd ?? selectionRef.current.end;
    const start = Math.max(0, Math.min(rawStart, draft.length));
    const end = Math.max(start, Math.min(rawEnd, draft.length));
    const nextValue = `${draft.slice(0, start)}${marker}${draft.slice(end)}`;
    const nextCaret = start + marker.length;

    setDraft(nextValue);
    selectionRef.current = { start: nextCaret, end: nextCaret };
    setStickerPickerOpen(false);

    requestAnimationFrame(() => {
      const target = textareaRef.current;
      if (!target) return;
      target.focus();
      target.setSelectionRange(nextCaret, nextCaret);
      target.style.height = 'auto';
      target.style.height = `${Math.min(target.scrollHeight, 128)}px`;
    });
  };

  const handleSend = async () => {
    const trimmed = draft.trim();
    if (!trimmed || sending) return;
    setDraft('');
    selectionRef.current = { start: 0, end: 0 };
    if (textareaRef.current) {
      textareaRef.current.style.height = 'auto';
    }
    try {
      await onSendMessage(trimmed, tierMode === 'high' ? 'high' : undefined);
    } catch {
      setDraft(trimmed);
      selectionRef.current = { start: trimmed.length, end: trimmed.length };
      requestAnimationFrame(() => {
        if (!textareaRef.current) return;
        textareaRef.current.style.height = 'auto';
        textareaRef.current.style.height = `${Math.min(textareaRef.current.scrollHeight, 128)}px`;
      });
    }
  };

  const handleTextChange = (value: string) => {
    setDraft(value);
    if (textareaRef.current) {
      textareaRef.current.style.height = 'auto';
      textareaRef.current.style.height = `${Math.min(textareaRef.current.scrollHeight, 128)}px`;
    }
  };

  return (
    <div className="relative flex h-full min-w-0 flex-1 flex-col bg-[#F7F8FA] dark:bg-[#0f1419]">
      {/* Top Header */}
      <header className="pt-safe relative z-10 flex shrink-0 items-center justify-between border-b border-[#E5E7EB] bg-white/95 px-3 py-2.5 backdrop-blur md:px-5 dark:border-[#27323f] dark:bg-[#161d24]/95">
        <div className="flex min-w-0 items-center gap-2.5">
          <button
            type="button"
            onClick={onBackMobile}
            aria-label="返回消息列表"
            className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-600 hover:bg-slate-100 md:hidden dark:text-slate-300 dark:hover:bg-white/10"
          >
            <ChevronLeft className="h-5 w-5" />
          </button>

          <Avatar
            src={character?.avatar}
            name={character?.name ?? session.title}
            size="sm"
            online
          />

          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h2 className="truncate text-[15px] font-semibold text-slate-900 dark:text-slate-100">
                {character?.name ?? session.title}
              </h2>
              {(() => {
                const personaName = (
                  session.userPersonaName ||
                  character?.userPersonaName ||
                  ''
                ).trim();
                const hasPersona = Boolean(
                  personaName ||
                    (session.userPersona || character?.userPersona || '').trim(),
                );
                return (
                  <button
                    type="button"
                    onClick={onToggleDetail}
                    title="查看或修改当前对话的用户人设"
                    className={`hidden items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors sm:inline-flex ${
                      hasPersona
                        ? 'bg-teal-500/10 text-teal-700 hover:bg-teal-500/20 dark:text-teal-300'
                        : 'bg-amber-500/12 text-amber-700 hover:bg-amber-500/20 dark:text-amber-300'
                    }`}
                  >
                    <User className="h-2.5 w-2.5" />
                    <span className="max-w-[110px] truncate">
                      {personaName ? `扮演：${personaName}` : hasPersona ? '已设用户人设' : '未设用户人设'}
                    </span>
                  </button>
                );
              })()}
            </div>
            <p className="truncate text-[11.5px] text-slate-500 dark:text-slate-400">
              {sending ? '正在构思回复…' : '在线 · 剧情对话中'}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          {/* Tier toggle pill */}
          <button
            type="button"
            onClick={() =>
              setTierMode((cur) => (cur === 'default' ? 'high' : 'default'))
            }
            title={
              tierMode === 'high'
                ? '当前强制使用高档模型池回复（点击切回默认低档日常）'
                : '默认按分层配置（日常聊天走低档模型），点击可切为高档回复'
            }
            className={`inline-flex items-center gap-1 rounded-full border px-2 py-1 text-[11px] font-medium transition-colors ${
              tierMode === 'high'
                ? 'border-amber-500/50 bg-amber-500/12 text-amber-700 dark:text-amber-300'
                : 'border-[#E5E7EB] bg-[#F7F8FA] text-slate-600 hover:border-teal-500/40 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-300'
            }`}
          >
            <Crown className="h-3 w-3" />
            <span className="hidden sm:inline">
              {tierMode === 'high' ? '高档对话' : '默认(低档)'}
            </span>
          </button>

          {/* Subtle clickable model pill */}
          <div className="relative">
            <button
              type="button"
              onClick={() => {
                setModelPopoverOpen((v) => !v);
                setPlusMenuOpen(false);
              }}
              className="flex items-center gap-1.5 rounded-full border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1 text-[11.5px] font-medium text-slate-600 transition-colors hover:border-teal-500/40 hover:text-teal-700 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-300 dark:hover:text-teal-300"
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  primaryProvider ? 'bg-emerald-500' : 'bg-amber-400'
                }`}
              />
              <span className="max-w-[140px] truncate sm:max-w-[200px]">
                {shortModelLabel(primaryProvider)}
              </span>
            </button>

            {modelPopoverOpen && (
              <div className="absolute right-0 mt-2 w-72 rounded-2xl border border-[#E5E7EB] bg-white p-2 shadow-lg dark:border-[#27323f] dark:bg-[#161d24]">
                <div className="px-2.5 py-1.5 text-[11px] font-medium text-slate-400 dark:text-slate-500">
                  主力模型切换 (供应商列表)
                </div>
                <div className="max-h-72 space-y-1.5 overflow-y-auto ml-scroll">
                  {providers.filter((p) => p.enabled).length === 0 ? (
                    <div className="rounded-xl border border-dashed border-[#E5E7EB] px-3 py-4 text-center text-xs text-slate-500 dark:border-[#27323f] dark:text-slate-400">
                      尚未配置可用模型节点，点击下方前往 API 设置添加
                    </div>
                  ) : (
                    providers
                      .filter((p) => p.enabled)
                      .sort((a, b) => a.priority - b.priority)
                      .map((prov) => {
                      const isPrimaryProv = primaryProvider?.id === prov.id;
                      const modelIds = effectiveModels(prov);
                      return (
                        <div
                          key={prov.id}
                          className="rounded-xl border border-[#E5E7EB]/70 bg-[#F7F8FA]/70 p-1.5 dark:border-[#27323f] dark:bg-[#1f2933]/60"
                        >
                          <div className="flex items-center justify-between px-2 py-1 text-[11px] font-medium text-slate-500 dark:text-slate-400">
                            <span className="truncate">{prov.name}</span>
                            {isPrimaryProv && (
                              <span className="rounded-full bg-emerald-500/15 px-1.5 py-0.5 text-[9.5px] text-emerald-700 dark:text-emerald-300">
                                当前节点
                              </span>
                            )}
                          </div>
                          <div className="space-y-0.5">
                            {modelIds.map((modelId) => {
                              const isActiveModel =
                                isPrimaryProv && prov.model === modelId;
                              return (
                                <button
                                  key={`${prov.id}::${modelId}`}
                                  type="button"
                                  onClick={async () => {
                                    setModelPopoverOpen(false);
                                    await onSwitchPrimaryProvider(prov.id, modelId);
                                  }}
                                  className={`flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left font-mono text-[11.5px] transition-colors ${
                                    isActiveModel
                                      ? 'bg-accent-soft text-accent font-semibold'
                                      : 'text-slate-700 hover:bg-white dark:text-slate-200 dark:hover:bg-[#161d24]'
                                  }`}
                                >
                                  <span className="truncate">{modelId}</span>
                                  {isActiveModel && (
                                    <span className="bg-accent ml-2 shrink-0 rounded-full px-1.5 py-0.5 font-sans text-[9.5px] text-white">
                                      主力
                                    </span>
                                  )}
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
                <div className="mt-1.5 border-t border-[#E5E7EB] pt-1.5 dark:border-[#27323f]">
                  <button
                    type="button"
                    onClick={() => {
                      setModelPopoverOpen(false);
                      onOpenGatewaySettings();
                    }}
                    className="w-full rounded-xl px-2.5 py-1.5 text-center text-xs font-medium text-teal-600 hover:bg-teal-50 dark:text-teal-400 dark:hover:bg-teal-500/10"
                  >
                    配置供应商列表与 BLOCK_NONE →
                  </button>
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={onToggleDetail}
            title="角色详情与世界书"
            className={`flex items-center gap-1 rounded-lg px-2 py-1.5 text-xs font-medium transition-colors ${
              detailOpen
                ? 'bg-teal-600/12 text-teal-700 dark:bg-teal-500/20 dark:text-teal-300'
                : 'text-slate-500 hover:bg-slate-100 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-white/10 dark:hover:text-slate-200'
            }`}
          >
            <PanelRight className="h-4 w-4" />
            <span className="hidden sm:inline">详情</span>
          </button>
        </div>
      </header>

      {/* Message Stream */}
      <div className="ml-scroll flex-1 overflow-y-auto px-3 py-4 md:px-6">
        <div className="mx-auto max-w-3xl space-y-4">
          {messages.map((msg) => {
            const isUser = msg.role === 'user';
            const branchIdx = Math.max(0, Math.min(msg.activeBranch, msg.branches.length - 1));
            const activeBranch = msg.branches[branchIdx] ?? msg.branches[0];
            if (!activeBranch) return null;

            const hasBranches = !isUser && msg.branches.length > 1;
            const isIllustrating = illustratingMsgId === msg.id;
            const isRegenerating = regeneratingMsgId === msg.id;
            const isEditing = editingMsgId === msg.id;

            return (
              <div
                key={msg.id}
                className={`group flex items-start gap-2.5 ${isUser ? 'justify-end' : 'justify-start'}`}
              >
                {!isUser && (
                  <Avatar
                    src={character?.avatar}
                    name={character?.name ?? '角色'}
                    size="sm"
                  />
                )}

                <div
                  className={`flex max-w-[84%] flex-col sm:max-w-[74%] ${
                    isUser ? 'items-end' : 'items-start'
                  }`}
                >
                  <div
                    className={`rounded-2xl px-4 py-2.5 shadow-xs ${
                      isUser
                        ? 'bg-accent rounded-tr-sm text-white'
                        : 'rounded-tl-sm border border-[#E5E7EB] bg-white text-slate-800 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-100'
                    }`}
                  >
                    {isEditing ? (
                      <div className="min-w-[240px] space-y-2 sm:min-w-[340px]">
                        <textarea
                          rows={4}
                          value={editDraft}
                          onChange={(e) => {
                            setEditDraft(e.target.value);
                            setEditError(null);
                          }}
                          className={`w-full resize-y rounded-xl border p-2 text-sm leading-relaxed outline-none ${
                            isUser
                              ? 'border-white/30 bg-white/15 text-white placeholder:text-white/60'
                              : 'border-[#E5E7EB] bg-[#F7F8FA] text-slate-900 dark:border-[#27323f] dark:bg-[#1f2933] dark:text-slate-100'
                          }`}
                        />
                        {editError && (
                          <p
                            className={`text-xs ${
                              isUser
                                ? 'rounded-lg bg-black/25 px-2 py-1 text-rose-100'
                                : 'text-rose-600 dark:text-rose-400'
                            }`}
                          >
                            {editError}
                          </p>
                        )}
                        <div className="flex justify-end gap-1.5">
                          <button
                            type="button"
                            onClick={() => {
                              setEditingMsgId(null);
                              setEditDraft('');
                              setEditError(null);
                            }}
                            className={`rounded-lg px-2.5 py-1 text-xs ${
                              isUser
                                ? 'bg-white/15 text-white hover:bg-white/25'
                                : 'text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10'
                            }`}
                          >
                            取消
                          </button>
                          <button
                            type="button"
                            disabled={savingEdit || !editDraft.trim()}
                            onClick={async () => {
                              setSavingEdit(true);
                              setEditError(null);
                              try {
                                await onEditMessage(msg.id, editDraft.trim());
                                setEditingMsgId(null);
                                setEditDraft('');
                              } catch (err) {
                                setEditError(
                                  err instanceof Error ? err.message : '编辑消息失败',
                                );
                              } finally {
                                setSavingEdit(false);
                              }
                            }}
                            className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium disabled:opacity-45 ${
                              isUser
                                ? 'bg-white text-slate-900'
                                : 'bg-accent text-white'
                            }`}
                          >
                            <Check className="h-3 w-3" />
                            <span>{savingEdit ? '保存中…' : '保存'}</span>
                          </button>
                        </div>
                      </div>
                    ) : (
                      <MessageContentWithStickers
                        content={activeBranch.content}
                        stickerDescriptions={activeBranch.stickerDescriptions}
                        isUser={isUser}
                        onPreviewSticker={(dataUrl, description) =>
                          setPreviewImage({
                            id: `sticker-preview-${msg.id}`,
                            kind: 'illustration',
                            urlOrHash: dataUrl,
                            prompt: description,
                            status: 'ready',
                          })
                        }
                      />
                    )}

                    {/* Inline Scene Illustration Cards */}
                    {activeBranch.mediaAttachments.length > 0 && (
                      <div className="mt-3 space-y-2">
                        {activeBranch.mediaAttachments.map((att) => (
                          <button
                            key={att.id}
                            type="button"
                            onClick={() => setPreviewImage(att)}
                            className="group relative block w-full overflow-hidden rounded-xl border border-black/5 bg-slate-100 text-left dark:border-white/10 dark:bg-slate-800"
                          >
                            <img
                              src={att.urlOrHash}
                              alt={att.prompt || '剧情插画'}
                              className="h-44 w-full object-cover transition-transform duration-300 group-hover:scale-[1.02] sm:h-52"
                            />
                            <div className="absolute inset-x-0 bottom-0 flex items-center justify-between bg-gradient-to-t from-black/65 via-black/25 to-transparent px-3 py-2 text-white">
                              <span className="inline-flex items-center gap-1 rounded-full bg-black/45 px-2 py-0.5 text-[11px] font-medium backdrop-blur-xs">
                                <Sparkles className="h-3 w-3 text-emerald-300" />
                                剧情插画
                              </span>
                              <span className="inline-flex items-center gap-1 text-[11px] opacity-90">
                                <Maximize2 className="h-3 w-3" />
                                预览
                              </span>
                            </div>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  {/* Subtle metadata + Branch Switcher + Inline Actions */}
                  <div className="mt-1 flex flex-wrap items-center gap-1.5 px-1 text-[11px] text-slate-400 dark:text-slate-500">
                    <span>{formatMessageTime(activeBranch.createdAt || msg.createdAt)}</span>

                    {!isUser && activeBranch.modelUsed && (
                      <span className="hidden sm:inline">· {activeBranch.modelUsed}</span>
                    )}

                    {hasBranches && (
                      <div className="inline-flex items-center gap-0.5 rounded-full border border-[#E5E7EB] bg-white px-1.5 py-0.5 text-[11px] font-medium text-slate-600 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-300">
                        <button
                          type="button"
                          aria-label="上一分支"
                          disabled={branchIdx === 0}
                          onClick={() => onSwitchBranch(msg.id, branchIdx - 1)}
                          className="rounded p-0.5 hover:bg-slate-100 disabled:opacity-35 dark:hover:bg-white/10"
                        >
                          <ChevronLeft className="h-3 w-3" />
                        </button>
                        <span className="px-1 tabular-nums">
                          {branchIdx + 1}/{msg.branches.length}
                        </span>
                        <button
                          type="button"
                          aria-label="下一分支"
                          disabled={branchIdx >= msg.branches.length - 1}
                          onClick={() => onSwitchBranch(msg.id, branchIdx + 1)}
                          className="rounded p-0.5 hover:bg-slate-100 disabled:opacity-35 dark:hover:bg-white/10"
                        >
                          <ChevronRight className="h-3 w-3" />
                        </button>
                      </div>
                    )}

                    {!isUser && activeBranch.mediaAttachments.length === 0 && (
                      <button
                        type="button"
                        disabled={isIllustrating}
                        onClick={() => onTriggerIllustration(msg.id)}
                        className="text-accent inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] transition-colors hover:bg-black/5 disabled:opacity-50 dark:hover:bg-white/5"
                      >
                        <ImagePlus className="h-3 w-3" />
                        {isIllustrating ? '绘图中…' : '配图'}
                      </button>
                    )}

                    {!isUser && (
                      <>
                        <button
                          type="button"
                          disabled={isRegenerating || sending}
                          onClick={() => void onRegenerateMessage(msg.id)}
                          title="重新生成回复（新增分支）"
                          className="inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] text-slate-500 transition-colors hover:bg-black/5 hover:text-slate-800 disabled:opacity-45 dark:text-slate-400 dark:hover:bg-white/5 dark:hover:text-slate-200"
                        >
                          <RefreshCw
                            className={`h-3 w-3 ${isRegenerating ? 'animate-spin' : ''}`}
                          />
                          <span>{isRegenerating ? '生成中…' : '重新生成'}</span>
                        </button>
                        <button
                          type="button"
                          disabled={isRegenerating || sending}
                          onClick={() => void onRegenerateMessage(msg.id, 'high')}
                          title="临时使用高档模型重新生成此条回复"
                          className="inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] text-amber-600 transition-colors hover:bg-amber-500/10 disabled:opacity-45 dark:text-amber-400"
                        >
                          <Crown className="h-3 w-3" />
                          <span>高档重生成</span>
                        </button>
                      </>
                    )}

                    {!isEditing && (
                      <button
                        type="button"
                        onClick={() => {
                          setEditingMsgId(msg.id);
                          setEditDraft(activeBranch.content);
                          setEditError(null);
                        }}
                        title="编辑消息"
                        className="inline-flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[11px] text-slate-400 opacity-85 transition-opacity hover:bg-black/5 hover:text-slate-700 md:opacity-0 md:group-hover:opacity-100 md:focus-visible:opacity-100 dark:hover:bg-white/5 dark:hover:text-slate-200"
                      >
                        <Pencil className="h-3 w-3" />
                        <span>编辑</span>
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => void onDeleteMessage(msg.id)}
                      title="删除消息"
                      className="inline-flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[11px] text-slate-400 opacity-85 transition-opacity hover:bg-rose-50 hover:text-rose-600 md:opacity-0 md:group-hover:opacity-100 md:focus-visible:opacity-100 dark:hover:bg-rose-500/10 dark:hover:text-rose-400"
                    >
                      <Trash2 className="h-3 w-3" />
                      <span>删除</span>
                    </button>
                  </div>
                </div>
              </div>
            );
          })}

          {sending && (
            <div className="flex items-start gap-2.5">
              <Avatar
                src={character?.avatar}
                name={character?.name ?? '角色'}
                size="sm"
              />
              <div className="rounded-2xl rounded-tl-sm border border-[#E5E7EB] bg-white px-4 py-3 text-xs text-slate-400 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-500">
                正在生成剧情回复…
              </div>
            </div>
          )}

          <div ref={bottomRef} />
        </div>
      </div>

      {/* Bottom Composer */}
      <div className="pb-safe relative shrink-0 border-t border-[#E5E7EB] bg-white px-3 py-2.5 md:px-5 dark:border-[#27323f] dark:bg-[#161d24]">
        {/* Desktop Popover */}
        {plusMenuOpen && (
          <>
            <div
              className="fixed inset-0 z-10 md:hidden bg-black/25 backdrop-blur-[1px]"
              onClick={() => setPlusMenuOpen(false)}
            />
            {/* Mobile thumb-friendly sheet */}
            <div className="pb-safe fixed inset-x-0 bottom-0 z-20 rounded-t-3xl border-t border-[#E5E7EB] bg-white p-4 shadow-2xl md:hidden dark:border-[#27323f] dark:bg-[#161d24]">
              <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-slate-300 dark:bg-slate-600" />
              <div className="grid grid-cols-4 gap-3">
                <ActionTile
                  icon={ImagePlus}
                  label="生成插画"
                  color="bg-teal-50 text-teal-700 dark:bg-teal-500/15 dark:text-teal-300"
                  disabled={!latestAssistantMessage || Boolean(illustratingMsgId)}
                  onClick={async () => {
                    setPlusMenuOpen(false);
                    if (latestAssistantMessage) {
                      await onTriggerIllustration(latestAssistantMessage.id);
                    }
                  }}
                />
                <ActionTile
                  icon={Film}
                  label="剧情 PV"
                  color="bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300"
                  onClick={() => {
                    setPlusMenuOpen(false);
                    onOpenPvComposer();
                  }}
                />
                <ActionTile
                  icon={BookOpen}
                  label="世界书"
                  color="bg-sky-50 text-sky-700 dark:bg-sky-500/15 dark:text-sky-300"
                  onClick={() => {
                    setPlusMenuOpen(false);
                    onToggleDetail();
                  }}
                />
                <ActionTile
                  icon={Cpu}
                  label="供应商列表"
                  color="bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300"
                  onClick={() => {
                    setPlusMenuOpen(false);
                    onOpenGatewaySettings();
                  }}
                />
              </div>
            </div>

            {/* Desktop tidy popover */}
            <div className="absolute bottom-16 left-5 z-20 hidden w-60 rounded-2xl border border-[#E5E7EB] bg-white p-1.5 shadow-xl md:block dark:border-[#27323f] dark:bg-[#161d24]">
              <button
                type="button"
                disabled={!latestAssistantMessage || Boolean(illustratingMsgId)}
                onClick={async () => {
                  setPlusMenuOpen(false);
                  if (latestAssistantMessage) {
                    await onTriggerIllustration(latestAssistantMessage.id);
                  }
                }}
                className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-45 dark:text-slate-200 dark:hover:bg-white/5"
              >
                <ImagePlus className="h-4 w-4 text-teal-600 dark:text-teal-400" />
                <span>生成场景插画</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setPlusMenuOpen(false);
                  onOpenPvComposer();
                }}
                className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] text-slate-700 hover:bg-[#F7F8FA] dark:text-slate-200 dark:hover:bg-white/5"
              >
                <Film className="h-4 w-4 text-emerald-600 dark:text-emerald-400" />
                <span>合成剧情 PV</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setPlusMenuOpen(false);
                  onToggleDetail();
                }}
                className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] text-slate-700 hover:bg-[#F7F8FA] dark:text-slate-200 dark:hover:bg-white/5"
              >
                <BookOpen className="h-4 w-4 text-sky-600 dark:text-sky-400" />
                <span>切换角色/世界书</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setPlusMenuOpen(false);
                  onOpenGatewaySettings();
                }}
                className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] text-slate-700 hover:bg-[#F7F8FA] dark:text-slate-200 dark:hover:bg-white/5"
              >
                <Cpu className="h-4 w-4 text-amber-600 dark:text-amber-400" />
                <span>供应商列表</span>
              </button>
            </div>
          </>
        )}

        {/* Slash quick command popup */}
        {slashShortcutEnabled && draft.startsWith('/') && (
          <div className="mx-auto mb-2 max-w-3xl rounded-2xl border border-[#E5E7EB] bg-white p-1.5 shadow-lg dark:border-[#27323f] dark:bg-[#161d24]">
            <div className="px-2.5 py-1 text-[11px] font-medium text-slate-400">
              快捷指令
            </div>
            <button
              type="button"
              disabled={!latestAssistantMessage || Boolean(illustratingMsgId)}
              onClick={async () => {
                setDraft('');
                if (latestAssistantMessage) {
                  await onTriggerIllustration(latestAssistantMessage.id);
                }
              }}
              className="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-xs text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-45 dark:text-slate-200 dark:hover:bg-white/5"
            >
              <span>/illustrate · 为最新剧情生成场景插画</span>
              <span className="text-[11px] text-slate-400">剧情插画</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setDraft('');
                onOpenPvComposer();
              }}
              className="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-xs text-slate-700 hover:bg-[#F7F8FA] dark:text-slate-200 dark:hover:bg-white/5"
            >
              <span>/pv · 打开剧情画廊与一键合成 PV</span>
              <span className="text-[11px] text-slate-400">画廊</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setDraft('');
                onOpenGatewaySettings();
              }}
              className="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-xs text-slate-700 hover:bg-[#F7F8FA] dark:text-slate-200 dark:hover:bg-white/5"
            >
              <span>/model · 切换模型与容灾网关设置</span>
              <span className="text-[11px] text-slate-400">API 设置</span>
            </button>
          </div>
        )}

        {/* Sticker Picker Popover */}
        <StickerPickerPopover
          open={stickerPickerOpen && chatStickersEnabled}
          enabled={chatStickersEnabled}
          libraryVersion={stickerLibraryVersion}
          onClose={() => setStickerPickerOpen(false)}
          onSelectSticker={handleInsertSticker}
          onOpenExperimentalSettings={onOpenExperimentalSettings}
        />

        <div className="mx-auto flex max-w-3xl items-end gap-2">
          <button
            type="button"
            onClick={() => {
              setPlusMenuOpen((v) => !v);
              setStickerPickerOpen(false);
              setModelPopoverOpen(false);
            }}
            aria-label="更多操作"
            className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-xl transition-colors ${
              plusMenuOpen
                ? 'bg-accent text-white'
                : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300 dark:hover:bg-white/10'
            }`}
          >
            <Plus className={`h-5 w-5 transition-transform ${plusMenuOpen ? 'rotate-45' : ''}`} />
          </button>

          <button
            type="button"
            disabled={!chatStickersEnabled}
            onClick={() => {
              if (!chatStickersEnabled) return;
              syncSelectionFromTextarea();
              setStickerPickerOpen((v) => !v);
              setPlusMenuOpen(false);
              setModelPopoverOpen(false);
            }}
            aria-label="插入聊天表情包"
            title={
              chatStickersEnabled
                ? '插入聊天表情包'
                : '聊天表情包已关闭（可在 设置 → 实验性功能 开启）'
            }
            className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-xl transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
              stickerPickerOpen && chatStickersEnabled
                ? 'bg-accent text-white'
                : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300 dark:hover:bg-white/10'
            }`}
          >
            <Smile className="h-5 w-5" />
          </button>

          <div className="flex min-h-[40px] flex-1 items-center rounded-2xl border border-[#E5E7EB] bg-[#F7F8FA] px-3.5 py-2 focus-within:border-teal-500/60 focus-within:bg-white dark:border-[#27323f] dark:bg-[#1f2933] dark:focus-within:bg-[#161d24]">
            <textarea
              ref={textareaRef}
              rows={1}
              value={draft}
              onChange={(e) => {
                handleTextChange(e.target.value);
                selectionRef.current = {
                  start: e.target.selectionStart ?? e.target.value.length,
                  end: e.target.selectionEnd ?? e.target.value.length,
                };
              }}
              onSelect={syncSelectionFromTextarea}
              onClick={syncSelectionFromTextarea}
              onKeyUp={syncSelectionFromTextarea}
              onBlur={syncSelectionFromTextarea}
              onKeyDown={(e) => {
                const shouldSend =
                  sendKey === 'ctrlEnter'
                    ? e.key === 'Enter' && (e.ctrlKey || e.metaKey)
                    : e.key === 'Enter' && !e.shiftKey;
                if (shouldSend) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
              placeholder={`发消息给 ${character?.name ?? '角色'}… (${
                sendKey === 'ctrlEnter' ? 'Ctrl+Enter 发送' : 'Enter 发送，/ 快捷指令'
              })`}
              className="max-h-32 w-full resize-none bg-transparent text-[14px] leading-5 text-slate-900 outline-none placeholder:text-slate-400 dark:text-slate-100 dark:placeholder:text-slate-500"
            />
          </div>

          <button
            type="button"
            onClick={() => void handleSend()}
            disabled={!draft.trim() || sending}
            aria-label="发送消息"
            className="bg-accent flex h-10 w-10 shrink-0 items-center justify-center rounded-xl text-white transition-colors disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Send className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* Lightbox Preview */}
      {previewImage && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
          onClick={() => setPreviewImage(null)}
        >
          <div
            className="relative max-h-[90vh] w-full max-w-3xl overflow-hidden rounded-2xl bg-[#11171e] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              onClick={() => setPreviewImage(null)}
              aria-label="关闭预览"
              className="absolute right-3 top-3 z-10 flex h-8 w-8 items-center justify-center rounded-full bg-black/50 text-white hover:bg-black/75"
            >
              <X className="h-4 w-4" />
            </button>
            <img
              src={previewImage.urlOrHash}
              alt={previewImage.prompt || '剧情插画预览'}
              className="max-h-[75vh] w-full object-contain"
            />
            {previewImage.prompt && (
              <div className="border-t border-white/10 px-4 py-3 text-xs text-slate-300">
                <span className="mr-2 rounded bg-teal-500/20 px-1.5 py-0.5 text-[10.5px] font-medium text-teal-300">
                  剧情插画
                </span>
                {previewImage.prompt}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

interface ActionTileProps {
  icon: typeof ImagePlus;
  label: string;
  color: string;
  disabled?: boolean;
  onClick: () => void;
}

function ActionTile({ icon: Icon, label, color, disabled, onClick }: ActionTileProps) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className="flex flex-col items-center gap-1.5 disabled:opacity-45"
    >
      <div className={`flex h-12 w-12 items-center justify-center rounded-2xl ${color}`}>
        <Icon className="h-5 w-5" />
      </div>
      <span className="text-[11.5px] font-medium text-slate-700 dark:text-slate-300">
        {label}
      </span>
    </button>
  );
}
