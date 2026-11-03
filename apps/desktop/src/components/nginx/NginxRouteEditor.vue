<template>
  <div class="nginx-routes">
    <div v-for="(route, index) in visibleRoutes" :key="index" class="nginx-route">
      <div class="nginx-route__head">
        <span class="nginx-route__title">路由 {{ index + 1 }}</span>
        <el-button
          v-if="mode === 'list' && routes.length > 1"
          link
          type="danger"
          size="small"
          @click="removeRoute(index)"
          >删除</el-button
        >
      </div>

      <div class="nginx-fields">
        <label class="nginx-field">
          <span class="setting-label">匹配前缀</span>
          <el-input
            :model-value="route.prefix"
            placeholder="/api/"
            @update:model-value="updateRoute(index, { prefix: $event })"
          />
          <span class="setting-hint">自动补全开头和结尾的斜杠。</span>
        </label>
        <label class="nginx-field">
          <span class="setting-label">上游</span>
          <el-input
            :model-value="route.upstream"
            placeholder="http://127.0.0.1:8080 或上游组名"
            @update:model-value="updateRoute(index, { upstream: $event })"
          />
          <span class="setting-hint">填 http(s) 地址，或下方已定义的上游组名。</span>
        </label>
      </div>

      <div class="nginx-route__switches">
        <el-switch
          :model-value="route.stripPrefix"
          active-text="剥离前缀"
          @update:model-value="updateRoute(index, { stripPrefix: $event === true })"
        />
        <el-switch
          :model-value="route.cors"
          active-text="CORS"
          @update:model-value="updateRoute(index, { cors: $event === true })"
        />
        <el-switch
          :model-value="route.bodyBuffering"
          active-text="请求体缓冲"
          @update:model-value="updateRoute(index, { bodyBuffering: $event === true })"
        />
        <span class="nginx-inline">
          <span class="setting-label">超时（秒）</span>
          <el-input-number
            :model-value="route.timeoutSeconds"
            :min="1"
            :max="86400"
            size="small"
            controls-position="right"
            style="width: 120px"
            @update:model-value="updateRoute(index, { timeoutSeconds: $event ?? 1 })"
          />
        </span>
      </div>

      <label v-if="route.cors" class="nginx-field">
        <span class="setting-label">允许来源（Access-Control-Allow-Origin）</span>
        <el-input
          :model-value="route.corsOrigins"
          placeholder="* 或 https://app.example.com"
          @update:model-value="updateRoute(index, { corsOrigins: $event })"
        />
        <span class="setting-hint">填 * 时不要同时携带凭证；本工具不生成 Allow-Credentials。</span>
      </label>

      <p class="setting-hint">
        可用上游组：{{ groupNames.length ? groupNames.join("、") : "无（当前类型不生成上游组）" }}
      </p>
    </div>

    <el-button v-if="mode === 'list' || !visibleRoutes.length" size="small" @click="addRoute"
      >添加路由</el-button
    >
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import type { NginxRoute } from "../../types/nginx";
import { createRoute } from "../../utils/nginx";

const props = defineProps<{
  routes: NginxRoute[];
  mode: "single" | "list";
  groupNames: string[];
}>();

const emit = defineEmits<{
  "update:routes": [routes: NginxRoute[]];
}>();

const visibleRoutes = computed(() =>
  props.mode === "single" ? props.routes.slice(0, 1) : props.routes,
);

function updateRoute(index: number, patch: Partial<NginxRoute>) {
  emit(
    "update:routes",
    props.routes.map((route, current) => (current === index ? { ...route, ...patch } : route)),
  );
}

function addRoute() {
  emit("update:routes", [...props.routes, createRoute("/", "http://127.0.0.1:8080")]);
}

function removeRoute(index: number) {
  emit(
    "update:routes",
    props.routes.filter((_, current) => current !== index),
  );
}
</script>

<style scoped>
.nginx-routes {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.nginx-route {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-md);
  background: var(--el-fill-color-lighter);
}

.nginx-route__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.nginx-route__title {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.nginx-fields {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.nginx-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.nginx-route__switches {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 14px;
}

.nginx-inline {
  display: inline-flex;
  align-items: center;
  gap: 6px;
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
