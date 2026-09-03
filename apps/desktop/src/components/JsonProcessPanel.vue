<template>
  <div class="json-process-panel">
    <div class="toolbar">
      <el-space wrap>
        <el-button type="primary" data-action="format-json" @click="formatJson"
          >JSON 格式化</el-button
        >
        <el-button data-action="minify-json" @click="minifyJson">JSON 压缩</el-button>
        <el-button data-action="sort-fields" @click="sortJsonFields">字段排序</el-button>
        <el-divider direction="vertical" />
        <el-button data-action="convert-json-to-xml" @click="callIpc('tool:convert:json-to-xml')"
          >JSON → XML</el-button
        >
        <el-button data-action="convert-xml-to-json" @click="callIpc('tool:convert:xml-to-json')"
          >XML → JSON</el-button
        >
        <el-divider direction="vertical" />
        <el-button data-action="convert-json-to-yaml" @click="callIpc('tool:convert:json-to-yaml')"
          >JSON → YAML</el-button
        >
        <el-button data-action="validate-yaml" @click="validateYaml">YAML 校验</el-button>
        <el-button data-action="format-yaml" @click="formatYaml">YAML 格式化</el-button>
        <el-divider direction="vertical" />
        <el-segmented
          :model-value="inputMode"
          :options="INPUT_MODE_OPTIONS"
          aria-label="输入模式"
          @update:model-value="setInputMode($event as InputMode)"
        />
      </el-space>
    </div>
    <div class="editor-area">
      <div class="editor-column">
        <div class="column-header">
          <div class="column-stats" role="status">{{ statsText(inputStats) }}</div>
          <div class="column-actions">
            <el-button size="small" :icon="DocumentCopy" data-action="paste-input" @click="pasteIntoInput"
              >粘贴</el-button
            >
          </div>
        </div>
        <MonacoPane
          v-if="inputMode === 'text'"
          ref="inputEditorRef"
          v-model="input"
          language="json"
          aria-label="输入 JSON / XML / YAML"
        />
        <JsonTreeViewer
          v-else
          class="input-tree"
          :value="inputTreeValue"
          editable
          :default-expand-depth="2"
          aria-label="JSON 树形编辑"
          @update:value="onInputTreeUpdate"
        />
      </div>
      <div class="output-wrap">
        <div class="column-header">
          <div class="column-stats" role="status">{{ statsText(outputStats) }}</div>
          <div class="column-actions">
            <el-button
              v-if="outputMode === 'text' || !outputTreeAvailable"
              v-show="output"
              size="small"
              :icon="CopyDocument"
              data-action="copy-output"
              @click="copyOutput"
              >复制</el-button
            >
            <el-button
              size="small"
              :icon="Back"
              :disabled="!output"
              data-action="as-input"
              @click="backfillInput"
              >作为输入</el-button
            >
            <el-segmented
              :model-value="outputMode"
              :options="OUTPUT_MODE_OPTIONS"
              size="small"
              :disabled="!outputTreeAvailable"
              aria-label="输出模式"
              @update:model-value="outputMode = $event as InputMode"
            />
          </div>
        </div>
        <template v-if="outputMode === 'text' || !outputTreeAvailable">
          <MonacoPane
            ref="outputEditorRef"
            v-model="output"
            language="json"
            read-only
            aria-label="处理结果"
          />
        </template>
        <JsonTreeViewer
          v-else
          class="output-tree"
          :value="outputTreeValue"
          :default-expand-depth="2"
          :copy-text="output"
          aria-label="处理结果树形查看"
        />
      </div>
    </div>
  </div>
</template>

<script lang="ts">
const jsonProcessState = { input: "", output: "" };
</script>

<script setup lang="ts">
// 数字精度边界:内容经 parse/树内编辑/序列化后,所有数字按 JS number 语义重写,
// 超过 Number.MAX_SAFE_INTEGER 的大整数会丢失精度(与既有"格式化"行为一致)。
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { Back, CopyDocument, DocumentCopy } from "@element-plus/icons-vue";
import { ElMessage } from "element-plus";
import { invokeToolByChannel } from "../bridge/tauri";
import JsonTreeViewer from "./common/JsonTreeViewer.vue";
import MonacoPane from "./MonacoPane.vue";
import { jsonParseErrorPosition, stringifyJsonWithSortedKeys } from "../utils/jsonProcess";
import { canEnterJsonTree } from "../utils/jsonProcessTree";
import { parseJsonErrorLocation } from "../utils/jsonSchema";
import { formatBytes, jsonTextStats, type JsonTextStats } from "../utils/jsonProcessStats";

interface MonacoPaneApi {
  focusLine(line: number, column?: number): void;
}

type InputMode = "text" | "tree";

const INPUT_MODE_OPTIONS = [
  { label: "文本", value: "text" },
  { label: "树形", value: "tree" },
];
const OUTPUT_MODE_OPTIONS = INPUT_MODE_OPTIONS;

const input = ref(jsonProcessState.input);
const output = ref(jsonProcessState.output);
const inputStats = ref<JsonTextStats | null>(null);
const outputStats = ref<JsonTextStats | null>(null);
const inputEditorRef = ref<MonacoPaneApi | null>(null);
const outputEditorRef = ref<MonacoPaneApi | null>(null);

// 模式不持久化:面板经 <component :is> 切换即卸载,重挂载重置为文本属预期
const inputMode = ref<InputMode>("text");
const outputMode = ref<InputMode>("text");
const inputTreeValue = shallowRef<unknown>(null);
// 最近一次树编辑回写的 input 文本;不一致的 input 变化视为外部写入(换文档)
let lastWrittenBack: string | null = null;
// 输入体量统计防抖(大文档避免每次按键全量解析遍历,与数组过滤 300ms 一致)
let statsTimer: ReturnType<typeof setTimeout> | null = null;

// 挂载后立即计算一次(含模块级持久化恢复的内容),后续编辑走防抖
inputStats.value = jsonTextStats(input.value);
outputStats.value = jsonTextStats(output.value);

onBeforeUnmount(() => {
  if (statsTimer) clearTimeout(statsTimer);
  jsonProcessState.input = input.value;
  jsonProcessState.output = output.value;
});

function setInputMode(mode: InputMode) {
  if (mode === inputMode.value) return;
  if (mode === "tree") {
    const gate = canEnterJsonTree(input.value);
    if (!gate.ok) {
      ElMessage.error(gate.reason);
      return;
    }
    inputTreeValue.value = gate.value;
    lastWrittenBack = input.value;
  }
  inputMode.value = mode;
}

/** 树内编辑即时序列化回写 input:文本任何时刻都是事实源,卸载不丢编辑。 */
function onInputTreeUpdate(value: unknown) {
  inputTreeValue.value = value;
  const text = JSON.stringify(value, null, 2);
  lastWrittenBack = text;
  input.value = text;
}

watch(input, (text) => {
  if (inputMode.value !== "tree") return;
  if (text === lastWrittenBack) return;
  // 外部写入(如剪贴板建议注入、输出回填):按换文档重过闸门
  const gate = canEnterJsonTree(text);
  if (gate.ok) {
    inputTreeValue.value = gate.value;
    lastWrittenBack = text;
  } else {
    inputMode.value = "text";
    ElMessage.warning(`已切回文本模式:${gate.reason}`);
  }
});

watch(input, (text) => {
  if (statsTimer) {
    clearTimeout(statsTimer);
    statsTimer = null;
  }
  if (!text.trim()) {
    inputStats.value = null;
    return;
  }
  statsTimer = setTimeout(() => {
    statsTimer = null;
    inputStats.value = jsonTextStats(text);
  }, 300);
});

// 输出只在操作按钮/转换后变化,即时计算无需防抖
watch(output, (text) => {
  outputStats.value = jsonTextStats(text);
});

/** 常驻统计栏文案:空/纯空白内容显示 0 行 · 0 B,避免统计栏随内容出现消失。 */
function statsText(stats: JsonTextStats | null): string {
  if (!stats) return "0 行 · 0 B";
  const parts = [`${stats.lines} 行`, formatBytes(stats.bytes)];
  if (stats.nodes !== null) parts.push(`${stats.nodes} 节点`);
  return parts.join(" · ");
}

/** 文本类操作执行前切回文本模式(input 已因即时回写保持最新)。 */
function ensureTextMode() {
  if (inputMode.value === "tree") inputMode.value = "text";
}

const outputTreeGate = computed(() => (output.value ? canEnterJsonTree(output.value) : null));
const outputTreeAvailable = computed(() => outputTreeGate.value?.ok === true);
const outputTreeValue = computed(() =>
  outputTreeGate.value?.ok ? outputTreeGate.value.value : null,
);

// 新输出重置为文本展示,与"默认文本"保持一致
watch(output, () => {
  outputMode.value = "text";
});

function copyOutput() {
  navigator.clipboard.writeText(output.value).then(() => {
    ElMessage.success("已复制");
  });
}

/**
 * 一键粘贴:读取剪贴板文本写回输入区,复用 applyExternalInput 的外部换文档路径,
 * 合法 JSON 的格式化结果自动展示到输出区。
 */
async function pasteIntoInput() {
  let text: string;
  try {
    text = await navigator.clipboard.readText();
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(`读取剪贴板失败: ${message}`);
    return;
  }
  if (!text) {
    ElMessage.warning("剪贴板为空");
    return;
  }
  const formatted = applyExternalInput(text);
  ElMessage.success(formatted ? "已粘贴并格式化" : "已粘贴到输入区");
}

/**
 * 解析失败定位:优先取消息自带行列(Rust 侧 serde 风格),浏览器端 JSON.parse
 * 只有字符偏移则用 jsonParseErrorPosition 按 input 文本换算;无可用位置跳过。
 * 定位延后到下一帧:ensureTextMode 刚切换树形→文本时 Monaco 尚未挂载。
 */
function focusInputError(error: unknown, positionFallback: boolean) {
  const message = error instanceof Error ? error.message : String(error);
  const location =
    parseJsonErrorLocation(message) ??
    (positionFallback ? jsonParseErrorPosition(input.value, message) : null);
  if (!location) return;
  void nextTick(() => inputEditorRef.value?.focusLine(location.line, location.column));
}

function formatJson() {
  ensureTextMode();
  if (!input.value.trim()) return;
  try {
    const parsed = JSON.parse(input.value);
    output.value = JSON.stringify(parsed, null, 2);
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(`JSON 解析失败: ${message}`);
    focusInputError(error, true);
  }
}

function minifyJson() {
  ensureTextMode();
  if (!input.value.trim()) return;
  try {
    const parsed = JSON.parse(input.value);
    output.value = JSON.stringify(parsed);
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(`JSON 解析失败: ${message}`);
    focusInputError(error, true);
  }
}

function sortJsonFields() {
  ensureTextMode();
  if (!input.value.trim()) return;
  try {
    const parsed = JSON.parse(input.value);
    output.value = stringifyJsonWithSortedKeys(parsed);
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(`JSON 解析失败: ${message}`);
    focusInputError(error, true);
  }
}

async function callIpc(channel: string) {
  ensureTextMode();
  if (!input.value.trim()) return;
  try {
    output.value = String(await invokeToolByChannel(channel, { input: input.value }));
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(message);
    focusInputError(error, false);
  }
}

async function validateYaml() {
  ensureTextMode();
  if (!input.value.trim()) {
    ElMessage.warning("请输入 YAML 内容");
    return;
  }
  try {
    const data = (await invokeToolByChannel("tool:convert:yaml-validate", {
      input: input.value,
    })) as { valid: boolean; error: { line: number; message: string } | null };
    if (data.valid) {
      ElMessage.success("YAML 语法正确");
    } else {
      ElMessage.error(`YAML 语法错误: ${data.error?.message ?? "未知错误"}`);
      if (data.error?.line) {
        void nextTick(() => inputEditorRef.value?.focusLine(data.error.line));
      }
    }
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(message);
    focusInputError(error, false);
  }
}

async function formatYaml() {
  ensureTextMode();
  if (!input.value.trim()) {
    ElMessage.warning("请输入 YAML 内容");
    return;
  }
  try {
    const data = (await invokeToolByChannel("tool:convert:yaml-format", {
      input: input.value,
      indent: 2,
    })) as { output: string };
    output.value = data.output;
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    ElMessage.error(message);
    focusInputError(error, false);
  }
}

/**
 * 输出回填为外部换文档:复用 applyExternalInput + watch(input) 树形闸门,
 * 合法 JSON 重建树保持树形,非法 JSON(如 XML/YAML 输出)自动切回文本并提示。
 */
function backfillInput() {
  if (!output.value) return;
  applyExternalInput(output.value);
  ElMessage.success("已回填到输入区");
}

/**
 * 合法 JSON → 2 空格缩进;非法/非 JSON(如 XML/YAML)返回 null,不视为格式化产物。
 */
function formatJsonIfValid(text: string): string | null {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return null;
  }
}

/**
 * 外部文本进入(粘贴/智能注入/作为输入回填):输入区保留原文,
 * 合法 JSON 的格式化结果自动展示到输出区;返回是否产生了格式化产物。
 */
function applyExternalInput(text: string): boolean {
  input.value = text;
  const formatted = formatJsonIfValid(text);
  if (formatted !== null) output.value = formatted;
  return formatted !== null;
}

defineExpose({ applyExternalInput });
</script>

<style scoped>
.json-process-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  min-height: 0;
}
.toolbar {
  flex-shrink: 0;
}
.editor-area {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
  flex: 1;
  min-height: 0;
}
.editor-column {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
  min-height: 0;
}
.editor-column :deep(.monaco-pane) {
  flex: 1 1 auto;
}
.column-stats {
  flex-shrink: 0;
  color: var(--lc-text-muted);
  font-size: 12px;
  line-height: 18px;
}
.input-tree {
  flex: 1 1 auto;
  min-height: 200px;
}
.output-wrap {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-height: 0;
}
.output-wrap :deep(.monaco-pane) {
  flex: 1 1 auto;
}
.output-wrap .output-tree {
  flex: 1 1 auto;
}
.column-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  flex-shrink: 0;
  min-width: 0;
}
.column-header .column-stats {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.column-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

@media (max-width: 900px) {
  .editor-area {
    grid-template-columns: 1fr;
    grid-template-rows: repeat(2, minmax(240px, 1fr));
    overflow: auto;
  }
}
</style>
