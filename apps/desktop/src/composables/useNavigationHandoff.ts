import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ref } from "vue";
import { APP_EVENTS } from "../bridge/events";
import type { PendingToolInput } from "../types/navigation-handoff";
import {
  resolveHotkeyNavigation,
  type HotkeyNavigationIntent,
  type ToolIdValidator,
} from "../utils/navigation-handoff";

const pendingToolInput = ref<PendingToolInput | null>(null);
const pendingTodoCreate = ref(false);

export interface NavigationHandoffHandlers {
  isRealToolId: ToolIdValidator;
  onHotkeyNavigate: (intent: HotkeyNavigationIntent) => void | Promise<void>;
}

let listenerGeneration = 0;
let listenerPromise: Promise<void> | null = null;
let activeUnlisteners: UnlistenFn[] = [];

function disposeListeners(unlisteners: UnlistenFn[]): void {
  for (const unlisten of unlisteners) unlisten();
}

function registerNavigationListeners(handlers: NavigationHandoffHandlers): Promise<UnlistenFn[]> {
  const registrations = [
    Promise.resolve().then(() =>
      listen<unknown>(APP_EVENTS.HOTKEY_NAVIGATE, ({ payload }) => {
        const intent = resolveHotkeyNavigation(payload, handlers.isRealToolId);
        if (intent) void handlers.onHotkeyNavigate(intent);
      }),
    ),
  ];

  return Promise.allSettled(registrations).then((results) =>
    results.flatMap((result) => (result.status === "fulfilled" ? [result.value] : [])),
  );
}

export function startNavigationHandoffListeners(
  handlers: NavigationHandoffHandlers,
): Promise<void> {
  if (activeUnlisteners.length > 0) return Promise.resolve();
  if (listenerPromise) return listenerPromise;

  const generation = ++listenerGeneration;
  const registration = registerNavigationListeners(handlers).then((unlisteners) => {
    if (generation !== listenerGeneration) {
      disposeListeners(unlisteners);
      return;
    }
    activeUnlisteners = unlisteners;
  });
  listenerPromise = registration;
  void registration.finally(() => {
    if (listenerPromise === registration) listenerPromise = null;
  });
  return registration;
}

export function stopNavigationHandoffListeners(): void {
  listenerGeneration += 1;
  listenerPromise = null;
  const unlisteners = activeUnlisteners;
  activeUnlisteners = [];
  disposeListeners(unlisteners);
}

export function useNavigationHandoff() {
  function setPendingToolInput(input: PendingToolInput): void {
    pendingToolInput.value = input;
  }

  function consumePendingToolInput(toolId: string): PendingToolInput | null {
    if (pendingToolInput.value?.toolId !== toolId) return null;
    const current = pendingToolInput.value;
    pendingToolInput.value = null;
    return current;
  }

  function requestTodoCreate(): void {
    pendingTodoCreate.value = true;
  }

  function reset(): void {
    pendingToolInput.value = null;
    pendingTodoCreate.value = false;
  }

  return {
    pendingToolInput,
    pendingTodoCreate,
    setPendingToolInput,
    consumePendingToolInput,
    requestTodoCreate,
    reset,
  };
}

export type { PendingToolInput } from "../types/navigation-handoff";
export type { HotkeyNavigationIntent } from "../utils/navigation-handoff";
