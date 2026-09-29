import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  getSettingJson: vi.fn(),
  setSettingJson: vi.fn(),
}));

vi.mock("./useSettings", () => ({
  getSettingJson: mocks.getSettingJson,
  setSettingJson: mocks.setSettingJson,
}));

// useTabs 是模块级单例，每个用例重置模块注册表以获得独立初始状态
async function setup() {
  vi.resetModules();
  const { useTabs } = await import("./useTabs");
  return useTabs();
}

describe("useTabs 固定标签页", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.getSettingJson.mockReturnValue([]);
  });

  it("pinTab 将标签移到固定区末尾并持久化，激活标签不变", async () => {
    const tabs = await setup();
    tabs.openTab("todo", "任务清单");
    tabs.openTab("json", "JSON 工具");
    mocks.setSettingJson.mockClear();

    tabs.pinTab("json");

    expect(tabs.openTabs.value.map((t) => t.id)).toEqual(["home", "json", "todo"]);
    expect(tabs.activeTabId.value).toBe("json");
    expect(mocks.setSettingJson).toHaveBeenCalledWith("pinned_tabs", ["json"]);
  });

  it("pinTab 对已固定标签不重复处理", async () => {
    const tabs = await setup();
    tabs.pinTab("home");
    expect(mocks.setSettingJson).not.toHaveBeenCalled();
  });

  it("unpinTab 将标签放回普通区最前并持久化", async () => {
    const tabs = await setup();
    tabs.openTab("todo", "任务清单");
    tabs.openTab("json", "JSON 工具");
    tabs.pinTab("json");
    mocks.setSettingJson.mockClear();

    tabs.unpinTab("json");

    expect(tabs.openTabs.value.map((t) => t.id)).toEqual(["home", "json", "todo"]);
    expect(tabs.openTabs.value[1].pinned).toBe(false);
    expect(mocks.setSettingJson).toHaveBeenCalledWith("pinned_tabs", []);
  });

  it("首页不可取消固定", async () => {
    const tabs = await setup();

    tabs.unpinTab("home");

    expect(tabs.openTabs.value[0].id).toBe("home");
    expect(tabs.openTabs.value[0].pinned).toBe(true);
    expect(mocks.setSettingJson).not.toHaveBeenCalled();
  });

  it("固定标签不可关闭，批量关闭保留固定标签", async () => {
    const tabs = await setup();
    tabs.openTab("todo", "任务清单");
    tabs.openTab("json", "JSON 工具");
    tabs.pinTab("todo");

    tabs.closeTab("todo");
    expect(tabs.openTabs.value.map((t) => t.id)).toContain("todo");

    tabs.closeOthers("json");
    expect([...tabs.openTabs.value.map((t) => t.id)].sort()).toEqual(["home", "json", "todo"]);
  });

  it("restorePinnedTabs 按存储顺序恢复固定标签并过滤失效 id", async () => {
    mocks.getSettingJson.mockReturnValue(["json", "gone-tool", "home", 42]);
    const tabs = await setup();

    tabs.restorePinnedTabs((id) => (id === "json" ? "JSON 工具" : undefined));

    expect(tabs.openTabs.value.map((t) => t.id)).toEqual(["home", "json"]);
    expect(tabs.openTabs.value[1]).toMatchObject({ id: "json", name: "JSON 工具", pinned: true });
    expect(tabs.activeTabId.value).toBe("home");
  });

  it("restorePinnedTabs 对非数组存储值保持初始状态", async () => {
    mocks.getSettingJson.mockReturnValue({ broken: true });
    const tabs = await setup();

    tabs.restorePinnedTabs(() => "任意名称");

    expect(tabs.openTabs.value.map((t) => t.id)).toEqual(["home"]);
  });
});
