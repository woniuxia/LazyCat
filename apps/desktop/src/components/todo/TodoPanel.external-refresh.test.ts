// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";

type MockListener = (event: { payload: unknown }) => void;

const state = vi.hoisted(() => ({
  items: [
    {
      id: 1,
      rootId: 1,
      kind: "one_off",
      pinned: false,
      title: "已有任务",
      typeId: null,
      priority: "P2",
      description: "",
      status: "pending",
      eventAt: null,
      reminderPresets: ["none"],
      snoozeUntil: null,
      lastNotifiedAt: null,
      displayAt: null,
      assignees: [],
      links: [],
      isOverdue: false,
      recurrence: null,
      completedAt: null,
      createdAt: "2026-08-19T00:00:00Z",
      updatedAt: "2026-08-19T00:00:00Z",
    },
  ] as Array<Record<string, unknown>>,
  listeners: new Map<string, Set<MockListener>>(),
}));

vi.mock("../../bridge/tauri", () => ({
  invokeToolByChannel: vi.fn(async (channel: string, payload?: Record<string, unknown>) => {
    if (channel === "tool:todo:item-list") return { items: state.items };
    if (channel === "tool:todo:type-list") return { items: [] };
    if (channel === "tool:todo:assignee-list") return { items: [] };
    if (channel === "tool:action-center:definition-list") return { definitions: [] };
    if (channel === "tool:todo:item-create") {
      const id = state.items.length + 1;
      state.items.push({
        id,
        rootId: id,
        kind: "one_off",
        pinned: false,
        title: String(payload?.title ?? ""),
        typeId: null,
        priority: "P2",
        description: "",
        status: "pending",
        eventAt: null,
        reminderPresets: ["none"],
        snoozeUntil: null,
        lastNotifiedAt: null,
        displayAt: null,
        assignees: [],
        links: [],
        isOverdue: false,
        recurrence: null,
        completedAt: null,
        createdAt: "2026-08-19T00:00:00Z",
        updatedAt: "2026-08-19T00:00:00Z",
      });
      return { id };
    }
    return {};
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: MockListener) => {
    const handlers = state.listeners.get(name) ?? new Set<MockListener>();
    handlers.add(handler);
    state.listeners.set(name, handlers);
    return () => handlers.delete(handler);
  }),
  emit: vi.fn(async (name: string, payload: unknown) => {
    for (const handler of state.listeners.get(name) ?? []) handler({ payload });
  }),
}));

vi.mock("./TodoBasicsDialog.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent({ render: () => h("div") }) };
});

import TodoPanel from "./TodoPanel.vue";
import { createTodoDraft } from "../../spotlight/providers/todo";

async function flush() {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
    await nextTick();
  }
}

function mountPanel() {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(TodoPanel);
  app.config.warnHandler = () => undefined;
  app.mount(root);
  return { app, root };
}

afterEach(() => {
  document.body.innerHTML = "";
  state.listeners.clear();
});

describe("TodoPanel 跨窗口任务变更", () => {
  it("Spotlight 新建任务后任务清单立即显示新任务", async () => {
    const { app, root } = mountPanel();
    await flush();
    expect(root.textContent).toContain("已有任务");
    expect(root.textContent).not.toContain("来自 Spotlight 的新任务");

    const result = await createTodoDraft("来自 Spotlight 的新任务");
    expect(result.errorMessage).toBeUndefined();
    await flush();

    expect(root.textContent).toContain("来自 Spotlight 的新任务");
    app.unmount();
  });
});
