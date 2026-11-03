<template>
  <div class="nginx-upstreams">
    <div v-for="(group, groupIndex) in groups" :key="groupIndex" class="nginx-upstream">
      <div class="nginx-upstream__head">
        <span class="nginx-upstream__title">上游组 {{ groupIndex + 1 }}</span>
        <el-button
          v-if="groups.length > 1"
          link
          type="danger"
          size="small"
          @click="removeGroup(groupIndex)"
          >删除</el-button
        >
      </div>

      <div class="nginx-fields">
        <label class="nginx-field">
          <span class="setting-label">组名</span>
          <el-input
            :model-value="group.name"
            placeholder="backend"
            @update:model-value="updateGroup(groupIndex, { name: $event })"
          />
        </label>
        <label class="nginx-field">
          <span class="setting-label">负载策略</span>
          <el-select
            :model-value="group.method"
            @update:model-value="setMethod(groupIndex, $event)"
          >
            <el-option label="轮询（默认）" value="round_robin" />
            <el-option label="最少连接" value="least_conn" />
            <el-option label="IP 哈希" value="ip_hash" />
          </el-select>
        </label>
        <label class="nginx-field">
          <span class="setting-label">keepalive 连接数</span>
          <el-input-number
            :model-value="group.keepalive"
            :min="0"
            :max="1024"
            size="small"
            controls-position="right"
            style="width: 140px"
            @update:model-value="updateGroup(groupIndex, { keepalive: $event ?? 0 })"
          />
          <span class="setting-hint">0 表示不生成 keepalive。</span>
        </label>
      </div>

      <div class="nginx-nodes">
        <div
          v-for="(server, serverIndex) in group.servers"
          :key="serverIndex"
          class="nginx-node"
        >
          <el-input
            :model-value="server.address"
            placeholder="127.0.0.1:8080"
            @update:model-value="updateNode(groupIndex, serverIndex, { address: $event })"
          />
          <el-input-number
            :model-value="server.weight"
            :min="1"
            :max="1000"
            size="small"
            controls-position="right"
            style="width: 110px"
            @update:model-value="updateNode(groupIndex, serverIndex, { weight: $event ?? 1 })"
          />
          <el-button
            v-if="group.servers.length > 1"
            link
            type="danger"
            size="small"
            @click="removeNode(groupIndex, serverIndex)"
            >移除</el-button
          >
        </div>
        <el-button link type="primary" size="small" @click="addNode(groupIndex)"
          >添加节点</el-button
        >
      </div>
    </div>

    <el-button size="small" @click="addGroup">添加上游组</el-button>
  </div>
</template>

<script setup lang="ts">
import type {
  NginxLoadBalanceMethod,
  NginxUpstreamGroup,
  NginxUpstreamServer,
} from "../../types/nginx";
import { createUpstreamGroup, createUpstreamServer } from "../../utils/nginx";

const props = defineProps<{
  groups: NginxUpstreamGroup[];
}>();

const emit = defineEmits<{
  "update:groups": [groups: NginxUpstreamGroup[]];
}>();

const METHODS: NginxLoadBalanceMethod[] = ["round_robin", "least_conn", "ip_hash"];

function updateGroup(index: number, patch: Partial<NginxUpstreamGroup>) {
  emit(
    "update:groups",
    props.groups.map((group, current) => (current === index ? { ...group, ...patch } : group)),
  );
}

function setMethod(index: number, value: string | number | boolean) {
  if (typeof value === "string" && (METHODS as string[]).includes(value)) {
    updateGroup(index, { method: value as NginxLoadBalanceMethod });
  }
}

function updateNode(groupIndex: number, nodeIndex: number, patch: Partial<NginxUpstreamServer>) {
  emit(
    "update:groups",
    props.groups.map((group, currentGroup) =>
      currentGroup === groupIndex
        ? {
            ...group,
            servers: group.servers.map((server, currentServer) =>
              currentServer === nodeIndex ? { ...server, ...patch } : server,
            ),
          }
        : group,
    ),
  );
}

function addNode(groupIndex: number) {
  const group = props.groups[groupIndex];
  if (!group) return;
  updateGroup(groupIndex, {
    servers: [...group.servers, createUpstreamServer("127.0.0.1:8080")],
  });
}

function removeNode(groupIndex: number, nodeIndex: number) {
  const group = props.groups[groupIndex];
  if (!group) return;
  updateGroup(groupIndex, {
    servers: group.servers.filter((_, current) => current !== nodeIndex),
  });
}

function addGroup() {
  emit("update:groups", [...props.groups, createUpstreamGroup("backend")]);
}

function removeGroup(index: number) {
  emit(
    "update:groups",
    props.groups.filter((_, current) => current !== index),
  );
}
</script>

<style scoped>
.nginx-upstreams {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.nginx-upstream {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-md);
  background: var(--el-fill-color-lighter);
}

.nginx-upstream__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.nginx-upstream__title {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.nginx-fields {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.nginx-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.nginx-nodes {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.nginx-node {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 110px auto;
  gap: 8px;
  align-items: center;
}

.setting-label {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.setting-hint {
  margin: 0;
  font-size: 12px;
  line-height: 1.45;
  color: var(--el-text-color-secondary);
}

@media (max-width: 1000px) {
  .nginx-fields {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
