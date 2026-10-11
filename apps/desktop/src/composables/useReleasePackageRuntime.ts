import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { computed, reactive, toRefs } from "vue";
import { APP_EVENTS } from "../bridge/events";
import { invokeToolByChannel } from "../bridge/tauri";
import type {
  ReleasePackageEnvironmentKind,
  ReleasePackageLogEntry,
  ReleasePackageLogEvent,
  ReleasePackagePhase,
  ReleasePackageCancelResult,
  ReleasePackageRunStatus,
  ReleasePackageStatusEvent,
  ReleasePackageTarget,
  ReleasePackageTargetStatus,
  ReleasePackageCommandStatus,
  ReleasePackageUploadProgress,
  ReleasePackagePersistenceWarning,
  ReleasePackageRemoteLogEvent,
  ReleasePackageRemoteLogEventKind,
  ReleasePackageRemoteLogLine,
} from "../types/release-package";
import { acceptReleasePackageEvent, appendReleasePackageLog } from "../utils/releasePackage";

export const RELEASE_PACKAGE_REMOTE_LOG_BUFFER_LIMIT = 5_000;

export interface ReleasePackageRemoteLogState {
  sessionId: string;
  runId: string | null;
  kind: ReleasePackageRemoteLogEventKind;
  lines: ReleasePackageRemoteLogLine[];
  dropped: number;
  error: string;
}

export interface ReleasePackageRuntimeState {
  activeRunId: string | null;
  activeEnvironmentId: number | null;
  pendingEnvironmentId: number | null;
  status: ReleasePackageRunStatus;
  phase: ReleasePackagePhase | null;
  archivePath: string;
  error: string;
}

export interface ReleasePackageEnvironmentRuntime {
  runId: string | null;
  readonly projectId: number | null;
  readonly environment: ReleasePackageEnvironmentKind | null;
  status: ReleasePackageRunStatus;
  archivePath: string;
  error: string;
  targetStatus: Record<ReleasePackageTarget, ReleasePackageTargetStatus>;
  targetErrors: Partial<Record<ReleasePackageTarget, string>>;
  commandStatus: Record<ReleasePackageTarget, ReleasePackageCommandStatus>;
  commandErrors: Partial<Record<ReleasePackageTarget, string>>;
  cancelRequested: boolean;
  commandRetryToken: string;
  frontendLogs: ReleasePackageLogEntry[];
  backendLogs: ReleasePackageLogEntry[];
  uploadLogs: ReleasePackageLogEntry[];
  uploadProgress: ReleasePackageUploadProgress;
  retryToken: string;
  persistenceWarning: ReleasePackagePersistenceWarning | null;
  remoteLog: ReleasePackageRemoteLogState;
}

type MutableReleasePackageEnvironmentRuntime = {
  -readonly [Key in keyof ReleasePackageEnvironmentRuntime]: ReleasePackageEnvironmentRuntime[Key];
};

export function createReleasePackageRuntimeState(): ReleasePackageRuntimeState {
  return {
    activeRunId: null,
    activeEnvironmentId: null,
    pendingEnvironmentId: null,
    status: "idle",
    phase: null,
    archivePath: "",
    error: "",
  };
}

export function reduceReleasePackageStatus(
  state: ReleasePackageRuntimeState,
  event: ReleasePackageStatusEvent,
): void {
  if (event.persistenceWarning) return;
  if (!state.activeRunId && state.pendingEnvironmentId === event.environmentId) {
    state.activeRunId = event.runId;
    state.activeEnvironmentId = event.environmentId;
  }
  if (state.activeEnvironmentId !== event.environmentId) return;
  if (!acceptReleasePackageEvent(state.activeRunId, event)) return;
  state.activeEnvironmentId = event.environmentId;
  state.phase = event.phase;
  if (event.phase === "upload") {
    state.status = event.status;
    return;
  }
  if (event.phase !== "overall") return;
  state.status = event.status;
  state.archivePath = event.archivePath ?? "";
  state.error = event.error ?? "";
  if (event.status !== "running") state.pendingEnvironmentId = null;
}

const state = reactive(createReleasePackageRuntimeState());
const environmentRuntimes = reactive(new Map<number, MutableReleasePackageEnvironmentRuntime>());
const logs = computed(() => {
  if (state.activeEnvironmentId === null) return [];
  const runtime = environmentRuntimes.get(state.activeEnvironmentId);
  return runtime ? [...runtime.frontendLogs, ...runtime.backendLogs, ...runtime.uploadLogs] : [];
});
let listenerPromise: Promise<UnlistenFn[]> | null = null;

function createEnvironmentRuntime(
  targets: readonly ReleasePackageTarget[] = [],
): MutableReleasePackageEnvironmentRuntime {
  return {
    runId: null,
    projectId: null,
    environment: null,
    status: "idle",
    archivePath: "",
    error: "",
    targetStatus: {
      frontend: targets.includes("frontend") ? "pending" : "skipped",
      backend: targets.includes("backend") ? "pending" : "skipped",
    },
    targetErrors: {},
    frontendLogs: [],
    backendLogs: [],
    uploadLogs: [],
    uploadProgress: {
      uploadedBytes: 0,
      totalBytes: 0,
      currentPath: "",
    },
    commandStatus: {
      frontend: targets.includes("frontend") ? "pending" : "skipped",
      backend: targets.includes("backend") ? "pending" : "skipped",
    },
    commandErrors: {},
    cancelRequested: false,
    retryToken: "",
    commandRetryToken: "",
    persistenceWarning: null,
    remoteLog: createEmptyRemoteLogState(),
  };
}

function createEmptyRemoteLogState(): ReleasePackageRemoteLogState {
  return {
    sessionId: "",
    runId: null,
    kind: "stopped",
    lines: [],
    dropped: 0,
    error: "",
  };
}

function getMutableEnvironmentRuntime(
  environmentId: number,
): MutableReleasePackageEnvironmentRuntime {
  let runtime = environmentRuntimes.get(environmentId);
  if (!runtime) {
    environmentRuntimes.set(environmentId, createEnvironmentRuntime());
    runtime = environmentRuntimes.get(environmentId)!;
  }
  return runtime;
}

function getEnvironmentRuntime(environmentId: number): ReleasePackageEnvironmentRuntime {
  return getMutableEnvironmentRuntime(environmentId);
}

function applyEnvironmentStatus(event: ReleasePackageStatusEvent): void {
  const runtime = getMutableEnvironmentRuntime(event.environmentId);
  runtime.runId = event.runId;
  runtime.projectId = event.projectId;
  runtime.environment = event.environment;
  if (event.persistenceWarning) {
    runtime.persistenceWarning = event.persistenceWarning;
    return;
  }
  if (event.phase === "frontend" || event.phase === "backend") {
    if (
      event.status !== "partially_succeeded" &&
      event.status !== "prechecking" &&
      event.status !== "uploading" &&
      event.status !== "package_succeeded_upload_failed" &&
      event.status !== "upload_succeeded_command_failed" &&
      event.status !== "deployed_health_check_failed"
    ) {
      runtime.targetStatus[event.phase] = event.status;
    }
    if (event.error) runtime.targetErrors[event.phase] = event.error;
    return;
  }
  if (event.phase === "upload") {
    if (event.commandTarget && event.commandStatus) {
      runtime.commandStatus[event.commandTarget] = event.commandStatus;
      if (event.error) runtime.commandErrors[event.commandTarget] = event.error;
      return;
    }
    runtime.status = event.status;
    runtime.uploadProgress = {
      uploadedBytes: event.uploadedBytes ?? runtime.uploadProgress.uploadedBytes,
      totalBytes: event.totalBytes ?? runtime.uploadProgress.totalBytes,
      currentPath: event.currentPath ?? runtime.uploadProgress.currentPath,
    };
    return;
  }
  runtime.status = event.status;
  runtime.archivePath = event.archivePath ?? "";
  runtime.error = event.error ?? "";
  runtime.cancelRequested = false;
  runtime.retryToken = event.retryToken ?? "";
  runtime.commandRetryToken = event.commandRetryToken ?? "";
}

function acceptPendingEvent(runId: string, environmentId: number): boolean {
  if (!state.activeRunId && state.pendingEnvironmentId === environmentId) {
    state.activeRunId = runId;
    getMutableEnvironmentRuntime(environmentId).runId = runId;
  }
  return (
    state.activeEnvironmentId !== null &&
    state.activeEnvironmentId === environmentId &&
    acceptReleasePackageEvent(state.activeRunId, { runId })
  );
}

function appendRemoteLogLine(
  current: ReleasePackageRemoteLogLine[],
  entry: { index?: number; stream?: "stdout" | "stderr"; line?: string },
): ReleasePackageRemoteLogLine[] {
  if (entry.line === undefined || !entry.stream) return current;
  const line: ReleasePackageRemoteLogLine = {
    index: entry.index ?? current.length,
    stream: entry.stream,
    line: entry.line,
  };
  const next = [...current, line];
  return next.length > RELEASE_PACKAGE_REMOTE_LOG_BUFFER_LIMIT
    ? next.slice(next.length - RELEASE_PACKAGE_REMOTE_LOG_BUFFER_LIMIT)
    : next;
}

function applyRemoteLogEvent(
  event: ReleasePackageRemoteLogEvent,
  runtime: MutableReleasePackageEnvironmentRuntime,
): void {
  const state = runtime.remoteLog;
  if (event.sessionId !== state.sessionId && state.sessionId !== "") {
    // 新会话（重试重绑/手动新会话）重新绑定缓冲；旧会话缓冲不再接收。
    if (event.runId !== state.runId || event.kind === "started") {
      state.sessionId = event.sessionId;
      state.runId = event.runId ?? state.runId;
      state.kind = event.kind === "started" ? "started" : state.kind;
      if (event.kind === "started") {
        state.lines = [];
        state.dropped = 0;
        state.error = "";
      }
    }
  }
  if (event.kind === "started") {
    state.sessionId = event.sessionId;
    state.runId = event.runId ?? null;
    state.kind = "started";
    state.lines = [];
    state.dropped = 0;
    state.error = "";
    return;
  }
  if (event.kind === "line") {
    state.kind = "started";
    state.lines = appendRemoteLogLine(state.lines, event);
    return;
  }
  if (event.kind === "dropped") {
    state.dropped = event.dropped ?? state.dropped;
    state.kind = "started";
    return;
  }
  if (event.kind === "error") {
    state.kind = "error";
    state.error = event.error ?? "";
    return;
  }
  if (event.kind === "stopped") {
    state.kind = "stopped";
    return;
  }
}

function ensureListeners(): Promise<void> {
  if (!listenerPromise) {
    listenerPromise = Promise.all([
      listen<ReleasePackageLogEvent>(APP_EVENTS.RELEASE_PACKAGE_LOG, ({ payload }) => {
        if (!acceptPendingEvent(payload.runId, payload.environmentId)) return;
        state.activeEnvironmentId = payload.environmentId;
        if (payload.phase === "overall") return;
        const runtime = getMutableEnvironmentRuntime(payload.environmentId);
        runtime.projectId = payload.projectId;
        runtime.environment = payload.environment;
        const key =
          payload.phase === "frontend"
            ? "frontendLogs"
            : payload.phase === "backend"
              ? "backendLogs"
              : "uploadLogs";
        runtime[key] = appendReleasePackageLog(runtime[key], payload, 1_000);
      }),
      listen<ReleasePackageStatusEvent>(APP_EVENTS.RELEASE_PACKAGE_STATUS, ({ payload }) => {
        if (!acceptPendingEvent(payload.runId, payload.environmentId)) return;
        applyEnvironmentStatus(payload);
        reduceReleasePackageStatus(state, payload);
      }),
      listen<ReleasePackageRemoteLogEvent>(
        APP_EVENTS.RELEASE_PACKAGE_REMOTE_LOG,
        ({ payload }) => {
          const runtime = getMutableEnvironmentRuntime(payload.environmentId);
          applyRemoteLogEvent(payload, runtime);
        },
      ),
    ]);
  }
  return listenerPromise.then(() => undefined);
}

function beginStart(
  environmentId: number,
  targets: readonly ReleasePackageTarget[] = ["frontend", "backend"],
): void {
  Object.assign(state, createReleasePackageRuntimeState(), {
    activeEnvironmentId: environmentId,
    pendingEnvironmentId: environmentId,
    status: "running",
  });
  environmentRuntimes.set(environmentId, createEnvironmentRuntime(targets));
  getMutableEnvironmentRuntime(environmentId).status = "running";
}

function bindStartedRun(runId: string, environmentId: number): void {
  state.activeRunId = runId;
  state.activeEnvironmentId = environmentId;
  state.pendingEnvironmentId = environmentId;
  getMutableEnvironmentRuntime(environmentId).runId = runId;
}

function abortStart(message: string): void {
  const environmentId = state.pendingEnvironmentId ?? state.activeEnvironmentId;
  if (environmentId !== null) {
    const runtime = getMutableEnvironmentRuntime(environmentId);
    runtime.status = "failed";
    runtime.error = message;
  }
  state.activeRunId = null;
  state.activeEnvironmentId = null;
  state.pendingEnvironmentId = null;
  state.status = "failed";
  state.phase = null;
  state.error = message;
}

async function cancel(): Promise<boolean> {
  const runId = state.activeRunId;
  const environmentId = state.activeEnvironmentId;
  if (
    !runId ||
    environmentId === null ||
    (state.status !== "running" && state.status !== "uploading")
  ) {
    return false;
  }

  const runtime = getMutableEnvironmentRuntime(environmentId);
  if (runtime.cancelRequested) return true;
  runtime.cancelRequested = true;
  try {
    const result = (await invokeToolByChannel("tool:release-package:cancel", {
      runId,
    })) as ReleasePackageCancelResult;
    if (!result.cancelRequested) runtime.cancelRequested = false;
    return result.cancelRequested;
  } catch (error) {
    runtime.cancelRequested = false;
    throw error;
  }
}

async function fetchRemoteLogBuffer(sessionId: string): Promise<void> {
  const result = (await invokeToolByChannel("tool:release-package:log-view-buffer", {
    sessionId,
  })) as {
    lines: ReleasePackageRemoteLogLine[];
    dropped: number;
    nextIndex: number;
  };
  const holder = findRemoteLogHolder(sessionId);
  if (!holder) return;
  holder.remoteLog.lines = result.lines;
  holder.remoteLog.dropped = result.dropped;
}

function findRemoteLogHolder(
  sessionId: string,
): MutableReleasePackageEnvironmentRuntime | null {
  for (const runtime of environmentRuntimes.values()) {
    if (runtime.remoteLog.sessionId === sessionId) return runtime;
  }
  return null;
}

async function touchRemoteLogSession(sessionId: string): Promise<void> {
  await invokeToolByChannel("tool:release-package:log-view-touch", { sessionId });
}

async function cancelRemoteLogSession(sessionId: string): Promise<void> {
  await invokeToolByChannel("tool:release-package:log-view-cancel", { sessionId });
  const active = state.activeEnvironmentId;
  if (active !== null) {
    const runtime = getMutableEnvironmentRuntime(active);
    if (runtime.remoteLog.sessionId === sessionId) {
      runtime.remoteLog.kind = "stopped";
    }
  }
}

function reset(): void {
  Object.assign(state, createReleasePackageRuntimeState());
  environmentRuntimes.clear();
}

export function useReleasePackageRuntime() {
  return {
    ...toRefs(state),
    logs,
    isRunning: computed(() => state.status === "running" || state.status === "uploading"),
    ensureListeners,
    beginStart,
    bindStartedRun,
    abortStart,
    cancel,
    getEnvironmentRuntime,
    fetchRemoteLogBuffer,
    touchRemoteLogSession,
    cancelRemoteLogSession,
    reset,
  };
}
