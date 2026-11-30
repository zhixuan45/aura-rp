import {
  Image as ImageIcon,
  MessageCircle,
  Moon,
  Settings,
  Sparkles,
  Sun,
  Users,
} from 'lucide-react';
import type { NavTab, ThemeMode } from '../types/models';
import { getLocalizedAppName } from '../utils/appBrand';

interface NavRailProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  totalUnread: number;
  theme: ThemeMode;
  onToggleTheme: () => void;
}

const DESKTOP_ITEMS: Array<{ id: NavTab; label: string; icon: typeof MessageCircle }> = [
  { id: 'messages', label: '消息', icon: MessageCircle },
  { id: 'characters', label: '角色', icon: Users },
  { id: 'gallery', label: '画廊', icon: ImageIcon },
  { id: 'settings', label: '设置', icon: Settings },
];

const MOBILE_ITEMS: Array<{ id: NavTab; label: string; icon: typeof MessageCircle }> = [
  { id: 'messages', label: '消息', icon: MessageCircle },
  { id: 'characters', label: '角色', icon: Users },
  { id: 'gallery', label: '画廊', icon: ImageIcon },
  { id: 'settings', label: '我的', icon: Settings },
];

export function DesktopNavRail({
  activeTab,
  onSelectTab,
  totalUnread,
  theme,
  onToggleTheme,
}: NavRailProps) {
  return (
    <aside
      aria-label="主导航"
      className="hidden md:flex w-[56px] shrink-0 flex-col items-center justify-between border-r border-[#E5E7EB] bg-[#F7F8FA] py-3 dark:border-[#27323f] dark:bg-[#11171e]"
    >
      <div className="flex flex-col items-center gap-3">
        <div
          title={getLocalizedAppName()}
          className="bg-accent mb-1 flex h-9 w-9 items-center justify-center rounded-xl text-white shadow-sm"
        >
          <Sparkles className="h-4 w-4" />
        </div>

        <nav className="flex flex-col items-center gap-1.5">
          {DESKTOP_ITEMS.map(({ id, label, icon: Icon }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                title={label}
                onClick={() => onSelectTab(id)}
                className={`group relative flex h-10 w-10 flex-col items-center justify-center rounded-xl transition-colors ${
                  active
                    ? 'bg-accent-soft text-accent'
                    : 'text-slate-500 hover:bg-slate-200/60 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-white/10 dark:hover:text-slate-100'
                }`}
              >
                <Icon className="h-[19px] w-[19px]" strokeWidth={active ? 2.2 : 1.8} />
                {id === 'messages' && totalUnread > 0 && (
                  <span className="bg-accent absolute right-1 top-1 flex h-4 min-w-[16px] items-center justify-center rounded-full px-1 text-[10px] font-semibold leading-none text-white">
                    {totalUnread > 99 ? '99+' : totalUnread}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      <button
        type="button"
        onClick={onToggleTheme}
        title={theme === 'light' ? '切换到深色模式' : '切换到浅色模式'}
        className="flex h-9 w-9 items-center justify-center rounded-xl text-slate-500 transition-colors hover:bg-slate-200/60 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-white/10 dark:hover:text-slate-100"
      >
        {theme === 'light' ? <Moon className="h-[18px] w-[18px]" /> : <Sun className="h-[18px] w-[18px]" />}
      </button>
    </aside>
  );
}

export function MobileBottomBar({
  activeTab,
  onSelectTab,
  totalUnread,
}: Omit<NavRailProps, 'theme' | 'onToggleTheme'>) {
  return (
    <nav
      aria-label="底部导航"
      className="pb-safe md:hidden flex shrink-0 items-center justify-around border-t border-[#E5E7EB] bg-white/95 backdrop-blur dark:border-[#27323f] dark:bg-[#161d24]/95"
    >
      {MOBILE_ITEMS.map(({ id, label, icon: Icon }) => {
        const active = activeTab === id;
        return (
          <button
            key={id}
            type="button"
            onClick={() => onSelectTab(id)}
            className={`relative flex flex-1 flex-col items-center justify-center gap-0.5 py-2 text-[11px] font-medium transition-colors ${
              active
                ? 'text-accent'
                : 'text-slate-500 dark:text-slate-400'
            }`}
          >
            <div className="relative">
              <Icon className="h-5 w-5" strokeWidth={active ? 2.2 : 1.8} />
              {id === 'messages' && totalUnread > 0 && (
                <span className="bg-accent absolute -right-2.5 -top-1 flex h-4 min-w-[16px] items-center justify-center rounded-full px-1 text-[10px] font-semibold leading-none text-white">
                  {totalUnread > 99 ? '99+' : totalUnread}
                </span>
              )}
            </div>
            <span>{label}</span>
          </button>
        );
      })}
    </nav>
  );
}
