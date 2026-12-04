import {
  CalendarRange,
  CheckSquare,
  Clock,
  Moon,
  PictureInPicture2,
  Settings,
  Sun,
} from "lucide-react";
import type { AppTheme, NavTab, TickTickConnectionStatus } from "../types";

interface SidebarProps {
  activeTab: NavTab;
  theme: AppTheme;
  onSelect: (tab: NavTab) => void;
  onToggleTheme: () => void;
  onToggleMiniTimer: () => void;
  ticktickStatus?: TickTickConnectionStatus | null;
}

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof Clock }[] = [
  { id: "timer", label: "Timer", icon: Clock },
  { id: "timeline", label: "Timeline", icon: CalendarRange },
  { id: "ticktick", label: "TickTick", icon: CheckSquare },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar({
  activeTab,
  theme,
  onSelect,
  onToggleTheme,
  onToggleMiniTimer,
  ticktickStatus,
}: SidebarProps) {
  const pendingCount = ticktickStatus?.queue.pendingCount ?? 0;
  const failedCount = ticktickStatus?.queue.failedCount ?? 0;
  const unsyncedCount = pendingCount + failedCount;

  return (
    <aside className="flex w-48 shrink-0 touch-none flex-col border-r border-line-subtle bg-sidebar">
      {/* Brand header aligned with TimerBar height */}
      <div className="flex h-14 items-center justify-between border-b border-line-subtle px-4">
        <div className="flex items-center gap-2.5">
          <div className="flex h-6 w-6 items-center justify-center rounded-md bg-gradient-to-br from-indigo-400 to-indigo-600 text-xs font-bold text-white shadow-sm shadow-indigo-500/25">
            t
          </div>
          <span className="text-[15px] font-semibold tracking-tight text-fg">tempo</span>
        </div>
        <span className="font-mono text-[10px] font-medium tabular-nums text-fg-faint">
          v{__APP_VERSION__}
        </span>
      </div>

      {/* Primary Navigation */}
      <nav className="flex-1 space-y-0.5 px-2.5 py-3">
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
          const active = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelect(id)}
              className={`group relative flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-[13px] font-medium transition-colors ${
                active
                  ? "bg-active text-fg"
                  : "text-fg-muted hover:bg-control hover:text-fg"
              }`}
            >
              {active && (
                <span className="absolute left-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-r-full bg-indigo-500 dark:bg-indigo-400" />
              )}

              <span className="flex items-center gap-2.5">
                <Icon
                  className={`h-4 w-4 shrink-0 transition-colors ${
                    active
                      ? "text-indigo-600 dark:text-indigo-400"
                      : "text-fg-faint group-hover:text-fg-secondary"
                  }`}
                />
                <span>{label}</span>
              </span>

              {id === "ticktick" && ticktickStatus && (
                <span className="flex items-center gap-1.5">
                  {unsyncedCount > 0 && (
                    <span
                      title={`대기 ${pendingCount} · 실패 ${failedCount}`}
                      className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] font-semibold leading-none tabular-nums ${
                        failedCount > 0
                          ? "bg-rose-500/15 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300"
                          : "bg-amber-500/15 text-amber-700 dark:bg-amber-500/20 dark:text-amber-300"
                      }`}
                    >
                      {unsyncedCount}
                    </span>
                  )}
                  <span
                    title={ticktickStatus.connected ? "TickTick 연결됨" : "TickTick 미연결"}
                    className={`h-1.5 w-1.5 rounded-full ${
                      ticktickStatus.authInProgress
                        ? "animate-pulse bg-sky-500 dark:bg-sky-400"
                        : ticktickStatus.connected
                          ? "bg-emerald-500 dark:bg-emerald-400"
                          : "bg-fg-faint/50"
                    }`}
                  />
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Quiet Utility Footer */}
      <div className="space-y-1 border-t border-line-subtle p-2.5">
        <button
          type="button"
          onClick={onToggleTheme}
          title={theme === "dark" ? "라이트 모드로 전환" : "다크 모드로 전환"}
          className="flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-xs font-medium text-fg-muted transition-colors hover:bg-control hover:text-fg"
        >
          {theme === "dark" ? (
            <Sun className="h-3.5 w-3.5 text-amber-400" />
          ) : (
            <Moon className="h-3.5 w-3.5 text-indigo-500" />
          )}
          <span>{theme === "dark" ? "라이트 모드" : "다크 모드"}</span>
        </button>
        <button
          type="button"
          onClick={onToggleMiniTimer}
          className="flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-xs font-medium text-fg-muted transition-colors hover:bg-control hover:text-fg"
        >
          <PictureInPicture2 className="h-3.5 w-3.5 text-fg-faint" />
          <span>Mini Timer</span>
        </button>
      </div>
    </aside>
  );
}
