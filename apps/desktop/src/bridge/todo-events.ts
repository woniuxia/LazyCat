import type { UnlistenFn } from "@tauri-apps/api/event";
import { APP_EVENTS } from "./events";

export type TodoChangeReason = "create" | "status" | "update" | "delete";

export interface TodoChangedPayload {
  reason: TodoChangeReason;
}

/**
 * 跨窗口通知主窗口任务数据已变化。
 *
 * 任务可能由 Spotlight、快速捕获等独立窗口写入；主窗口的任务页签会被 KeepAlive
 * 缓存，不会重新挂载。通知失败不影响已成功的写入，但必须留下诊断信息。
 */
export async function notifyTodoChanged(reason: TodoChangeReason): Promise<void> {
  try {
    const { emit } = await import("@tauri-apps/api/event");
    const payload: TodoChangedPayload = { reason };
    await emit(APP_EVENTS.TODO_CHANGED, payload);
  } catch (error) {
    console.warn("[Todo] 跨窗口变更通知发送失败:", error);
  }
}

export async function listenTodoChanged(
  handler: (payload: TodoChangedPayload) => void,
): Promise<UnlistenFn> {
  const { listen } = await import("@tauri-apps/api/event");
  return listen<TodoChangedPayload>(APP_EVENTS.TODO_CHANGED, (event) => handler(event.payload));
}
