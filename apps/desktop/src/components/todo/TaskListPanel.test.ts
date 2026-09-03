// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useFollowUpDueCount } from "../../composables/useFollowUpDueCount";

const openTab = vi.hoisted(() => vi.fn());

vi.mock("../../composables/useTabs", () => ({
  useTabs: () => ({ openTab }),
}));

vi.mock("./TodoPanel.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "TodoPanelStub",
      setup(_, { slots }) {
        return () => h("div", { class: "todo-stub" }, [slots["view-switch"]?.(), "Todo view"]);
      },
    }),
  };
});

import TaskListPanel from "./TaskListPanel.vue";

function mountPanel() {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(TaskListPanel);
  app.mount(root);
  return { app, root };
}

describe("TaskListPanel", () => {
  afterEach(() => {
    useFollowUpDueCount().dueCount.value = 0;
    document.body.innerHTML = "";
  });

  it("renders the todo view with the sidebar view switch", () => {
    const { app, root } = mountPanel();

    expect(root.querySelector(".task-view-switch")?.textContent).toContain("我的任务");
    expect(root.querySelector(".task-view-switch")?.textContent).toContain("关注事项");
    expect(root.querySelector(".todo-stub")).not.toBeNull();
    app.unmount();
  });

  it("opens the follow-up page from the sidebar control", async () => {
    const { app, root } = mountPanel();

    const followUpButton = Array.from(
      root.querySelectorAll<HTMLButtonElement>(".task-view-switch button"),
    ).find((button) => button.textContent?.includes("关注事项"));
    followUpButton?.click();
    await nextTick();

    expect(openTab).toHaveBeenCalledWith("follow-up", "关注事项");
    app.unmount();
  });

  it("caps the shared due badge in the sidebar control", async () => {
    const { dueCount } = useFollowUpDueCount();
    const { app, root } = mountPanel();

    expect(root.querySelector(".due-count")?.classList.contains("is-empty")).toBe(true);
    dueCount.value = 120;
    await nextTick();

    expect(root.querySelector(".due-count")?.textContent?.trim()).toBe("99+");
    app.unmount();
  });
});
