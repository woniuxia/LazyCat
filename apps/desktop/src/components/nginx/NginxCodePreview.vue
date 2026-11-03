<template>
  <div class="nginx-code" role="region" :aria-label="ariaLabel" tabindex="0">
    <div class="nginx-code__numbers" aria-hidden="true">
      <span v-for="line in lineNumbers" :key="line">{{ line }}</span>
    </div>
    <pre class="nginx-code__pre"><code class="hljs" v-html="highlighted" /></pre>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { highlightCode } from "../../utils/codeHighlight";

const props = withDefaults(
  defineProps<{
    code: string;
    ariaLabel?: string;
  }>(),
  { ariaLabel: "nginx 配置预览" },
);

const highlighted = computed(() => highlightCode(props.code));
const lineNumbers = computed(() => {
  const count = props.code ? props.code.split("\n").length : 0;
  return Array.from({ length: count }, (_, index) => index + 1);
});
</script>

<style scoped>
.nginx-code {
  display: flex;
  align-items: stretch;
  max-height: 420px;
  overflow: auto;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-md);
  background: var(--el-fill-color-lighter);
  font-family: var(--lc-font-mono);
}

.nginx-code__numbers {
  position: sticky;
  left: 0;
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  min-width: 44px;
  padding: 10px 8px;
  border-right: 1px solid var(--lc-border);
  background: var(--el-fill-color-light);
  color: var(--el-text-color-placeholder);
  text-align: right;
  user-select: none;
  font-size: 12px;
  line-height: 1.6;
}

.nginx-code__pre {
  flex: 1 1 auto;
  min-width: 0;
  margin: 0;
  padding: 10px 12px;
  font-size: 12px;
  line-height: 1.6;
  white-space: pre;
}

.nginx-code__pre :deep(.hljs) {
  padding: 0;
  background: transparent;
  font-family: inherit;
  font-size: inherit;
  line-height: inherit;
}
</style>
