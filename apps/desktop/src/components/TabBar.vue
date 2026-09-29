<template>
  <div class="tabbar">
    <div class="tabbar-list" ref="listRef" @wheel.prevent="onWheel">
      <div
        v-for="tab in pinnedTabs"
        :key="tab.id"
        class="tabbar-item is-pinned"
        :class="{ 'is-active': tab.id === activeId }"
        @click="$emit('select', tab.id)"
        @mousedown.middle.prevent="onMiddleClick(tab)"
        @contextmenu.prevent="onContextMenu($event, tab)"
      >
        <svg class="tabbar-item-pin" viewBox="0 0 16 16" aria-hidden="true">
          <g transform="rotate(45 8 8)">
            <rect x="5" y="1.5" width="6" height="6.5" rx="1.6" fill="currentColor" />
            <rect x="7.25" y="8" width="1.5" height="6" rx="0.75" fill="currentColor" />
          </g>
        </svg>
        <span class="tabbar-item-label">{{ tab.name }}</span>
        <span class="tabbar-item-close-placeholder" />
      </div>
      <span v-if="pinnedTabs.length && normalTabs.length" class="tabbar-group-divider" />
      <div
        v-for="tab in normalTabs"
        :key="tab.id"
        class="tabbar-item"
        :class="{ 'is-active': tab.id === activeId }"
        @click="$emit('select', tab.id)"
        @mousedown.middle.prevent="onMiddleClick(tab)"
        @contextmenu.prevent="onContextMenu($event, tab)"
      >
        <span class="tabbar-item-label">{{ tab.name }}</span>
        <span class="tabbar-item-close" @click.stop="$emit('close', tab.id)">&times;</span>
      </div>
      <slot name="actions" />
    </div>
  </div>

  <Teleport to="body">
    <div
      v-if="ctxMenu.visible"
      class="tabbar-context-menu"
      :style="{ left: ctxMenu.x + 'px', top: ctxMenu.y + 'px' }"
    >
      <button
        v-if="ctxMenu.tab && ctxMenu.tab.id !== homeId"
        class="tabbar-context-menu-item"
        @click="onCtxTogglePin"
      >
        {{ ctxMenu.tab.pinned ? "取消固定" : "固定标签页" }}
      </button>
      <button
        class="tabbar-context-menu-item"
        :class="{ 'is-disabled': ctxMenu.tab?.pinned }"
        @click="onCtxClose"
      >
        关闭
      </button>
      <button class="tabbar-context-menu-item" @click="onCtxCloseOthers">关闭其他</button>
      <button class="tabbar-context-menu-item" @click="onCtxCloseLeft">关闭左侧</button>
      <button class="tabbar-context-menu-item" @click="onCtxCloseRight">关闭右侧</button>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, reactive, ref, onMounted, onBeforeUnmount } from "vue";
import type { TabItem } from "../types/tabs";

const props = defineProps<{
  tabs: TabItem[];
  activeId: string;
  homeId: string;
}>();

const emit = defineEmits<{
  select: [id: string];
  close: [id: string];
  closeOthers: [id: string];
  closeLeft: [id: string];
  closeRight: [id: string];
  pin: [id: string];
  unpin: [id: string];
}>();

const listRef = ref<HTMLElement | null>(null);

const pinnedTabs = computed(() => props.tabs.filter((t) => t.pinned));
const normalTabs = computed(() => props.tabs.filter((t) => !t.pinned));

const ctxMenu = reactive({
  visible: false,
  x: 0,
  y: 0,
  tab: null as TabItem | null,
});

function onWheel(e: WheelEvent) {
  if (listRef.value) {
    listRef.value.scrollLeft += e.deltaY || e.deltaX;
  }
}

function onMiddleClick(tab: TabItem) {
  if (!tab.pinned) {
    emit("close", tab.id);
  }
}

function onContextMenu(e: MouseEvent, tab: TabItem) {
  ctxMenu.visible = true;
  ctxMenu.x = e.clientX;
  ctxMenu.y = e.clientY;
  ctxMenu.tab = tab;
}

function hideCtxMenu() {
  ctxMenu.visible = false;
  ctxMenu.tab = null;
}

function onCtxTogglePin() {
  const tab = ctxMenu.tab;
  if (tab) {
    if (tab.pinned) emit("unpin", tab.id);
    else emit("pin", tab.id);
  }
  hideCtxMenu();
}

function onCtxClose() {
  if (ctxMenu.tab && !ctxMenu.tab.pinned) {
    emit("close", ctxMenu.tab.id);
  }
  hideCtxMenu();
}

function onCtxCloseOthers() {
  if (ctxMenu.tab) emit("closeOthers", ctxMenu.tab.id);
  hideCtxMenu();
}

function onCtxCloseLeft() {
  if (ctxMenu.tab) emit("closeLeft", ctxMenu.tab.id);
  hideCtxMenu();
}

function onCtxCloseRight() {
  if (ctxMenu.tab) emit("closeRight", ctxMenu.tab.id);
  hideCtxMenu();
}

function onDocClick() {
  if (ctxMenu.visible) hideCtxMenu();
}

onMounted(() => {
  document.addEventListener("click", onDocClick);
});

onBeforeUnmount(() => {
  document.removeEventListener("click", onDocClick);
});
</script>
