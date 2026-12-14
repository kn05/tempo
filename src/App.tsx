import { X } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { IdleReturnModal } from "./components/IdleReturnModal";
import { SettingsView, type SettingsDraft } from "./components/SettingsView";
import { Sidebar } from "./components/Sidebar";
import { TickTickView } from "./components/TickTickView";
import { TimelineView } from "./components/TimelineView";
import { TimerBar } from "./components/TimerBar";
import { TimerListView } from "./components/TimerListView";
import { matchTagByName } from "./lib/quickEntry";
import {
  cancelTickTickOAuthLogin,
  connectTickTickPersonalToken,
  createTimeEntry,
  deleteTag,
  deleteTimeEntry,
  disconnectTickTick,
  enqueueTickTickSync,
  getPendingIdlePrompt,
  getPlatformStatus,
  getRunningTimer,
  getSettings,
  getShortcutStatus,
  getTickTickStatus,
  listActivityLogs,
  listDiscoverableApps,
  listTags,
  listTickTickProjects,
  listTickTickTasks,
  listTimeEntries,
  listTimeEntriesInRange,
  onEntriesChanged,
  onFocusQuickEntry,
  onIdleReturn,
  onSettingsChanged,
  onTickTickChanged,
  onTimerChanged,
  processTickTickSyncQueue,
  pullTickTickCache,
  resolveIdle,
  retryFailedTickTickSyncs,
  saveTickTickOAuthConfig,
  startTickTickOAuthLogin,
  startTimer,
  stopTimer,
  toggleMiniTimer,
  updateSettings,
  updateTimeEntry,
  upsertTag,
} from "./lib/tauri";
import {
  cleanProcessLabel,
  dedupeProcessList,
  getDayRangeMs,
  matchesAnyProcess,
  processNameMatches,
} from "./lib/time";
import { applyThemeToDocument, getStoredTheme, normalizeTheme, THEME_STORAGE_KEY } from "./lib/theme";
import type {
  ActivityLog,
  AppSettings,
  AppTheme,
  CreateTimeEntryInput,
  DiscoverableApp,
  IdleResolutionAction,
  IdleReturnPrompt,
  NavTab,
  OAuthLoginStartResult,
  PlatformStatus,
  SaveOAuthConfigInput,
  ShortcutStatus,
  StartTimerInput,
  SyncMode,
  Tag,
  TickTickConnectionStatus,
  TickTickProject,
  TickTickPullResult,
  TickTickSyncBatchResult,
  TickTickTask,
  TimeEntry,
  UpdateTimeEntryInput,
} from "./types";

function parseCsvList(raw: string): string[] {
  return raw
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

function buildSettingsDraft(loaded: AppSettings): SettingsDraft {
  return {
    pollIntervalMs: String(loaded.pollIntervalMs),
    idleThresholdMin: String(Math.round(loaded.idleThresholdMs / 60_000)),
    sleepGapSec: String(Math.round(loaded.sleepGapThresholdMs / 1_000)),
    redactedProcesses: [...loaded.redactedProcesses],
    redactedTitleKeywords: loaded.redactedTitleKeywords.join(", "),
    excludedProcesses: [...loaded.excludedProcesses],
    syncMode: loaded.syncMode,
    fallbackProjectId: loaded.fallbackProjectId ?? "",
    stopTimerOnQuit: loaded.stopTimerOnQuit,
    timelineMinDurationSec: String(Math.round(loaded.timelineMinDurationMs / 1_000)),
    shortcutToggleTimer: loaded.shortcutToggleTimer ?? "",
    shortcutQuickEntry: loaded.shortcutQuickEntry ?? "",
    miniTimerAlwaysOnTop: loaded.miniTimerAlwaysOnTop,
    autoSyncOnStop: loaded.autoSyncOnStop,
    ticktickTimeZone: loaded.ticktickTimeZone ?? "",
    ticktickOauthClientId: loaded.ticktickOauthClientId ?? "",
    ticktickOauthRedirectPort: loaded.ticktickOauthRedirectPort ?? 18492,
    theme: normalizeTheme(loaded.theme),
  };
}

interface ToastState {
  message: string;
  actionLabel?: string;
  onAction?: () => void;
}

export default function App() {
  const [activeTab, setActiveTab] = useState<NavTab>("timer");
  const [theme, setTheme] = useState<AppTheme>(() => getStoredTheme());
  const [status, setStatus] = useState<PlatformStatus | null>(null);
  const [ticktickStatus, setTickTickStatus] = useState<TickTickConnectionStatus | null>(null);
  const [runningEntry, setRunningEntry] = useState<TimeEntry | null>(null);
  const [entries, setEntries] = useState<TimeEntry[]>([]);
  const [projects, setProjects] = useState<TickTickProject[]>([]);
  const [tasks, setTasks] = useState<TickTickTask[]>([]);
  const [tags, setTags] = useState<Tag[]>([]);

  // Timeline state (for selected local date)
  const [timelineDate, setTimelineDate] = useState<Date>(() => new Date());
  const [timelineLogs, setTimelineLogs] = useState<ActivityLog[]>([]);
  const [timelineEntries, setTimelineEntries] = useState<TimeEntry[]>([]);

  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [settingsDraft, setSettingsDraft] = useState<SettingsDraft | null>(null);
  const [shortcutStatus, setShortcutStatus] = useState<ShortcutStatus | null>(null);
  const [settingsSavedIndicator, setSettingsSavedIndicator] = useState(false);
  const [discoverableApps, setDiscoverableApps] = useState<DiscoverableApp[]>([]);
  const [loadingDiscoverableApps, setLoadingDiscoverableApps] = useState(false);

  const [idlePrompt, setIdlePrompt] = useState<IdleReturnPrompt | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);

  const activeTabRef = useRef<NavTab>("timer");
  activeTabRef.current = activeTab;
  const timerInputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);
  const silentPullInFlightRef = useRef(false);
  const lastSilentPullAttemptRef = useRef(0);
  const lastPullAtRef = useRef<number | null>(null);
  lastPullAtRef.current = ticktickStatus?.lastPullAt ?? null;

  const showToast = useCallback(
    (message: string, options?: { actionLabel?: string; onAction?: () => void; durationMs?: number }) => {
      setToast({
        message,
        actionLabel: options?.actionLabel,
        onAction: options?.onAction,
      });
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      const timeoutMs = options?.durationMs ?? (options?.onAction ? 5_500 : 3_500);
      toastTimerRef.current = window.setTimeout(() => {
        setToast(null);
        toastTimerRef.current = null;
      }, timeoutMs);
    },
    [],
  );

  const refreshDiscoverableApps = useCallback(async () => {
    setLoadingDiscoverableApps(true);
    try {
      const apps = await listDiscoverableApps();
      setDiscoverableApps(apps);
    } catch {
      // Keep previous list if scan fails.
    } finally {
      setLoadingDiscoverableApps(false);
    }
  }, []);

  const hydrateSettingsDraft = useCallback((loaded: AppSettings) => {
    const normalizedTheme = normalizeTheme(loaded.theme);
    const normalizedLoaded: AppSettings = { ...loaded, theme: normalizedTheme };
    setSettings(normalizedLoaded);
    setSettingsDraft(buildSettingsDraft(normalizedLoaded));
    setTheme(normalizedTheme);
    applyThemeToDocument(normalizedTheme);
  }, []);

  const refreshTimelineForDate = useCallback(
    async (date: Date, minDurationMs: number) => {
      const { startMs, endMs } = getDayRangeMs(date);
      const [logs, dayEntries] = await Promise.all([
        listActivityLogs(startMs, endMs, minDurationMs),
        listTimeEntriesInRange(startMs, endMs),
      ]);
      setTimelineLogs(logs);
      setTimelineEntries(dayEntries);
    },
    [],
  );

  const refresh = useCallback(async () => {
    const [
      platformStatus,
      loadedTickTickStatus,
      running,
      list,
      loadedProjects,
      loadedTasks,
      loadedTags,
      pendingPrompt,
      loadedSettings,
      loadedShortcutStatus,
    ] = await Promise.all([
      getPlatformStatus(),
      getTickTickStatus(),
      getRunningTimer(),
      listTimeEntries(200),
      listTickTickProjects(false),
      listTickTickTasks({ limit: 500 }),
      listTags(),
      getPendingIdlePrompt(),
      getSettings(),
      getShortcutStatus(),
    ]);

    setStatus(platformStatus);
    setTickTickStatus(loadedTickTickStatus);
    setRunningEntry(running);
    setEntries(list);
    setProjects(loadedProjects);
    setTasks(loadedTasks);
    setTags(loadedTags);
    setIdlePrompt(pendingPrompt);
    setShortcutStatus(loadedShortcutStatus);
    hydrateSettingsDraft(loadedSettings);

    if (activeTabRef.current === "timeline") {
      await refreshTimelineForDate(timelineDate, loadedSettings.timelineMinDurationMs);
    }
  }, [hydrateSettingsDraft, refreshTimelineForDate, timelineDate]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const params = new URLSearchParams(window.location.search);
    if (params.get("focus") === "quick-entry") {
      const rafId = window.requestAnimationFrame(() => {
        timerInputRef.current?.focus();
        timerInputRef.current?.select();
      });
      window.history.replaceState(null, "", window.location.pathname);
      return () => window.cancelAnimationFrame(rafId);
    }
  }, []);

  useEffect(() => {
    applyThemeToDocument(theme);
  }, [theme]);

  useEffect(() => {
    function handleStorage(event: StorageEvent) {
      if (event.key === THEME_STORAGE_KEY && event.newValue) {
        setTheme(normalizeTheme(event.newValue));
      }
    }
    window.addEventListener("storage", handleStorage);
    return () => window.removeEventListener("storage", handleStorage);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!settings) return;
    if (activeTab === "timeline") {
      void refreshTimelineForDate(timelineDate, settings.timelineMinDurationMs);
    } else {
      setTimelineLogs([]);
      setTimelineEntries([]);
    }
  }, [activeTab, timelineDate, settings, refreshTimelineForDate]);

  const syncTickTickTasksSilently = useCallback(
    async (options?: { minAgeMs?: number; force?: boolean }) => {
      if (!ticktickStatus?.connected) return;
      if (silentPullInFlightRef.current) return;
      const now = Date.now();
      const minAgeMs = options?.minAgeMs ?? 15_000;
      if (!options?.force) {
        const lastPull = Math.max(
          lastPullAtRef.current ?? 0,
          lastSilentPullAttemptRef.current,
        );
        if (now - lastPull < minAgeMs) return;
      }

      silentPullInFlightRef.current = true;
      lastSilentPullAttemptRef.current = now;
      try {
        await pullTickTickCache();
        await refresh();
      } catch {
        // Ignore transient offline/network errors during background refresh.
      } finally {
        silentPullInFlightRef.current = false;
      }
    },
    [ticktickStatus?.connected, refresh],
  );

  const handleEnsureFreshTasks = useCallback(() => {
    void syncTickTickTasksSilently({ minAgeMs: 10_000 });
  }, [syncTickTickTasksSilently]);

  const handleRefreshTimeline = useCallback(async () => {
    if (ticktickStatus?.connected) {
      await syncTickTickTasksSilently({ force: true });
    }
    await refresh();
  }, [ticktickStatus?.connected, syncTickTickTasksSilently, refresh]);

  useEffect(() => {
    if (activeTab === "settings") {
      void refreshDiscoverableApps();
    } else if (activeTab === "timeline" || activeTab === "ticktick") {
      void syncTickTickTasksSilently({ minAgeMs: 15_000 });
    }
  }, [activeTab, refreshDiscoverableApps, syncTickTickTasksSilently]);

  useEffect(() => {
    if (activeTab !== "timeline" || !ticktickStatus?.connected) return;
    function handleWindowFocus() {
      void syncTickTickTasksSilently({ minAgeMs: 5_000 });
    }
    function handleVisibilityChange() {
      if (document.visibilityState === "visible") {
        void syncTickTickTasksSilently({ minAgeMs: 5_000 });
      }
    }
    window.addEventListener("focus", handleWindowFocus);
    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => {
      window.removeEventListener("focus", handleWindowFocus);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, [activeTab, ticktickStatus?.connected, syncTickTickTasksSilently]);

  useEffect(() => {
    let disposed = false;
    let unlistenIdle: (() => void) | undefined;
    let unlistenTimer: (() => void) | undefined;
    let unlistenEntries: (() => void) | undefined;
    let unlistenFocus: (() => void) | undefined;
    let unlistenTickTick: (() => void) | undefined;
    let unlistenSettings: (() => void) | undefined;

    void onIdleReturn((prompt) => {
      if (!disposed) setIdlePrompt(prompt);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenIdle = fn;
    });

    void onTimerChanged(() => {
      if (!disposed) void refresh();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenTimer = fn;
    });

    void onEntriesChanged(() => {
      if (!disposed) void refresh();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenEntries = fn;
    });

    void onFocusQuickEntry(() => {
      if (!disposed) {
        timerInputRef.current?.focus();
        timerInputRef.current?.select();
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlistenFocus = fn;
    });

    void onTickTickChanged(() => {
      if (!disposed) void refresh();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenTickTick = fn;
    });

    void onSettingsChanged((updated) => {
      if (!disposed) {
        hydrateSettingsDraft(updated);
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlistenSettings = fn;
    });

    return () => {
      disposed = true;
      unlistenIdle?.();
      unlistenTimer?.();
      unlistenEntries?.();
      unlistenFocus?.();
      unlistenTickTick?.();
      unlistenSettings?.();
    };
  }, [refresh, hydrateSettingsDraft]);

  async function handleStart(input: StartTimerInput) {
    await startTimer(input);
    await refresh();
  }

  async function handleStop() {
    await stopTimer();
    await refresh();
  }

  async function handleUpdateEntry(id: string, input: UpdateTimeEntryInput) {
    const prev =
      entries.find((e) => e.id === id) ?? timelineEntries.find((e) => e.id === id) ?? null;
    const updated = await updateTimeEntry(id, input);
    await refresh();
    if (
      prev?.syncStatus === "synced" &&
      updated?.syncStatus === "pending" &&
      updated.endedAt !== null
    ) {
      showToast(
        ticktickStatus?.connected ? "TickTick 수정사항 반영 중..." : "TickTick 수정 대기 큐 저장됨",
      );
    }
  }

  async function handleCreateEntry(input: CreateTimeEntryInput): Promise<TimeEntry> {
    const created = await createTimeEntry(input);
    await refresh();
    return created;
  }

  async function handleDeleteEntry(id: string) {
    await deleteTimeEntry(id);
    await refresh();
  }

  async function handleStartSimilar(entry: TimeEntry) {
    await startTimer({
      description: entry.description,
      ticktickProjectId: entry.ticktickProjectId,
      ticktickParentTaskId: entry.ticktickParentTaskId,
      tagIds: [...entry.tagIds],
    });
    await refresh();
  }

  async function handleStartTaskTimer(task: TickTickTask) {
    const mappedTagIds: string[] = [];
    for (const tagName of task.tags) {
      const existing = matchTagByName(tagName, tags);
      if (existing) {
        mappedTagIds.push(existing.id);
      } else {
        const created = await upsertTag(tagName, "ticktick", null);
        mappedTagIds.push(created.id);
      }
    }
    await startTimer({
      description: task.title,
      ticktickProjectId: task.projectId,
      ticktickParentTaskId: task.id,
      tagIds: mappedTagIds,
    });
    setActiveTab("timer");
    await refresh();
  }

  async function handleCreateTag(name: string, color?: string | null): Promise<Tag> {
    const created = await upsertTag(name, "local", color ?? null);
    setTags((prev) =>
      prev.some((t) => t.id === created.id)
        ? prev
        : [...prev, created].sort((a, b) => a.name.localeCompare(b.name)),
    );
    return created;
  }

  async function handleDeleteTag(id: string) {
    await deleteTag(id);
    await refresh();
  }

  async function handleToggleMiniTimer() {
    await toggleMiniTimer();
  }

  async function handleChangeTheme(nextTheme: AppTheme) {
    setTheme(nextTheme);
    applyThemeToDocument(nextTheme);
    setSettingsDraft((prev) => (prev ? { ...prev, theme: nextTheme } : prev));
    if (settings) {
      const saved = await updateSettings({ ...settings, theme: nextTheme });
      setSettings(saved);
    }
  }

  async function handleRequestTickTickSync(entry: TimeEntry, syncMode?: SyncMode) {
    try {
      const queued = await enqueueTickTickSync(entry.id, syncMode ?? null);
      await refresh();
      const isFocus = (syncMode ?? queued.syncMode ?? settings?.syncMode) === "focus";
      showToast(
        ticktickStatus?.connected
          ? isFocus
            ? "TickTick Focus 등록됨"
            : "TickTick 동기화 등록됨"
          : isFocus
            ? "Focus 대기 큐 저장됨"
            : "대기 큐 저장됨",
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleSaveOAuthConfig(input: SaveOAuthConfigInput) {
    const next = await saveTickTickOAuthConfig(input);
    setTickTickStatus(next);
    await refresh();
    showToast("OAuth2 설정 저장됨");
  }

  async function handleStartOAuthLogin(): Promise<OAuthLoginStartResult> {
    const result = await startTickTickOAuthLogin();
    await refresh();
    showToast("브라우저 인증 대기 중");
    return result;
  }

  async function handleCancelOAuthLogin() {
    const next = await cancelTickTickOAuthLogin();
    setTickTickStatus(next);
    showToast("OAuth2 인증 취소됨");
  }

  async function handleConnectPersonalToken(token: string) {
    const next = await connectTickTickPersonalToken(token);
    setTickTickStatus(next);
    try {
      const pull = await pullTickTickCache();
      await refresh();
      showToast(`TickTick 연결 · ${pull.projectsSynced} 프로젝트 · ${pull.tasksSynced} 태스크`);
    } catch {
      await refresh();
      showToast("TickTick 연결됨");
    }
  }

  async function handleDisconnectTickTick() {
    const next = await disconnectTickTick();
    setTickTickStatus(next);
    showToast("TickTick 연결 해제됨");
  }

  async function handlePullTickTickCache(): Promise<TickTickPullResult> {
    const res = await pullTickTickCache();
    await refresh();
    showToast(`Pull · ${res.projectsSynced} 프로젝트 · ${res.tasksSynced} 태스크`);
    return res;
  }

  async function handleProcessTickTickQueue(): Promise<TickTickSyncBatchResult> {
    const batch = await processTickTickSyncQueue();
    await refresh();
    if (batch.processed === 0 && batch.skipped > 0) {
      showToast("오프라인 · 대기 유지");
    } else {
      showToast(`전송 · 성공 ${batch.synced} · 실패 ${batch.failed}`);
    }
    return batch;
  }

  async function handleRetryFailedTickTickSyncs(): Promise<TickTickSyncBatchResult> {
    const batch = await retryFailedTickTickSyncs();
    await refresh();
    showToast(`재시도 · 성공 ${batch.synced} · 실패 ${batch.failed}`);
    return batch;
  }

  async function handleResolveIdle(
    action: IdleResolutionAction,
    options?: { idleDescription?: string; resumeOriginal?: boolean },
  ) {
    if (!idlePrompt) return;
    await resolveIdle({
      entryId: idlePrompt.entryId,
      action,
      idleStartedAt: idlePrompt.idleStartedAt,
      returnedAt: idlePrompt.returnedAt,
      idleDescription: options?.idleDescription ?? null,
      resumeOriginal: options?.resumeOriginal ?? true,
    });
    setIdlePrompt(null);
    await refresh();
  }

  async function handleExcludeProcess(processName: string) {
    if (!settings) return;
    if (matchesAnyProcess(settings.excludedProcesses, processName)) return;

    const nextExcluded = dedupeProcessList([...settings.excludedProcesses, processName]);
    const saved = await updateSettings({
      ...settings,
      excludedProcesses: nextExcluded,
    });
    hydrateSettingsDraft(saved);
    await refreshTimelineForDate(timelineDate, saved.timelineMinDurationMs);

    const label = cleanProcessLabel(processName);
    showToast(`${label} 수집 제외됨`, {
      actionLabel: "실행 취소",
      onAction: () => {
        void (async () => {
          const latest = await getSettings();
          const restored = await updateSettings({
            ...latest,
            excludedProcesses: latest.excludedProcesses.filter(
              (p) => !processNameMatches(p, processName),
            ),
          });
          hydrateSettingsDraft(restored);
          await refreshTimelineForDate(timelineDate, restored.timelineMinDurationMs);
          showToast(`${label} 제외 해제됨`);
        })();
      },
    });
  }

  async function handleSaveSettings(event: FormEvent) {
    event.preventDefault();
    if (!settingsDraft) return;
    const saved = await updateSettings({
      pollIntervalMs: Number.parseInt(settingsDraft.pollIntervalMs, 10) || 2_000,
      idleThresholdMs: Math.max(1, Number.parseFloat(settingsDraft.idleThresholdMin) || 5) * 60_000,
      sleepGapThresholdMs: Math.max(1, Number.parseInt(settingsDraft.sleepGapSec, 10) || 10) * 1_000,
      redactedProcesses: dedupeProcessList(settingsDraft.redactedProcesses),
      redactedTitleKeywords: parseCsvList(settingsDraft.redactedTitleKeywords),
      excludedProcesses: dedupeProcessList(settingsDraft.excludedProcesses),
      syncMode: settingsDraft.syncMode,
      fallbackProjectId: settingsDraft.fallbackProjectId.trim() || null,
      stopTimerOnQuit: settingsDraft.stopTimerOnQuit,
      timelineMinDurationMs:
        Math.max(0, Number.parseInt(settingsDraft.timelineMinDurationSec, 10) || 0) * 1_000,
      shortcutToggleTimer: settingsDraft.shortcutToggleTimer.trim() || null,
      shortcutQuickEntry: settingsDraft.shortcutQuickEntry.trim() || null,
      miniTimerAlwaysOnTop: settingsDraft.miniTimerAlwaysOnTop,
      autoSyncOnStop: settingsDraft.autoSyncOnStop,
      ticktickTimeZone: settingsDraft.ticktickTimeZone.trim() || null,
      ticktickOauthClientId: settingsDraft.ticktickOauthClientId.trim() || null,
      ticktickOauthRedirectPort: settingsDraft.ticktickOauthRedirectPort,
      theme: settingsDraft.theme,
    });
    const nextShortcuts = await getShortcutStatus();
    setShortcutStatus(nextShortcuts);
    hydrateSettingsDraft(saved);
    setSettingsSavedIndicator(true);
    window.setTimeout(() => setSettingsSavedIndicator(false), 2_500);
  }

  const runtimeLabel = status
    ? `v${__APP_VERSION__} · ${status.os}/${status.arch}${status.schemaVersion ? ` · db v${status.schemaVersion}` : ""}`
    : `v${__APP_VERSION__}`;

  return (
    <div className="flex h-full w-full overflow-hidden overscroll-none bg-app text-fg">
      <Sidebar
        activeTab={activeTab}
        theme={theme}
        onSelect={setActiveTab}
        onToggleTheme={() => void handleChangeTheme(theme === "dark" ? "light" : "dark")}
        onToggleMiniTimer={() => void handleToggleMiniTimer()}
        ticktickStatus={ticktickStatus}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        <TimerBar
          runningEntry={runningEntry}
          projects={projects}
          tasks={tasks}
          tags={tags}
          recentEntries={entries}
          inputRef={timerInputRef}
          onStart={handleStart}
          onStop={handleStop}
          onUpdateRunning={handleUpdateEntry}
          onCreateTag={handleCreateTag}
          onDeleteTag={handleDeleteTag}
          onToggleMiniTimer={handleToggleMiniTimer}
        />

        <main
          className={`min-h-0 flex-1 overflow-x-hidden overscroll-none ${
            activeTab === "timeline"
              ? "overflow-y-auto px-6 py-4 lg:overflow-hidden"
              : "overflow-y-auto px-6 py-6"
          }`}
        >
          {activeTab === "timer" && (
            <TimerListView
              entries={entries}
              projects={projects}
              tasks={tasks}
              tags={tags}
              ticktickConnected={ticktickStatus?.connected ?? false}
              defaultSyncMode={settings?.syncMode ?? "subtask"}
              onStartSimilar={handleStartSimilar}
              onCreateManual={async (input) => {
                await handleCreateEntry(input);
              }}
              onUpdateEntry={handleUpdateEntry}
              onDeleteEntry={handleDeleteEntry}
              onCreateTag={handleCreateTag}
              onDeleteTag={handleDeleteTag}
              onRequestTickTickSync={handleRequestTickTickSync}
              onProcessSyncQueue={async () => {
                await handleProcessTickTickQueue();
              }}
              onRetryFailedSyncs={async () => {
                await handleRetryFailedTickTickSyncs();
              }}
            />
          )}

          {activeTab === "timeline" && (
            <TimelineView
              selectedDate={timelineDate}
              onChangeDate={setTimelineDate}
              theme={theme}
              activityLogs={timelineLogs}
              timeEntries={timelineEntries}
              projects={projects}
              tasks={tasks}
              tags={tags}
              status={status}
              minDurationMs={settings?.timelineMinDurationMs ?? 0}
              excludedProcesses={settings?.excludedProcesses ?? []}
              defaultSyncMode={settings?.syncMode ?? "subtask"}
              onRefresh={handleRefreshTimeline}
              onEnsureFreshTasks={handleEnsureFreshTasks}
              onExcludeProcess={handleExcludeProcess}
              onCreateEntry={handleCreateEntry}
              onUpdateEntry={handleUpdateEntry}
              onDeleteEntry={handleDeleteEntry}
              onCreateTag={handleCreateTag}
              onDeleteTag={handleDeleteTag}
              onRequestTickTickSync={handleRequestTickTickSync}
            />
          )}

          {activeTab === "ticktick" && (
            <TickTickView
              status={ticktickStatus}
              projects={projects}
              tasks={tasks}
              onStartTaskTimer={handleStartTaskTimer}
              onSaveOAuthConfig={handleSaveOAuthConfig}
              onStartOAuthLogin={handleStartOAuthLogin}
              onCancelOAuthLogin={handleCancelOAuthLogin}
              onConnectPersonalToken={handleConnectPersonalToken}
              onDisconnect={handleDisconnectTickTick}
              onPullCache={handlePullTickTickCache}
              onProcessQueue={handleProcessTickTickQueue}
              onRetryFailed={handleRetryFailedTickTickSyncs}
            />
          )}

          {activeTab === "settings" && settingsDraft && settings && (
            <SettingsView
              draft={settingsDraft}
              savedSettings={settings}
              theme={theme}
              projects={projects}
              shortcutStatus={shortcutStatus}
              ticktickStatus={ticktickStatus}
              discoverableApps={discoverableApps}
              loadingDiscoverableApps={loadingDiscoverableApps}
              runtimeLabel={runtimeLabel}
              savedIndicator={settingsSavedIndicator}
              onChangeTheme={(nextTheme) => void handleChangeTheme(nextTheme)}
              onChangeDraft={setSettingsDraft}
              onSubmit={handleSaveSettings}
              onResetDraft={() => setSettingsDraft(buildSettingsDraft(settings))}
              onOpenTickTick={() => setActiveTab("ticktick")}
              onRefreshDiscoverableApps={() => void refreshDiscoverableApps()}
            />
          )}
        </main>
      </div>

      {idlePrompt && <IdleReturnModal prompt={idlePrompt} onResolve={handleResolveIdle} />}

      {toast && (
        <div className="shadow-popover fixed bottom-5 right-5 z-50 flex max-w-sm items-center gap-2.5 rounded-full border border-line bg-elevated/95 py-2 pl-4 pr-2.5 text-xs font-medium text-fg backdrop-blur-xl">
          <span>{toast.message}</span>
          {toast.actionLabel && toast.onAction && (
            <button
              type="button"
              onClick={() => {
                const fn = toast.onAction;
                setToast(null);
                fn?.();
              }}
              className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-600 transition-colors hover:bg-indigo-500/25 dark:bg-indigo-500/20 dark:text-indigo-300 dark:hover:bg-indigo-500/35 dark:hover:text-indigo-100"
            >
              {toast.actionLabel}
            </button>
          )}
          <button
            type="button"
            onClick={() => setToast(null)}
            className="rounded-full p-1 text-fg-muted transition-colors hover:bg-control hover:text-fg"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      )}
    </div>
  );
}
