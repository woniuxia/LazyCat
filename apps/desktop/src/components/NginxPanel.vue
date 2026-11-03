<template>
  <div class="nginx-panel">
    <section class="nginx-heading" aria-labelledby="nginx-title">
      <div>
        <div class="nginx-kicker">反向代理</div>
        <h2 id="nginx-title">Nginx 助手</h2>
        <p>选择反代形态、填写域名与路由，右侧实时生成可粘贴的 conf.d 片段。</p>
      </div>
      <el-tag type="info" effect="plain">离线生成</el-tag>
    </section>

    <section class="nginx-type" aria-label="反代类型">
      <div class="nginx-type__row">
        <el-radio-group
          :model-value="model.type"
          size="small"
          aria-label="反代类型"
          @update:model-value="onTypeChange"
        >
          <el-radio-button
            v-for="option in PROXY_TYPE_OPTIONS"
            :key="option.value"
            :value="option.value"
            >{{ option.label }}</el-radio-button
          >
        </el-radio-group>
        <el-button size="small" @click="resetModel">重置为当前类型默认值</el-button>
      </div>
      <p class="nginx-type__desc">{{ typeConfig.description }}</p>
    </section>

    <div class="nginx-layout">
      <div class="nginx-form">
        <section class="nginx-block">
          <h3 class="nginx-block__title">服务器</h3>
          <div class="nginx-fields">
            <label class="nginx-field">
              <span class="setting-label">服务域名（server_name）</span>
              <el-input v-model="model.serverName" placeholder="例如 api.example.com" />
              <span class="setting-hint">支持空格分隔的多个域名别名。</span>
            </label>
            <label class="nginx-field">
              <span class="setting-label">监听端口（listen）</span>
              <el-input-number
                v-model="model.listen"
                :min="1"
                :max="65535"
                controls-position="right"
                style="width: 160px"
              />
              <span class="setting-hint">HTTP 常用 80；是否配置 TLS 由你的终结层负责。</span>
            </label>
          </div>
          <p v-if="hidden.staticRoot" class="nginx-note">
            当前类型不生成静态目录配置，已填写的 {{ hidden.staticRoot }} 不参与生成。
          </p>
        </section>

        <section v-if="staticVisible" class="nginx-block">
          <h3 class="nginx-block__title">静态站点</h3>
          <div class="nginx-fields">
            <label class="nginx-field">
              <span class="setting-label">站点根目录（root）</span>
              <el-input v-model="model.root" placeholder="例如 /var/www/app/dist" />
            </label>
            <label class="nginx-field">
              <span class="setting-label">首页文件（index）</span>
              <el-input v-model="model.index" placeholder="index.html" />
            </label>
          </div>
          <div class="nginx-inline-row">
            <el-switch v-model="model.spaFallback" active-text="SPA 回退到 /index.html" />
            <el-switch v-model="model.staticCache" active-text="静态资源长缓存" />
          </div>
          <p class="setting-hint">
            长缓存只匹配 /assets/、/static/、/fonts/、/img/ 下的资源，避免抢走 API 路由。
          </p>
        </section>

        <section v-if="routesVisible" class="nginx-block">
          <h3 class="nginx-block__title">路由</h3>
          <NginxRouteEditor
            :routes="model.routes"
            :mode="typeConfig.routeEditor"
            :group-names="groupNames"
            @update:routes="model.routes = $event"
          />
          <p v-if="hiddenRouteNote" class="nginx-note">{{ hiddenRouteNote }}</p>
        </section>

        <section v-if="upstreamsVisible" class="nginx-block">
          <h3 class="nginx-block__title">上游组</h3>
          <NginxUpstreamEditor
            :groups="model.upstreams"
            @update:groups="model.upstreams = $event"
          />
          <p v-if="hiddenUpstreamNote" class="nginx-note">{{ hiddenUpstreamNote }}</p>
        </section>

        <section class="nginx-block">
          <h3 class="nginx-block__title">高级</h3>
          <div class="nginx-fields">
            <label class="nginx-field">
              <span class="setting-label">请求体大小（client_max_body_size）</span>
              <el-input v-model="model.clientMaxBodySize" placeholder="20m" />
              <span class="setting-hint">大文件上传时调大，例如 100m。</span>
            </label>
            <div class="nginx-field">
              <span class="setting-label">GZIP 压缩</span>
              <el-switch v-model="model.gzip" />
              <span class="setting-hint">开启后会补齐 svg、wasm 与字体类型。</span>
            </div>
          </div>

          <el-divider content-position="left">日志</el-divider>
          <div class="nginx-fields">
            <div class="nginx-field">
              <span class="setting-label">访问日志</span>
              <div class="nginx-log-row">
                <el-switch v-model="model.accessLog.enabled" />
                <el-select
                  v-model="model.accessLog.format"
                  :disabled="!model.accessLog.enabled"
                  style="width: 120px"
                >
                  <el-option label="main" value="main" />
                  <el-option label="combined" value="combined" />
                  <el-option label="json" value="json" />
                </el-select>
                <el-input
                  v-model="model.accessLog.path"
                  :disabled="!model.accessLog.enabled"
                  placeholder="/var/log/nginx/access.log"
                />
              </div>
            </div>
            <div class="nginx-field">
              <span class="setting-label">错误日志</span>
              <div class="nginx-log-row">
                <el-switch v-model="model.errorLog.enabled" />
                <el-select
                  v-model="model.errorLog.level"
                  :disabled="!model.errorLog.enabled"
                  style="width: 120px"
                >
                  <el-option
                    v-for="level in ERROR_LOG_LEVELS"
                    :key="level"
                    :label="level"
                    :value="level"
                  />
                </el-select>
                <el-input
                  v-model="model.errorLog.path"
                  :disabled="!model.errorLog.enabled"
                  placeholder="/var/log/nginx/error.log"
                />
              </div>
            </div>
          </div>
          <p class="setting-hint">
            关闭访问日志会生成 <code>access_log off;</code>；关闭错误日志则不输出该行并沿用上层配置。
            使用 <code>json</code> 格式时会在片段顶部生成 <code>log_format json</code>。
          </p>
        </section>
      </div>

      <aside class="nginx-preview" aria-label="配置预览">
        <div class="nginx-preview__head">
          <h3 class="nginx-block__title">配置预览</h3>
          <div class="nginx-preview__actions">
            <el-tag v-if="issueSummary.errors" type="danger" size="small" effect="plain"
              >{{ issueSummary.errors }} 错误</el-tag
            >
            <el-tag v-if="issueSummary.warnings" type="warning" size="small" effect="plain"
              >{{ issueSummary.warnings }} 警告</el-tag
            >
            <el-button size="small" :disabled="!generated.config" @click="copyConfig"
              >复制配置</el-button
            >
          </div>
        </div>

        <el-alert
          v-if="validationErrors.length"
          type="warning"
          :closable="false"
          show-icon
          title="还差一些必填项"
        >
          <div v-for="(error, index) in validationErrors" :key="index" class="nginx-hint-line">
            {{ error }}
          </div>
        </el-alert>
        <el-alert
          v-else-if="generateError"
          type="error"
          :closable="false"
          show-icon
          :title="generateError"
        />
        <el-empty
          v-else-if="!generated.config"
          description="填写必填项后自动生成配置"
          :image-size="52"
        />
        <NginxCodePreview v-else :code="generated.config" aria-label="生成的 nginx 配置预览" />

        <div v-if="generated.config && issueSummary.sorted.length" class="nginx-issues">
          <div class="nginx-issues__title">校验问题</div>
          <div v-for="(issue, index) in issueSummary.sorted" :key="index" class="nginx-issue">
            <span class="nginx-issue__line">{{ issue.line > 0 ? `第 ${issue.line} 行` : "全局" }}</span>
            <el-tag
              size="small"
              effect="plain"
              :type="issue.level === 'error' ? 'danger' : 'warning'"
              >{{ issue.level === "error" ? "错误" : "警告" }}</el-tag
            >
            <span class="nginx-issue__message">{{ issue.message }}</span>
          </div>
        </div>

        <el-alert
          v-if="generated.hints.length"
          type="info"
          :closable="false"
          show-icon
          title="生成建议"
        >
          <div v-for="(hint, index) in generated.hints" :key="index" class="nginx-hint-line">
            {{ index + 1 }}. {{ hint }}
          </div>
        </el-alert>

        <el-collapse class="nginx-paste">
          <el-collapse-item title="校验已有配置" name="paste">
            <div class="nginx-paste__body">
              <el-input
                v-model="pasteConfig"
                type="textarea"
                :rows="6"
                placeholder="粘贴一段 nginx 配置，只做结构校验，不会回填表单。"
              />
              <div class="nginx-paste__actions">
                <el-button size="small" :loading="linting" @click="lintPasted">校验</el-button>
                <el-button size="small" link @click="clearPasted">清空</el-button>
              </div>
              <el-alert
                v-if="pasteError"
                type="error"
                :closable="false"
                show-icon
                :title="pasteError"
              />
              <div v-if="pasteIssues.length" class="nginx-issues">
                <div class="nginx-issues__title">
                  粘贴配置的问题（{{ pasteSummary.errors }} 错误 /
                  {{ pasteSummary.warnings }} 警告）
                </div>
                <div
                  v-for="(issue, index) in pasteSummary.sorted"
                  :key="index"
                  class="nginx-issue"
                >
                  <span class="nginx-issue__line">{{
                    issue.line > 0 ? `第 ${issue.line} 行` : "全局"
                  }}</span>
                  <el-tag
                    size="small"
                    effect="plain"
                    :type="issue.level === 'error' ? 'danger' : 'warning'"
                    >{{ issue.level === "error" ? "错误" : "警告" }}</el-tag
                  >
                  <span class="nginx-issue__message">{{ issue.message }}</span>
                </div>
              </div>
              <p v-else-if="pasteChecked && !pasteError" class="setting-hint">
                没有发现结构问题；仍建议在目标机执行 nginx -t。
              </p>
            </div>
          </el-collapse-item>
        </el-collapse>
      </aside>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { ElMessage } from "element-plus";
import { invokeToolByChannel } from "../bridge/tauri";
import type {
  NginxGenerateResponse,
  NginxIssue,
  NginxLintResponse,
  NginxModel,
} from "../types/nginx";
import {
  PROXY_TYPE_OPTIONS,
  applyTypeChange,
  emittedRoutes,
  hiddenSummary,
  presetFor,
  proxyTypeConfig,
  summarizeIssues,
  toPayload,
  validateModel,
} from "../utils/nginx";
import NginxCodePreview from "./nginx/NginxCodePreview.vue";
import NginxRouteEditor from "./nginx/NginxRouteEditor.vue";
import NginxUpstreamEditor from "./nginx/NginxUpstreamEditor.vue";

const ERROR_LOG_LEVELS = ["debug", "info", "notice", "warn", "error", "crit"] as const;

const model = ref<NginxModel>(presetFor("static_api"));
const generated = ref<NginxGenerateResponse>({ config: "", hints: [], issues: [] });
const validationErrors = ref<string[]>([]);
const generateError = ref("");

const pasteConfig = ref("");
const pasteIssues = ref<NginxIssue[]>([]);
const pasteError = ref("");
const pasteChecked = ref(false);
const linting = ref(false);

let generateTimer: ReturnType<typeof setTimeout> | undefined;
let requestSeq = 0;

const typeConfig = computed(() => proxyTypeConfig(model.value.type));
const staticVisible = computed(() => typeConfig.value.staticBlock);
const routesVisible = computed(() => typeConfig.value.routes);
const upstreamsVisible = computed(() => typeConfig.value.upstreams);
const hidden = computed(() => hiddenSummary(model.value));
const groupNames = computed(() =>
  model.value.upstreams.map((group) => group.name.trim()).filter(Boolean),
);
const issueSummary = computed(() => summarizeIssues(generated.value.issues));
const pasteSummary = computed(() => summarizeIssues(pasteIssues.value));

const hiddenRouteNote = computed(() => {
  if (!hidden.value.routes.length) return "";
  const visibleCount = emittedRoutes(model.value).length;
  return visibleCount === 0
    ? `当前类型不生成路由，已填写的 ${hidden.value.routes.length} 条路由不参与生成：${hidden.value.routes.join("、")}`
    : `当前类型生成前 ${visibleCount} 条路由，另有 ${hidden.value.routes.length} 条不参与生成：${hidden.value.routes.join("、")}`;
});

const hiddenUpstreamNote = computed(() => {
  if (!hidden.value.upstreams.length) return "";
  const names = hidden.value.upstreams.join("、");
  return upstreamsVisible.value
    ? `未被路由引用的上游组不会参与生成：${names}`
    : `当前类型不生成上游组，已填写的 ${hidden.value.upstreams.length} 个上游组不参与生成：${names}`;
});

function scheduleGenerate() {
  if (generateTimer) clearTimeout(generateTimer);
  generateTimer = setTimeout(() => {
    void generateNow();
  }, 250);
}

async function generateNow() {
  const payload = toPayload(model.value);
  const requestId = ++requestSeq;
  const errors = validateModel(payload);
  validationErrors.value = errors;
  if (errors.length) {
    generated.value = { config: "", hints: [], issues: [] };
    generateError.value = "";
    return;
  }
  try {
    const response = (await invokeToolByChannel(
      "tool:nginx:generate",
      payload,
    )) as NginxGenerateResponse;
    if (requestId !== requestSeq) return;
    generated.value = {
      config: typeof response?.config === "string" ? response.config : "",
      hints: Array.isArray(response?.hints) ? response.hints : [],
      issues: Array.isArray(response?.issues) ? response.issues : [],
    };
    generateError.value = "";
  } catch (error) {
    if (requestId !== requestSeq) return;
    generated.value = { config: "", hints: [], issues: [] };
    generateError.value = (error as Error).message;
  }
}

function onTypeChange(value: string | number | boolean) {
  const next = PROXY_TYPE_OPTIONS.find((option) => option.value === value);
  if (!next) return;
  model.value = applyTypeChange(model.value, next.value);
}

function resetModel() {
  model.value = presetFor(model.value.type);
}

async function copyConfig() {
  try {
    await navigator.clipboard.writeText(generated.value.config);
    ElMessage.success("配置已复制");
  } catch (error) {
    ElMessage.error(`复制失败: ${(error as Error).message}`);
  }
}

async function lintPasted() {
  if (!pasteConfig.value.trim()) {
    pasteError.value = "请先粘贴一段 nginx 配置";
    pasteIssues.value = [];
    pasteChecked.value = false;
    return;
  }
  linting.value = true;
  pasteError.value = "";
  try {
    const response = (await invokeToolByChannel("tool:nginx:lint", {
      config: pasteConfig.value,
    })) as NginxLintResponse;
    pasteIssues.value = Array.isArray(response?.issues) ? response.issues : [];
    pasteChecked.value = true;
  } catch (error) {
    pasteError.value = (error as Error).message;
    pasteIssues.value = [];
    pasteChecked.value = false;
  } finally {
    linting.value = false;
  }
}

function clearPasted() {
  pasteConfig.value = "";
  pasteIssues.value = [];
  pasteError.value = "";
  pasteChecked.value = false;
}

watch(model, scheduleGenerate, { deep: true, immediate: true });

onBeforeUnmount(() => {
  if (generateTimer) clearTimeout(generateTimer);
});
</script>

<style scoped>
.nginx-panel {
  display: grid;
  gap: 14px;
  padding-bottom: 12px;
}

.nginx-heading {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.nginx-kicker {
  font-size: 11px;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--el-text-color-secondary);
}

.nginx-heading h2 {
  margin: 4px 0 6px;
  font-size: 20px;
  font-weight: 650;
  color: var(--el-text-color-primary);
}

.nginx-heading p {
  margin: 0;
  font-size: 13px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}

.nginx-type {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.nginx-type__row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.nginx-type__desc {
  margin: 0;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.nginx-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 16px;
  align-items: start;
}

.nginx-form {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.nginx-block {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-lg);
  background: var(--el-bg-color);
}

.nginx-block__title {
  margin: 0;
  font-size: 14px;
  font-weight: 650;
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
  min-width: 0;
}

.nginx-inline-row {
  display: flex;
  flex-wrap: wrap;
  gap: 16px;
}

.nginx-log-row {
  display: grid;
  grid-template-columns: auto 120px minmax(0, 1fr);
  gap: 8px;
  align-items: center;
}

.nginx-note {
  margin: 0;
  padding: 8px 10px;
  border-left: 3px solid var(--el-color-warning);
  border-radius: var(--lc-radius-sm);
  background: var(--el-color-warning-light-9);
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-regular);
}

.nginx-preview {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  padding: 14px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-lg);
  background: var(--el-bg-color);
}

.nginx-preview__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.nginx-preview__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.nginx-issues {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-sm);
  background: var(--el-fill-color-lighter);
}

.nginx-issues__title {
  font-size: 12px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.nginx-issue {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  font-size: 12px;
  line-height: 1.5;
}

.nginx-issue__line {
  flex: 0 0 auto;
  min-width: 56px;
  color: var(--el-text-color-secondary);
}

.nginx-issue__message {
  flex: 1 1 auto;
  min-width: 0;
  color: var(--el-text-color-regular);
  word-break: break-word;
}

.nginx-hint-line {
  line-height: 1.7;
  font-size: 12px;
}

.nginx-paste__body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.nginx-paste__actions {
  display: flex;
  gap: 8px;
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
  .nginx-layout {
    grid-template-columns: minmax(0, 1fr);
  }

  .nginx-fields {
    grid-template-columns: minmax(0, 1fr);
  }

  .nginx-log-row {
    grid-template-columns: auto minmax(0, 1fr);
  }
}
</style>
