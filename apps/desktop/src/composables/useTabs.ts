import { ref, type Ref } from "vue";
import type { TabItem } from "../types/tabs";
import { getSettingJson, setSettingJson } from "./useSettings";

const PINNED_TABS_SETTING_KEY = "pinned_tabs";

const HOME_TAB: TabItem = { id: "home", name: "首页", pinned: true };

const openTabs: Ref<TabItem[]> = ref([{ ...HOME_TAB }]);
const activeTabId = ref("home");

// 固定区与普通区的分界：固定标签连续排在最前（首页之后），其后是普通标签
function moveToGroupBoundary(tab: TabItem): void {
  const idx = openTabs.value.indexOf(tab);
  if (idx >= 0) openTabs.value.splice(idx, 1);
  let insertAt = 0;
  while (insertAt < openTabs.value.length && openTabs.value[insertAt].pinned) {
    insertAt += 1;
  }
  openTabs.value.splice(insertAt, 0, tab);
}

function persistPinnedTabs(): void {
  // 首页是系统固定标签，不参与持久化；写盘失败仅影响下次启动恢复，本次内存状态已生效
  setSettingJson(
    PINNED_TABS_SETTING_KEY,
    openTabs.value
      .filter((t) => t.pinned && t.id !== HOME_TAB.id)
      .map((t) => t.id),
  );
}

export function useTabs() {
  function openTab(id: string, name: string) {
    const existing = openTabs.value.find((t) => t.id === id);
    if (existing) {
      activeTabId.value = id;
      return;
    }
    openTabs.value.push({ id, name, pinned: false });
    activeTabId.value = id;
  }

  function closeTab(id: string) {
    const tab = openTabs.value.find((t) => t.id === id);
    if (!tab || tab.pinned) return;

    const idx = openTabs.value.findIndex((t) => t.id === id);
    openTabs.value.splice(idx, 1);

    if (activeTabId.value === id) {
      // Switch to right neighbor > left neighbor > home
      const next = openTabs.value[idx] ?? openTabs.value[idx - 1] ?? openTabs.value[0];
      activeTabId.value = next.id;
    }
  }

  function closeOthers(keepId: string) {
    openTabs.value = openTabs.value.filter((t) => t.pinned || t.id === keepId);
    if (!openTabs.value.find((t) => t.id === activeTabId.value)) {
      activeTabId.value = keepId;
    }
  }

  function closeToLeft(targetId: string) {
    const idx = openTabs.value.findIndex((t) => t.id === targetId);
    if (idx <= 0) return;
    const removed = openTabs.value
      .slice(0, idx)
      .filter((t) => !t.pinned)
      .map((t) => t.id);
    openTabs.value = openTabs.value.filter((t) => !removed.includes(t.id));
    if (!openTabs.value.find((t) => t.id === activeTabId.value)) {
      activeTabId.value = targetId;
    }
  }

  function closeToRight(targetId: string) {
    const idx = openTabs.value.findIndex((t) => t.id === targetId);
    if (idx < 0 || idx >= openTabs.value.length - 1) return;
    const removed = openTabs.value
      .slice(idx + 1)
      .filter((t) => !t.pinned)
      .map((t) => t.id);
    openTabs.value = openTabs.value.filter((t) => !removed.includes(t.id));
    if (!openTabs.value.find((t) => t.id === activeTabId.value)) {
      activeTabId.value = targetId;
    }
  }

  function pinTab(id: string) {
    const tab = openTabs.value.find((t) => t.id === id);
    if (!tab || tab.pinned) return;
    tab.pinned = true;
    moveToGroupBoundary(tab);
    persistPinnedTabs();
  }

  function unpinTab(id: string) {
    const tab = openTabs.value.find((t) => t.id === id);
    if (!tab || !tab.pinned || tab.id === HOME_TAB.id) return;
    tab.pinned = false;
    moveToGroupBoundary(tab);
    persistPinnedTabs();
  }

  function restorePinnedTabs(resolveTabName: (id: string) => string | undefined): void {
    const ids = getSettingJson<string[]>(PINNED_TABS_SETTING_KEY, []);
    if (!Array.isArray(ids)) return;
    for (const id of ids) {
      if (typeof id !== "string" || id === HOME_TAB.id) continue;
      if (openTabs.value.some((t) => t.id === id)) continue;
      const name = resolveTabName(id);
      if (name === undefined) continue;
      openTabs.value.push({ id, name, pinned: true });
    }
  }

  return {
    openTabs,
    activeTabId,
    openTab,
    closeTab,
    closeOthers,
    closeToLeft,
    closeToRight,
    pinTab,
    unpinTab,
    restorePinnedTabs,
  };
}
