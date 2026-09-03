// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useFollowUpDueCount } from "../../composables/useFollowUpDueCount";
import { useNavigationHandoff } from "../../composables/useNavigationHandoff";
import { useTodoNavigation } from "../../composables/useTodoNavigation";

const child = vi.hoisted(() => ({ focus: vi.fn() }));
const openTab = vi.hoisted(() => vi.fn());

vi.mock("../../composables/useTabs", () => ({
  useTabs: () => ({ openTab }),
}));

vi.mock("./FollowUpPanel.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "FollowUpPanelStub",
      emits: ["createTodo", "dueCountChange"],
      setup(_, { emit, expose, slots }) {
        expose({ focus: child.focus });
        return () =>
          h("div", { class: "follow-up-stub" }, [
            slots["view-switch"]?.(),
            h(
              "button",
              {
                class: "create-todo-stub",
                onClick: () =>
                  emit("createTodo", {
                    id: 7,
                    title: "确认接口交付",
                    description: "等待联调",
                    expectedOutcome: "验收通过",
                    latestProgress: null,
                    links: [],
                  }),
              },
              "Create todo",
            ),
            h(
              "button",
              { class: "due-count-stub", onClick: () => emit("dueCountChange", 120) },
              "Update due count",
            ),
          ]);
      },
    }),
  };
});

import FollowUpToolPanel from "./FollowUpToolPanel.vue";

async function mountPanel() {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(FollowUpToolPanel);
  app.mount(root);
  await nextTick();
  return { app, root };
}

describe("FollowUpToolPanel", () => {
  beforeEach(() => {
    child.focus.mockReset();
    openTab.mockReset();
    useNavigationHandoff().reset();
    useTodoNavigation().consumeFollowUpFocus();
  });

  afterEach(() => {
    useFollowUpDueCount().dueCount.value = 0;
    document.body.innerHTML = "";
  });

  it("focuses the pending follow-up item after mount", async () => {
    useTodoNavigation().requestFollowUp(7, false);
    const { app } = await mountPanel();

    await vi.waitFor(() => expect(child.focus).toHaveBeenCalledWith(7, false));
    app.unmount();
  });

  it("applies follow-up focus requested while mounted", async () => {
    const { app } = await mountPanel();

    useTodoNavigation().requestFollowUp(3, true);
    await vi.waitFor(() => expect(child.focus).toHaveBeenCalledWith(3, true));
    app.unmount();
  });

  it("stores reported due counts in the shared badge ref", async () => {
    const { app, root } = await mountPanel();

    root.querySelector<HTMLButtonElement>(".due-count-stub")?.click();
    await nextTick();

    expect(useFollowUpDueCount().dueCount.value).toBe(120);
    expect(root.querySelector(".due-count")?.textContent?.trim()).toBe("99+");
    app.unmount();
  });

  it("hands a follow-up item to the todo draft and opens the todo page", async () => {
    const { app, root } = await mountPanel();

    root.querySelector<HTMLButtonElement>(".create-todo-stub")?.click();
    await nextTick();

    expect(useNavigationHandoff().consumePendingToolInput("todo")).toMatchObject({
      toolId: "todo",
      text: "确认接口交付",
      todoDraft: {
        title: "确认接口交付",
        description: "预期结果：验收通过\n\n等待联调",
      },
    });
    expect(openTab).toHaveBeenCalledWith("todo", "任务清单");
    app.unmount();
  });

  it("returns to the todo page from the sidebar control", async () => {
    const { app, root } = await mountPanel();

    const todoButton = Array.from(
      root.querySelectorAll<HTMLButtonElement>(".task-view-switch button"),
    ).find((button) => button.textContent?.includes("我的任务"));
    todoButton?.click();
    await nextTick();

    expect(openTab).toHaveBeenCalledWith("todo", "任务清单");
    app.unmount();
  });
});
