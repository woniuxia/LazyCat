<template>
  <div class="format-convert-panel">
    <div class="toolbar">
      <el-space wrap>
        <el-button
          type="primary"
          data-action="convert-json-to-xml"
          @click="runConversion('tool:convert:json-to-xml')"
          >JSON → XML</el-button
        >
        <el-button data-action="convert-xml-to-json" @click="runConversion('tool:convert:xml-to-json')"
          >XML → JSON</el-button
        >
        <el-button
          data-action="convert-json-to-yaml"
          @click="runConversion('tool:convert:json-to-yaml')"
          >JSON → YAML</el-button
        >
        <el-divider direction="vertical" />
        <el-button data-action="validate-yaml" @click="validateYaml">YAML 校验</el-button>
        <el-button data-action="format-yaml" @click="formatYaml">YAML 格式化</el-button>
        <el-divider direction="vertical" />
        <el-button data-action="clear-all" @click="clearAll">清空</el-button>
      </el-space>
    </div>
    <div class="editor-area">
      <div class="editor-column">
        <div class="column-label">输入</div>
        <MonacoPane v-model="input" aria-label="格式互转输入" />
      </div>
      <div class="editor-column">
        <div class="column-label">
          输出
          <el-button size="small" data-action="copy-output" @click="copyOutput">复制</el-button>
        </div>
        <MonacoPane v-model="output" read-only aria-label="格式互转输出" />
      </div>
    </div>
  </div>
</template>

<script lang="ts">
// 运行期状态保留契约:页签失活与工具重开不丢内容,不跨应用重启持久化。
const formatConvertState = { input: "", output: "" };
</script>

<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { ElMessage } from "element-plus";
import { invokeToolByChannel } from "../bridge/tauri";
import MonacoPane from "./MonacoPane.vue";

const input = ref(formatConvertState.input);
const output = ref(formatConvertState.output);

onBeforeUnmount(() => {
  formatConvertState.input = input.value;
  formatConvertState.output = output.value;
});

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

// 输入是唯一事实源:任何操作失败显式报错、保留输入并清空旧输出,
// 避免旧输出被误读为当前输入的结果。
async function runConversion(channel: string) {
  if (!input.value.trim()) {
    ElMessage.warning("请输入内容");
    return;
  }
  try {
    output.value = String(await invokeToolByChannel(channel, { input: input.value }));
  } catch (error: unknown) {
    output.value = "";
    ElMessage.error(errorMessage(error));
  }
}

async function validateYaml() {
  if (!input.value.trim()) {
    ElMessage.warning("请输入 YAML 内容");
    return;
  }
  try {
    const data = (await invokeToolByChannel("tool:convert:yaml-validate", {
      input: input.value,
    })) as { valid: boolean; error: { message: string } | null };
    if (data.valid) {
      ElMessage.success("YAML 语法正确");
    } else {
      output.value = "";
      ElMessage.error(`YAML 语法错误: ${data.error?.message ?? "未知错误"}`);
    }
  } catch (error: unknown) {
    output.value = "";
    ElMessage.error(errorMessage(error));
  }
}

async function formatYaml() {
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
    output.value = "";
    ElMessage.error(errorMessage(error));
  }
}

async function copyOutput() {
  if (!output.value) {
    ElMessage.warning("没有可复制的结果");
    return;
  }
  try {
    await navigator.clipboard.writeText(output.value);
    ElMessage.success("已复制");
  } catch {
    ElMessage.error("复制失败");
  }
}

function clearAll() {
  input.value = "";
  output.value = "";
}
</script>

<style scoped>
.format-convert-panel {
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
.column-label {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 600;
  font-size: 13px;
}

@media (max-width: 900px) {
  .editor-area {
    grid-template-columns: 1fr;
    grid-template-rows: repeat(2, minmax(240px, 1fr));
    overflow: auto;
  }
}
</style>
