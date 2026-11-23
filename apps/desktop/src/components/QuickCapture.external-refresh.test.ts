// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";

const emitMock = vi.hoisted(() => vi.fn(async () => undefined));
const invokeMock = vi.hoisted(() => vi.fn(async () => ({ ok: true })));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => undefined),
  emit: emitMock,
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: vi.fn(async () => undefined) }),
}));

vi.mock("../bridge/tauri", () => ({
  invokeToolByChannel: invokeMock,
}));

import QuickCapture from "./QuickCapture.vue";

async function flush() {
  for (let i = 0; i < 6; i += 1) {
    await Promise.resolve();
    await nextTick();
  }
}

afterEach(() => {
  document.body.innerHTML = "";
  emitMock.mockClear();
  invokeMock.mockClear();
});

describe("QuickCapture 跨窗口任务变更", () => {
  it("创建任务后通知主窗口刷新任务清单", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const app = createApp(QuickCapture);
    app.mount(root);
    await flush();

    const input = root.querySelector("input");
    expect(input).not.toBeNull();
    input!.value = "快速捕获的新任务";
    input!.dispatchEvent(new Event("input"));
    await nextTick();

    input!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();

    expect(invokeMock).toHaveBeenCalledWith("tool:todo:item-create", {
      title: "快速捕获的新任务",
      reminderPresets: ["none"],
    });
    await vi.waitFor(() => {
      expect(emitMock).toHaveBeenCalledWith("todo-changed", { reason: "create" });
    });
    app.unmount();
  });
});
