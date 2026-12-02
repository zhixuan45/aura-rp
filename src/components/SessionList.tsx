import { Compass, Cpu, Pin, Plus, Search, Sparkles, Trash2 } from 'lucide-react';
import { useMemo, useState } from 'react';
import type { CharacterCard, Session } from '../types/models';
import { Avatar } from './Avatar';

interface SessionListProps {
  sessions: Session[];
  characters: CharacterCard[];
  activeSessionId: string | null;
  hasProviders?: boolean;
  hasCharacters?: boolean;
  onSelectSession: (sessionId: string) => void;
  onDeleteSession: (sessionId: string) => Promise<void>;
  onNewChatClick: () => void;
  onOpenOnboarding?: () => void;
  onOpenApiSettings?: () => void;
}

function formatSessionTime(ts: number): string {
  const date = new Date(ts);
  const now = new Date();
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();

  if (sameDay) {
    return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' });
  }
  return `${date.getMonth() + 1}/${date.getDate()}`;
}

export function SessionList({
  sessions,
  characters,
  activeSessionId,
  hasProviders = true,
  hasCharacters = true,
  onSelectSession,
  onDeleteSession,
  onNewChatClick,
  onOpenOnboarding,
  onOpenApiSettings,
}: SessionListProps) {
  const [query, setQuery] = useState('');

  const charMap = useMemo(() => {
    const map = new Map<string, CharacterCard>();
    for (const c of characters) {
      map.set(c.id, c);
    }
    return map;
  }, [characters]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const sorted = [...sessions].sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      return b.updatedAt - a.updatedAt;
    });
    if (!q) return sorted;
    return sorted.filter((s) => {
      const char = charMap.get(s.characterId);
      return (
        s.title.toLowerCase().includes(q) ||
        s.lastMessagePreview.toLowerCase().includes(q) ||
        (char?.name.toLowerCase().includes(q) ?? false)
      );
    });
  }, [sessions, query, charMap]);

  return (
    <section
      aria-label="消息列表"
      className="flex h-full w-full md:w-[300px] shrink-0 flex-col border-r border-[#E5E7EB] bg-white dark:border-[#27323f] dark:bg-[#161d24]"
    >
      {/* Header + Search */}
      <div className="pt-safe px-3.5 pb-2.5 pt-3">
        <div className="mb-2.5 flex items-center justify-between">
          <h1 className="text-base font-semibold tracking-tight text-slate-900 dark:text-slate-100">
            消息
          </h1>
          <button
            type="button"
            onClick={onNewChatClick}
            title="新建角色对话"
            className="flex h-8 w-8 items-center justify-center rounded-lg bg-[#F7F8FA] text-slate-600 transition-colors hover:bg-teal-50 hover:text-teal-700 dark:bg-[#1f2933] dark:text-slate-300 dark:hover:bg-teal-500/15 dark:hover:text-teal-300"
          >
            <Plus className="h-4 w-4" />
          </button>
        </div>

        <label className="flex items-center gap-2 rounded-xl bg-[#F7F8FA] px-3 py-2 text-sm text-slate-700 ring-1 ring-transparent transition focus-within:bg-white focus-within:ring-teal-500/40 dark:bg-[#1f2933] dark:text-slate-200 dark:focus-within:bg-[#161d24]">
          <Search className="h-4 w-4 shrink-0 text-slate-400" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索角色或聊天记录"
            className="w-full bg-transparent text-[13px] outline-none placeholder:text-slate-400 dark:placeholder:text-slate-500"
          />
        </label>
      </div>

      {/* Conversation Rows */}
      <div className="ml-scroll flex-1 overflow-y-auto px-2 pb-2">
        {sessions.length === 0 ? (
          <div className="mx-1 mt-3 rounded-2xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA]/80 p-4 text-center dark:border-[#27323f] dark:bg-[#1f2933]/60">
            <div className="bg-accent-soft text-accent mx-auto flex h-9 w-9 items-center justify-center rounded-xl">
              <Sparkles className="h-4 w-4" />
            </div>
            <p className="mt-2.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
              暂无会话记录
            </p>
            <p className="mt-1 text-[11.5px] leading-relaxed text-slate-500 dark:text-slate-400">
              {hasCharacters
                ? '前往角色库选择一位角色，即可开启新对话。'
                : '先创建或导入第一位角色，并按需配置模型 API。'}
            </p>
            <div className="mt-3 flex flex-col gap-1.5">
              <button
                type="button"
                onClick={onNewChatClick}
                className="bg-accent inline-flex w-full items-center justify-center gap-1.5 rounded-xl px-3 py-2 text-xs font-medium text-white"
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{hasCharacters ? '选择角色开始对话' : '创建 / 导入角色'}</span>
              </button>
              {!hasProviders && onOpenApiSettings && (
                <button
                  type="button"
                  onClick={onOpenApiSettings}
                  className="inline-flex w-full items-center justify-center gap-1.5 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-teal-500/40 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-200"
                >
                  <Cpu className="h-3.5 w-3.5" />
                  <span>配置模型 API</span>
                </button>
              )}
              {onOpenOnboarding && (
                <button
                  type="button"
                  onClick={onOpenOnboarding}
                  className="inline-flex w-full items-center justify-center gap-1.5 rounded-xl px-3 py-1.5 text-[11.5px] font-medium text-teal-600 hover:bg-teal-500/10 dark:text-teal-400"
                >
                  <Compass className="h-3.5 w-3.5" />
                  <span>打开新手引导</span>
                </button>
              )}
            </div>
          </div>
        ) : filtered.length === 0 ? (
          <div className="px-4 py-12 text-center text-xs text-slate-400 dark:text-slate-500">
            没有匹配的对话
          </div>
        ) : (
          <ul className="space-y-0.5">
            {filtered.map((session) => {
              const char = charMap.get(session.characterId);
              const isSelected = session.id === activeSessionId;
              return (
                <li key={session.id} className="group relative">
                  <button
                    type="button"
                    onClick={() => onSelectSession(session.id)}
                    className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2.5 pr-9 text-left transition-colors ${
                      isSelected
                        ? 'bg-accent-soft'
                        : 'hover:bg-[#F7F8FA] dark:hover:bg-white/5'
                    }`}
                  >
                    <Avatar
                      src={char?.avatar}
                      name={char?.name ?? session.title}
                      size="md"
                      online
                    />

                    <div className="min-w-0 flex-1">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1">
                          <span
                            className={`truncate text-[14px] font-medium ${
                              isSelected
                                ? 'text-accent'
                                : 'text-slate-900 dark:text-slate-100'
                            }`}
                          >
                            {char?.name ?? session.title}
                          </span>
                          {session.pinned && (
                            <Pin className="text-accent h-3 w-3 shrink-0 opacity-75" />
                          )}
                        </div>
                        <span className="shrink-0 text-[11px] text-slate-400 group-hover:opacity-0 dark:text-slate-500">
                          {formatSessionTime(session.updatedAt)}
                        </span>
                      </div>

                      <div className="mt-0.5 flex items-center justify-between gap-2">
                        <p className="truncate text-[12.5px] text-slate-500 dark:text-slate-400">
                          {session.lastMessagePreview || '开始第一句对话…'}
                        </p>
                        {session.unreadCount > 0 && (
                          <span className="bg-accent flex h-4 min-w-[16px] shrink-0 items-center justify-center rounded-full px-1.5 text-[10px] font-semibold text-white">
                            {session.unreadCount}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>

                  <button
                    type="button"
                    title="删除会话"
                    aria-label={`删除会话 ${char?.name ?? session.title}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      void onDeleteSession(session.id);
                    }}
                    className="absolute right-2 top-3 flex h-6 w-6 items-center justify-center rounded-lg text-slate-400 opacity-0 transition-opacity hover:bg-rose-50 hover:text-rose-600 group-hover:opacity-100 focus-visible:opacity-100 dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </section>
  );
}
