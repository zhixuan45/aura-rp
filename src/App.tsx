import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useMemo, useState } from 'react';
import type { CreatorTab } from './components/CharacterCreatorModal';
import { CharacterDetailDrawer } from './components/CharacterDetailDrawer';
import { CharactersView } from './components/CharactersView';
import { ChatView } from './components/ChatView';
import { GalleryView } from './components/GalleryView';
import { DesktopNavRail, MobileBottomBar } from './components/NavRail';
import { OnboardingGuide } from './components/OnboardingGuide';
import { SessionList } from './components/SessionList';
import { SettingsView, type SettingsCategory } from './components/SettingsView';
import { WelcomeGuidePanel } from './components/WelcomeGuidePanel';
import { DEFAULT_APP_SETTINGS } from './data/demoData';
import {
  createSession,
  deleteCharacter,
  deleteMediaProvider,
  deleteMessage,
  deleteProvider,
  deleteSession,
  editMessage,
  getPlatformInfo,
  isTauriRuntime,
  listCharacters,
  listMediaProviders,
  listMessages,
  listProviders,
  listSessions,
  listWorldBooks,
  regenerateMessage,
  sendMessage,
  setLanSyncConfig,
  subscribeChatEvents,
  switchMessageBranch,
  triggerSceneIllustration,
  updateSessionPersona,
  upsertCharacter,
  upsertMediaProvider,
  upsertProvider,
} from './services/tauriBridge';
import { getStickerSettings, setStickerSettings } from './services/stickers';
import type {
  AppSettings,
  CharacterCard,
  MediaProviderConfig,
  Message,
  ModelTier,
  NavTab,
  PlatformInfo,
  ProviderConfig,
  Session,
  StickerSettings,
  ThemeMode,
  WorldBook,
} from './types/models';
import { getLocalizedAppName } from './utils/appBrand';

const SETTINGS_STORAGE_KEY = 'mellowlight-settings';
const ONBOARDING_STORAGE_KEY = 'mellowlight-onboarding-completed';

function loadSavedSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return DEFAULT_APP_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return {
      ...DEFAULT_APP_SETTINGS,
      ...parsed,
      mediaApi: {
        ...DEFAULT_APP_SETTINGS.mediaApi,
        ...(parsed.mediaApi ?? {}),
      },
      sync: {
        ...DEFAULT_APP_SETTINGS.sync,
        ...(parsed.sync ?? {}),
      },
    };
  } catch {
    return DEFAULT_APP_SETTINGS;
  }
}

export default function App() {
  const [settings, setSettings] = useState<AppSettings>(loadSavedSettings);
  const [systemPrefersDark, setSystemPrefersDark] = useState<boolean>(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  });

  const [activeTab, setActiveTab] = useState<NavTab>('messages');
  const [settingsCategory, setSettingsCategory] = useState<SettingsCategory>('general');
  const [mobileChatOpen, setMobileChatOpen] = useState(false);
  const [detailOpen, setDetailOpen] = useState(false);

  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [characters, setCharacters] = useState<CharacterCard[]>([]);
  const [worldBooks, setWorldBooks] = useState<WorldBook[]>([]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [messagesBySession, setMessagesBySession] = useState<Record<string, Message[]>>({});
  const [providers, setProviders] = useState<ProviderConfig[]>([]);
  const [mediaProviders, setMediaProviders] = useState<MediaProviderConfig[]>([]);
  const [stickerSettings, setStickerSettingsState] = useState<StickerSettings>({
    chatStickersEnabled: false,
  });
  const [stickerLibraryVersion, setStickerLibraryVersion] = useState(0);

  const [sending, setSending] = useState(false);
  const [illustratingMsgId, setIllustratingMsgId] = useState<string | null>(null);
  const [regeneratingMsgId, setRegeneratingMsgId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [bootstrapped, setBootstrapped] = useState(false);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [pendingCreatorTab, setPendingCreatorTab] = useState<CreatorTab | null>(null);
  const [pendingEditCharacterRequest, setPendingEditCharacterRequest] = useState<{
    characterId: string;
    tab: CreatorTab;
  } | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2600);
  }, []);

  const updateSettings = useCallback((patch: Partial<AppSettings>) => {
    setSettings((prev) => ({ ...prev, ...patch }));
  }, []);

  // Sync document and native desktop window title with system locale
  useEffect(() => {
    const applyAppName = () => {
      const appName = getLocalizedAppName();
      document.title = appName;
      if (isTauriRuntime() && platform && !platform.isMobile) {
        getCurrentWindow()
          .setTitle(appName)
          .catch(() => {});
      }
    };
    applyAppName();
    window.addEventListener('languagechange', applyAppName);
    return () => window.removeEventListener('languagechange', applyAppName);
  }, [platform]);

  // Listen to OS color scheme changes when themePreference === 'system'
  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = (e: MediaQueryListEvent) => setSystemPrefersDark(e.matches);
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, []);

  const resolvedTheme: ThemeMode = useMemo(() => {
    if (settings.themePreference === 'system') {
      return systemPrefersDark ? 'dark' : 'light';
    }
    return settings.themePreference;
  }, [settings.themePreference, systemPrefersDark]);

  // Persist settings and apply theme + accent CSS attributes
  useEffect(() => {
    const root = document.documentElement;
    if (resolvedTheme === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
    root.dataset.accent = settings.accentTheme;
    try {
      localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // ignore storage quota errors
    }
  }, [resolvedTheme, settings]);

  // Initial data bootstrap
  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const [
          plat,
          chars,
          books,
          sessList,
          provList,
          mediaProvList,
          loadedStickerSettings,
        ] = await Promise.all([
          getPlatformInfo(),
          listCharacters(),
          listWorldBooks(),
          listSessions(),
          listProviders(),
          listMediaProviders(),
          getStickerSettings(),
        ]);
        if (!mounted) return;

        setPlatform(plat);
        setCharacters(chars);
        setWorldBooks(books);
        setSessions(sessList);
        setProviders(provList);
        setMediaProviders(mediaProvList);
        setStickerSettingsState(loadedStickerSettings);

        const firstId = sessList[0]?.id ?? null;
        setActiveSessionId(firstId);

        const messageEntries = await Promise.all(
          sessList.map(async (s) => [s.id, await listMessages(s.id)] as const),
        );
        if (!mounted) return;
        setMessagesBySession(Object.fromEntries(messageEntries));
      } catch (err) {
        if (mounted) {
          showToast(err instanceof Error ? err.message : '初始化数据失败');
        }
      } finally {
        if (mounted) {
          setBootstrapped(true);
        }
      }
    })();

    return () => {
      mounted = false;
    };
  }, [showToast]);

  useEffect(() => {
    if (!bootstrapped) return;
    void setLanSyncConfig(
      settings.sync.lanMdns,
      settings.sync.autoSyncPaired,
    ).catch(() => {});
  }, [bootstrapped, settings.sync.lanMdns, settings.sync.autoSyncPaired]);

  const reloadWorkspaceData = useCallback(async () => {
    const [chars, books, sessList] = await Promise.all([
      listCharacters(),
      listWorldBooks(),
      listSessions(),
    ]);
    setCharacters(chars);
    setWorldBooks(books);
    setSessions(sessList);
    const messageEntries = await Promise.all(
      sessList.map(async (s) => [s.id, await listMessages(s.id)] as const),
    );
    setMessagesBySession(Object.fromEntries(messageEntries));
    setActiveSessionId((prev) => prev ?? sessList[0]?.id ?? null);
  }, []);

  useEffect(() => {
    if (!bootstrapped) return;
    let completed = false;
    try {
      completed = localStorage.getItem(ONBOARDING_STORAGE_KEY) === 'true';
    } catch {
      completed = false;
    }
    if (!completed && characters.length === 0 && sessions.length === 0 && providers.length === 0) {
      setOnboardingOpen(true);
    }
  }, [bootstrapped, characters.length, sessions.length, providers.length]);

  // Subscribe to Tauri streaming chunks when running in native shell
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    subscribeChatEvents(
      (chunk) => {
        const sid = chunk.sessionId;
        const mid = chunk.messageId;
        if (!sid || !mid || !chunk.delta) return;
        setMessagesBySession((prev) => {
          const list = prev[sid] ?? [];
          const exists = list.some((m) => m.id === mid);
          if (!exists) {
            return {
              ...prev,
              [sid]: [
                ...list,
                {
                  id: mid,
                  sessionId: sid,
                  role: 'assistant',
                  activeBranch: 0,
                  createdAt: Date.now(),
                  branches: [
                    {
                      id: `stream-${mid}`,
                      content: chunk.delta,
                      mediaAttachments: [],
                      modelUsed: chunk.modelUsed ?? null,
                      tokenUsage: null,
                      createdAt: Date.now(),
                    },
                  ],
                },
              ],
            };
          }
          return {
            ...prev,
            [sid]: list.map((m) => {
              if (m.id !== mid) return m;
              const updatedBranches = [...m.branches];
              const br = updatedBranches[m.activeBranch];
              if (br) {
                updatedBranches[m.activeBranch] = {
                  ...br,
                  content: br.content + chunk.delta,
                };
              }
              return { ...m, branches: updatedBranches };
            }),
          };
        });
      },
      async (payload) => {
        const [refreshed, updatedSessions] = await Promise.all([
          listMessages(payload.sessionId),
          listSessions(),
        ]);
        setMessagesBySession((prev) => ({ ...prev, [payload.sessionId]: refreshed }));
        setSessions(updatedSessions);
      },
    ).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  const activeSession = useMemo(
    () => sessions.find((s) => s.id === activeSessionId) ?? sessions[0] ?? null,
    [sessions, activeSessionId],
  );

  const activeCharacter = useMemo(
    () => characters.find((c) => c.id === activeSession?.characterId),
    [characters, activeSession],
  );

  const activeMessages = useMemo(
    () => (activeSession ? messagesBySession[activeSession.id] ?? [] : []),
    [messagesBySession, activeSession],
  );

  const totalUnread = useMemo(
    () => sessions.reduce((acc, s) => acc + (s.unreadCount || 0), 0),
    [sessions],
  );

  const handleSelectSession = useCallback(async (sessionId: string) => {
    setActiveSessionId(sessionId);
    setActiveTab('messages');
    setMobileChatOpen(true);
    setSessions((prev) =>
      prev.map((s) => (s.id === sessionId ? { ...s, unreadCount: 0 } : s)),
    );
    const msgs = await listMessages(sessionId);
    setMessagesBySession((prev) => ({ ...prev, [sessionId]: msgs }));
  }, []);

  const handleSendMessage = useCallback(
    async (content: string, tierOverride?: ModelTier) => {
      if (!activeSession || sending) return;
      const sid = activeSession.id;
      const optimisticId = `temp-u-${Date.now()}`;
      const now = Date.now();

      setMessagesBySession((prev) => ({
        ...prev,
        [sid]: [
          ...(prev[sid] ?? []),
          {
            id: optimisticId,
            sessionId: sid,
            role: 'user',
            activeBranch: 0,
            createdAt: now,
            branches: [
              {
                id: `br-${optimisticId}`,
                content,
                mediaAttachments: [],
                modelUsed: null,
                tokenUsage: null,
                createdAt: now,
              },
            ],
          },
        ],
      }));

      setSending(true);
      try {
        await sendMessage(sid, content, tierOverride);
        const [updatedMsgs, updatedSessions] = await Promise.all([
          listMessages(sid),
          listSessions(),
        ]);
        setMessagesBySession((prev) => ({ ...prev, [sid]: updatedMsgs }));
        setSessions(updatedSessions);
      } catch (err) {
        setMessagesBySession((prev) => ({
          ...prev,
          [sid]: (prev[sid] ?? []).filter((m) => m.id !== optimisticId),
        }));
        showToast(err instanceof Error ? err.message : '发送消息失败');
        throw err;
      } finally {
        setSending(false);
      }
    },
    [activeSession, sending, showToast],
  );

  const handleSwitchBranch = useCallback(
    async (messageId: string, branchIndex: number) => {
      if (!activeSession) return;
      const updated = await switchMessageBranch(messageId, branchIndex);
      setMessagesBySession((prev) => ({
        ...prev,
        [activeSession.id]: (prev[activeSession.id] ?? []).map((m) =>
          m.id === messageId ? updated : m,
        ),
      }));
    },
    [activeSession],
  );

  const handleEditMessage = useCallback(
    async (messageId: string, content: string) => {
      if (!activeSession) return;
      try {
        const updated = await editMessage(messageId, content);
        setMessagesBySession((prev) => ({
          ...prev,
          [activeSession.id]: (prev[activeSession.id] ?? []).map((m) =>
            m.id === messageId ? updated : m,
          ),
        }));
        setSessions(await listSessions());
        showToast('已更新消息内容');
      } catch (err) {
        const msg = err instanceof Error ? err.message : '编辑消息失败';
        showToast(msg);
        throw err;
      }
    },
    [activeSession, showToast],
  );

  const handleRegenerateMessage = useCallback(
    async (messageId: string, tierOverride?: ModelTier) => {
      if (!activeSession || regeneratingMsgId) return;
      setRegeneratingMsgId(messageId);
      try {
        const updated = await regenerateMessage(
          activeSession.id,
          messageId,
          tierOverride,
        );
        setMessagesBySession((prev) => ({
          ...prev,
          [activeSession.id]: (prev[activeSession.id] ?? []).map((m) =>
            m.id === messageId ? updated : m,
          ),
        }));
        setSessions(await listSessions());
        showToast(
          tierOverride === 'high'
            ? `已使用高档模型生成新分支 (${updated.activeBranch + 1}/${updated.branches.length})`
            : `已生成新回复分支 (${updated.activeBranch + 1}/${updated.branches.length})`,
        );
      } catch (err) {
        showToast(err instanceof Error ? err.message : '重新生成失败');
      } finally {
        setRegeneratingMsgId(null);
      }
    },
    [activeSession, regeneratingMsgId, showToast],
  );

  const handleDeleteMessage = useCallback(
    async (messageId: string) => {
      if (!activeSession) return;
      try {
        await deleteMessage(messageId);
        const [updatedMsgs, updatedSessions] = await Promise.all([
          listMessages(activeSession.id),
          listSessions(),
        ]);
        setMessagesBySession((prev) => ({
          ...prev,
          [activeSession.id]: updatedMsgs,
        }));
        setSessions(updatedSessions);
        showToast('已删除消息');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '删除消息失败');
      }
    },
    [activeSession, showToast],
  );

  const handleDeleteSession = useCallback(
    async (sessionId: string) => {
      try {
        await deleteSession(sessionId);
        const updatedSessions = await listSessions();
        setSessions(updatedSessions);
        setMessagesBySession((prev) => {
          const next = { ...prev };
          delete next[sessionId];
          return next;
        });
        if (activeSessionId === sessionId) {
          setActiveSessionId(updatedSessions[0]?.id ?? null);
          setMobileChatOpen(false);
        }
        showToast('已删除会话');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '删除会话失败');
      }
    },
    [activeSessionId, showToast],
  );

  const handleTriggerIllustration = useCallback(
    async (messageId: string) => {
      if (!activeSession || illustratingMsgId) return;
      setIllustratingMsgId(messageId);
      try {
        await triggerSceneIllustration(activeSession.id, messageId);
        const updatedMsgs = await listMessages(activeSession.id);
        setMessagesBySession((prev) => ({ ...prev, [activeSession.id]: updatedMsgs }));
        showToast('已为当前剧情生成场景插画');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '生成插画失败');
      } finally {
        setIllustratingMsgId(null);
      }
    },
    [activeSession, illustratingMsgId, showToast],
  );

  const handleStartChat = useCallback(async (characterId: string) => {
    const sess = await createSession(characterId);
    const [updatedSessions, msgs] = await Promise.all([
      listSessions(),
      listMessages(sess.id),
    ]);
    setSessions(updatedSessions);
    setMessagesBySession((prev) => ({ ...prev, [sess.id]: msgs }));
    setActiveSessionId(sess.id);
    setActiveTab('messages');
    setMobileChatOpen(true);
  }, []);

  const handleSaveCharacter = useCallback(
    async (
      card: CharacterCard,
      updatedWorldBooks?: WorldBook[],
    ): Promise<CharacterCard> => {
      const saved = await upsertCharacter(card, updatedWorldBooks);
      const [updatedChars, updatedBooks] = await Promise.all([
        listCharacters(),
        listWorldBooks(),
      ]);
      setCharacters(updatedChars);
      setWorldBooks(updatedBooks);
      showToast(`已保存角色「${saved.name}」`);
      return saved;
    },
    [showToast],
  );

  const handleManageCharacterWorldBooks = useCallback((characterId: string) => {
    setDetailOpen(false);
    setMobileChatOpen(false);
    setPendingEditCharacterRequest({ characterId, tab: 'worldbooks' });
    setActiveTab('characters');
  }, []);

  const handleUpdateSessionPersona = useCallback(
    async (sessionId: string, userPersonaName: string, userPersona: string) => {
      const updated = await updateSessionPersona(
        sessionId,
        userPersonaName,
        userPersona,
      );
      setSessions((prev) => prev.map((s) => (s.id === sessionId ? updated : s)));
      showToast('已更新当前对话的用户人设');
    },
    [showToast],
  );

  const handleDeleteCharacter = useCallback(
    async (characterId: string) => {
      try {
        await deleteCharacter(characterId);
        setCharacters(await listCharacters());
        showToast('已删除角色');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '删除角色失败');
      }
    },
    [showToast],
  );

  const handleSaveProvider = useCallback(
    async (config: ProviderConfig, apiKey?: string) => {
      await upsertProvider(config, apiKey);
      const updated = await listProviders();
      setProviders(updated);
      showToast(`已更新模型节点：${config.name}`);
    },
    [showToast],
  );

  const handleDeleteProvider = useCallback(
    async (providerId: string) => {
      try {
        await deleteProvider(providerId);
        setProviders(await listProviders());
        showToast('已删除模型供应商节点');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '删除节点失败');
      }
    },
    [showToast],
  );

  const handleSwitchPrimaryProvider = useCallback(
    async (providerId: string, modelId?: string) => {
      const sorted = [...providers].sort((a, b) => a.priority - b.priority);
      const target = sorted.find((p) => p.id === providerId);
      if (!target) return;

      const nextModel = modelId?.trim() || target.model;
      const nextModels = target.models?.includes(nextModel)
        ? target.models
        : [nextModel, ...(target.models ?? [])].filter(Boolean);

      const reordered = [
        {
          ...target,
          enabled: true,
          priority: 1,
          model: nextModel,
          models: nextModels,
        },
        ...sorted
          .filter((p) => p.id !== providerId)
          .map((p, idx) => ({ ...p, priority: idx + 2 })),
      ];
      await Promise.all(reordered.map((p) => upsertProvider(p)));
      setProviders(await listProviders());
      showToast(`主力模型已切换为 ${target.name} · ${nextModel}`);
    },
    [providers, showToast],
  );

  const handleMoveProviderPriority = useCallback(
    async (providerId: string, direction: 'up' | 'down') => {
      const sorted = [...providers].sort((a, b) => a.priority - b.priority);
      const idx = sorted.findIndex((p) => p.id === providerId);
      if (idx < 0) return;
      const swapIdx = direction === 'up' ? idx - 1 : idx + 1;
      if (swapIdx < 0 || swapIdx >= sorted.length) return;

      const next = [...sorted];
      const temp = next[idx];
      next[idx] = next[swapIdx];
      next[swapIdx] = temp;

      const normalized = next.map((p, i) => ({ ...p, priority: i + 1 }));
      await Promise.all(normalized.map((p) => upsertProvider(p)));
      setProviders(await listProviders());
    },
    [providers],
  );

  const handleSaveMediaProvider = useCallback(
    async (config: MediaProviderConfig, apiKey?: string) => {
      await upsertMediaProvider(config, apiKey);
      setMediaProviders(await listMediaProviders());
      showToast(`已更新多模态供应商：${config.name}`);
    },
    [showToast],
  );

  const handleDeleteMediaProvider = useCallback(
    async (providerId: string) => {
      try {
        await deleteMediaProvider(providerId);
        setMediaProviders(await listMediaProviders());
        showToast('已删除多模态供应商');
      } catch (err) {
        showToast(err instanceof Error ? err.message : '删除多模态供应商失败');
      }
    },
    [showToast],
  );

  const handleMoveMediaProviderPriority = useCallback(
    async (providerId: string, direction: 'up' | 'down') => {
      const sorted = [...mediaProviders].sort((a, b) => a.priority - b.priority);
      const idx = sorted.findIndex((p) => p.id === providerId);
      if (idx < 0) return;
      const swapIdx = direction === 'up' ? idx - 1 : idx + 1;
      if (swapIdx < 0 || swapIdx >= sorted.length) return;

      const next = [...sorted];
      const temp = next[idx];
      next[idx] = next[swapIdx];
      next[swapIdx] = temp;

      const normalized = next.map((p, i) => ({ ...p, priority: i + 1 }));
      await Promise.all(normalized.map((p) => upsertMediaProvider(p)));
      setMediaProviders(await listMediaProviders());
    },
    [mediaProviders],
  );

  const handleOpenApiSettings = useCallback(() => {
    setMobileChatOpen(false);
    setSettingsCategory('api');
    setActiveTab('settings');
  }, []);

  const handleOpenExperimentalSettings = useCallback(() => {
    setMobileChatOpen(false);
    setDetailOpen(false);
    setSettingsCategory('experimental');
    setActiveTab('settings');
  }, []);

  const handleToggleChatStickers = useCallback(
    async (enabled: boolean) => {
      try {
        const updated = await setStickerSettings({
          chatStickersEnabled: enabled,
        });
        setStickerSettingsState(updated);
        showToast(
          updated.chatStickersEnabled
            ? '已开启实验性功能：聊天表情包'
            : '已关闭聊天表情包（历史表情仍可查看）',
        );
      } catch (err) {
        showToast(err instanceof Error ? err.message : '更新聊天表情包开关失败');
      }
    },
    [showToast],
  );

  const handleCompleteOnboarding = useCallback(() => {
    try {
      localStorage.setItem(ONBOARDING_STORAGE_KEY, 'true');
    } catch {
      // ignore storage errors
    }
    setOnboardingOpen(false);
  }, []);

  const handleReopenOnboarding = useCallback(() => {
    setOnboardingOpen(true);
  }, []);

  const handleLaunchCharacterCreator = useCallback((tab: CreatorTab) => {
    try {
      localStorage.setItem(ONBOARDING_STORAGE_KEY, 'true');
    } catch {
      // ignore storage errors
    }
    setOnboardingOpen(false);
    setMobileChatOpen(false);
    setPendingCreatorTab(tab);
    setActiveTab('characters');
  }, []);

  const handleExportBackup = useCallback(() => {
    const payload = {
      exportedAt: new Date().toISOString(),
      characters,
      worldBooks,
      sessions,
      messagesBySession,
      settings,
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], {
      type: 'application/json',
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `mellowlight-backup-${new Date().toISOString().slice(0, 10)}.json`;
    link.click();
    URL.revokeObjectURL(url);
    showToast('已导出 JSON 备份文件');
  }, [characters, worldBooks, sessions, messagesBySession, settings, showToast]);

  const hideMobileBottomBar = activeTab === 'messages' && mobileChatOpen;

  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-[#F7F8FA] text-slate-900 md:flex-row dark:bg-[#0f1419] dark:text-slate-100">
      {/* Desktop 56px Left Rail */}
      <DesktopNavRail
        activeTab={activeTab}
        onSelectTab={(tab) => {
          setActiveTab(tab);
          if (tab !== 'messages') {
            setDetailOpen(false);
          }
          if (tab === 'settings') {
            setSettingsCategory('general');
          }
        }}
        totalUnread={totalUnread}
        theme={resolvedTheme}
        onToggleTheme={() =>
          updateSettings({
            themePreference: resolvedTheme === 'light' ? 'dark' : 'light',
          })
        }
      />

      {/* Main Content Area */}
      <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
        {activeTab === 'messages' && (
          <>
            <div
              className={`${
                mobileChatOpen ? 'hidden md:flex' : 'flex'
              } h-full w-full md:w-auto shrink-0`}
            >
              <SessionList
                sessions={sessions}
                characters={characters}
                activeSessionId={activeSession?.id ?? null}
                hasProviders={providers.length > 0}
                hasCharacters={characters.length > 0}
                onSelectSession={(id) => void handleSelectSession(id)}
                onDeleteSession={handleDeleteSession}
                onNewChatClick={() => setActiveTab('characters')}
                onOpenOnboarding={handleReopenOnboarding}
                onOpenApiSettings={handleOpenApiSettings}
              />
            </div>

            <div
              className={`${
                mobileChatOpen ? 'flex' : 'hidden md:flex'
              } min-h-0 min-w-0 flex-1`}
            >
              {activeSession ? (
                <>
                  <ChatView
                    session={activeSession}
                    character={activeCharacter}
                    messages={activeMessages}
                    providers={providers}
                    sending={sending}
                    illustratingMsgId={illustratingMsgId}
                    regeneratingMsgId={regeneratingMsgId}
                    detailOpen={detailOpen}
                    sendKey={settings.sendKey}
                    slashShortcutEnabled={settings.slashShortcutEnabled}
                    chatStickersEnabled={stickerSettings.chatStickersEnabled}
                    stickerLibraryVersion={stickerLibraryVersion}
                    onBackMobile={() => setMobileChatOpen(false)}
                    onToggleDetail={() => setDetailOpen((v) => !v)}
                    onSendMessage={handleSendMessage}
                    onSwitchBranch={handleSwitchBranch}
                    onEditMessage={handleEditMessage}
                    onRegenerateMessage={handleRegenerateMessage}
                    onDeleteMessage={handleDeleteMessage}
                    onTriggerIllustration={handleTriggerIllustration}
                    onOpenPvComposer={() => {
                      setMobileChatOpen(false);
                      setActiveTab('gallery');
                    }}
                    onSwitchPrimaryProvider={handleSwitchPrimaryProvider}
                    onOpenGatewaySettings={handleOpenApiSettings}
                    onOpenExperimentalSettings={handleOpenExperimentalSettings}
                  />
                  <CharacterDetailDrawer
                    open={detailOpen}
                    character={activeCharacter}
                    session={activeSession}
                    providers={providers}
                    worldBooks={worldBooks}
                    onClose={() => setDetailOpen(false)}
                    onOpenSettings={() => {
                      setDetailOpen(false);
                      handleOpenApiSettings();
                    }}
                    onManageWorldBooks={handleManageCharacterWorldBooks}
                    onUpdateSessionPersona={handleUpdateSessionPersona}
                    onCharacterUpdated={(updated) => {
                      setCharacters((prev) =>
                        prev.map((c) => (c.id === updated.id ? updated : c)),
                      );
                      showToast('已更新该角色的低档模型强化指令');
                    }}
                  />
                </>
              ) : (
                <WelcomeGuidePanel
                  providers={providers}
                  characters={characters}
                  onOpenOnboarding={handleReopenOnboarding}
                  onOpenApiSettings={handleOpenApiSettings}
                  onLaunchCharacterCreator={handleLaunchCharacterCreator}
                  onStartChat={handleStartChat}
                />
              )}
            </div>
          </>
        )}

        {activeTab === 'characters' && (
          <CharactersView
            characters={characters}
            worldBooks={worldBooks}
            pendingCreatorTab={pendingCreatorTab}
            onClearPendingCreatorTab={() => setPendingCreatorTab(null)}
            pendingEditRequest={pendingEditCharacterRequest}
            onClearPendingEditRequest={() => setPendingEditCharacterRequest(null)}
            onStartChat={handleStartChat}
            onSaveCharacter={handleSaveCharacter}
            onDeleteCharacter={handleDeleteCharacter}
            onOpenApiSettings={handleOpenApiSettings}
          />
        )}

        {activeTab === 'gallery' && (
          <GalleryView
            sessions={sessions}
            characters={characters}
            messagesBySession={messagesBySession}
            onJumpToSession={(sid) => void handleSelectSession(sid)}
          />
        )}

        {activeTab === 'settings' && (
          <SettingsView
            settings={settings}
            onUpdateSettings={updateSettings}
            providers={providers}
            mediaProviders={mediaProviders}
            platform={platform}
            initialCategory={settingsCategory}
            stickerSettings={stickerSettings}
            onToggleChatStickers={handleToggleChatStickers}
            onStickerConfirmed={() => setStickerLibraryVersion((v) => v + 1)}
            onSaveProvider={handleSaveProvider}
            onDeleteProvider={handleDeleteProvider}
            onMoveProviderPriority={handleMoveProviderPriority}
            onSaveMediaProvider={handleSaveMediaProvider}
            onDeleteMediaProvider={handleDeleteMediaProvider}
            onMoveMediaProviderPriority={handleMoveMediaProviderPriority}
            onExportBackup={handleExportBackup}
            onDataSynced={reloadWorkspaceData}
            onOpenOnboarding={handleReopenOnboarding}
            onShowToast={showToast}
          />
        )}
      </div>

      <OnboardingGuide
        open={onboardingOpen}
        providers={providers}
        characters={characters}
        onSaveProvider={handleSaveProvider}
        onLaunchCharacterCreator={handleLaunchCharacterCreator}
        onOpenApiSettings={handleOpenApiSettings}
        onStartChatWithCharacter={handleStartChat}
        onComplete={handleCompleteOnboarding}
      />

      {/* Mobile Bottom Navigation Bar */}
      {!hideMobileBottomBar && (
        <MobileBottomBar
          activeTab={activeTab}
          onSelectTab={(tab) => {
            setActiveTab(tab);
            setMobileChatOpen(false);
            if (tab === 'settings') {
              setSettingsCategory('general');
            }
          }}
          totalUnread={totalUnread}
        />
      )}

      {/* Subtle Toast */}
      {toast && (
        <div className="pointer-events-none fixed left-1/2 top-5 z-50 -translate-x-1/2 rounded-full bg-slate-900/90 px-4 py-1.5 text-xs font-medium text-white shadow-lg backdrop-blur dark:bg-teal-600/95">
          {toast}
        </div>
      )}
    </div>
  );
}
