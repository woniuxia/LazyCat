<template>
  <section class="test-email-assistant-panel">
    <section class="assistant-section template-section" aria-labelledby="template-section-title">
      <div class="section-heading">
        <div>
          <span class="section-index">01</span>
          <h3 id="template-section-title">Word 模板</h3>
        </div>
        <span v-if="templatePath" class="section-status">已检查</span>
      </div>
      <el-input
        :model-value="templatePath"
        readonly
        class="template-path"
        placeholder="选择含有 &#123;&#123;占位符&#125;&#125; 的 .docx 文件"
        :title="templatePath || undefined"
      >
        <template #append>
          <el-button :icon="Refresh" :loading="inspecting" @click="chooseTemplate">
            {{ templatePath ? "更换" : "选择" }}
          </el-button>
        </template>
      </el-input>
      <div v-if="wordPlaceholders.length > 0" class="placeholder-summary">
        <span class="summary-label">已识别字段</span>
        <el-tag v-for="name in wordPlaceholders" :key="name" size="small" effect="plain">
          {{ name }}
        </el-tag>
      </div>
      <p v-else class="field-help">选择模板后会自动读取正文、页眉、页脚等 Word XML 中的字段。</p>

      <template v-if="wordPlaceholders.length > 0">
        <div class="fields-heading">
          <span>Word 填写字段</span>
          <span class="fields-count">{{ wordPlaceholders.length }} 项</span>
        </div>
        <div class="fields-list">
          <el-form label-position="top" class="fields-form">
            <el-form-item v-for="name in wordPlaceholders" :key="name" :label="name" required>
              <el-input
                v-model="values[name]"
                :type="isMultilineFieldName(name) ? 'textarea' : 'text'"
                :autosize="isMultilineFieldName(name) ? { minRows: 3, maxRows: 10 } : false"
                resize="vertical"
                :placeholder="`请输入${name}`"
                :aria-label="name"
                clearable
              />
            </el-form-item>
          </el-form>
        </div>
      </template>

      <div class="word-generation">
        <div class="generate-row">
          <div class="generate-hint">
            <p>生成文件会放在 Word 模板所在目录，原模板不会被修改。</p>
            <div v-if="missingWordPlaceholders.length > 0" class="validation-message" role="alert">
              生成前请填写：{{ missingWordPlaceholders.join("、") }}
            </div>
          </div>
          <el-button
            type="primary"
            :icon="DocumentAdd"
            :loading="generating"
            :disabled="
              !templatePath || wordPlaceholders.length === 0 || missingWordPlaceholders.length > 0
            "
            @click="generateDocument"
          >
            生成 Word 测试报告
          </el-button>
        </div>
        <p v-if="errorMessage" class="assistant-error" role="alert">{{ errorMessage }}</p>
        <div v-if="outputPath" class="output-result" role="status">
          <div class="output-copy">
            <el-icon><CircleCheck /></el-icon>
            <div>
              <strong>已生成测试报告</strong>
              <span :title="outputPath">{{ outputPath }}</span>
            </div>
          </div>
          <el-button :icon="FolderOpened" @click="revealOutput">打开所在位置</el-button>
        </div>
      </div>
    </section>

    <div class="assistant-workspace">
      <section class="assistant-section email-section" aria-labelledby="email-section-title">
        <div class="section-heading">
          <div>
            <span class="section-index">02</span>
            <h3 id="email-section-title">邮件正文模板</h3>
          </div>
          <el-button text :icon="Delete" :disabled="!hasValues" @click="clearValues">
            清空填写
          </el-button>
        </div>
        <div class="email-template-toolbar" aria-label="邮件正文模板管理">
          <div class="template-library-controls">
            <el-select
              :model-value="activeEmailTemplateId"
              class="email-template-select"
              :disabled="templatePersistencePending"
              aria-label="选择邮件正文模板"
              @change="selectEmailTemplate"
            >
              <el-option
                :value="BUILTIN_TEST_EMAIL_TEMPLATE_ID"
                :label="builtinEmailTemplate.name"
              />
              <el-option
                v-for="template in customEmailTemplates"
                :key="template.id"
                :value="template.id"
                :label="template.name"
                :title="template.name"
              />
            </el-select>
            <div class="template-library-status" aria-live="polite">
              <span>{{ emailPlaceholders.length }} 个字段</span>
              <el-tag
                size="small"
                effect="plain"
                :type="isEmailTemplateDirty ? 'warning' : 'info'"
                class="template-dirty-status"
              >
                {{ isEmailTemplateDirty ? "未保存" : "无修改" }}
              </el-tag>
            </div>
          </div>
          <div class="template-library-actions">
            <el-button
              class="template-primary-action"
              type="primary"
              :icon="Check"
              :disabled="!canSaveEmailTemplateChanges"
              @click="saveEmailTemplateChanges"
            >
              保存修改
            </el-button>
            <el-button
              class="template-primary-action"
              :icon="Plus"
              :disabled="templatePersistencePending || !emailTemplate.trim()"
              @click="saveEmailTemplateAs"
            >
              另存为
            </el-button>
            <el-tooltip content="重命名当前模板" placement="top">
              <el-button
                :icon="EditPen"
                circle
                aria-label="重命名当前模板"
                :disabled="templatePersistencePending || !activeCustomEmailTemplate"
                @click="renameEmailTemplate"
              />
            </el-tooltip>
            <el-tooltip content="删除当前模板" placement="top">
              <el-button
                :icon="Delete"
                circle
                aria-label="删除当前模板"
                :disabled="templatePersistencePending || !activeCustomEmailTemplate"
                @click="deleteEmailTemplate"
              />
            </el-tooltip>
          </div>
        </div>
        <el-input
          v-model="emailTemplate"
          type="textarea"
          :rows="8"
          :disabled="templatePersistencePending"
          resize="vertical"
          class="email-template-input"
          aria-label="邮件正文模板"
        />
        <div class="template-note">
          使用 &#123;&#123;占位符&#125;&#125; 语法，字段会随模板内容自动更新。
        </div>

        <div class="fields-heading">
          <span>邮件专用字段</span>
          <span class="fields-count">{{ emailOnlyPlaceholders.length }} 项</span>
        </div>
        <div v-if="emailOnlyPlaceholders.length > 0" class="fields-list">
          <el-form label-position="top" class="fields-form">
            <el-form-item v-for="name in emailOnlyPlaceholders" :key="name" :label="name" required>
              <el-input
                v-model="values[name]"
                :type="isMultilineFieldName(name) ? 'textarea' : 'text'"
                :autosize="isMultilineFieldName(name) ? { minRows: 3, maxRows: 10 } : false"
                resize="vertical"
                :placeholder="`请输入${name}`"
                :aria-label="name"
                clearable
              />
            </el-form-item>
          </el-form>
        </div>
        <p v-else-if="emailPlaceholders.length > 0" class="field-help">
          邮件字段已在 Word 模板部分填写，输入值会自动同步到正文预览。
        </p>
        <el-empty v-else :image-size="48" description="邮件模板中暂无有效占位符" />
      </section>

      <section class="assistant-section preview-section" aria-labelledby="preview-section-title">
        <div class="section-heading">
          <div>
            <span class="section-index">03</span>
            <h3 id="preview-section-title">实时预览</h3>
          </div>
          <div class="preview-actions">
            <el-button :icon="DocumentCopy" :disabled="!canCopyEmailTitle" @click="copyEmailTitle">
              复制标题
            </el-button>
            <el-button
              type="primary"
              :icon="CopyDocument"
              :disabled="missingEmailPlaceholders.length > 0 || !emailTemplate"
              @click="copyEmail"
            >
              复制正文
            </el-button>
          </div>
        </div>
        <div class="email-title-row">
          <span class="email-title-label">邮件标题</span>
          <span class="email-title-text" :title="emailTitle">{{ emailTitle }}</span>
        </div>
        <p v-if="!titleFieldAvailable" class="validation-message" role="alert">
          复制标题前请先选择含「应用系统名称」字段的 Word 模板
        </p>
        <p
          v-else-if="missingEmailTitlePlaceholders.length > 0"
          class="validation-message"
          role="alert"
        >
          复制标题前请填写：{{ missingEmailTitlePlaceholders.join("、") }}
        </p>
        <pre class="email-preview" aria-label="邮件正文预览">{{ emailPreview }}</pre>
        <div v-if="missingEmailPlaceholders.length > 0" class="validation-message" role="alert">
          复制前请填写：{{ missingEmailPlaceholders.join("、") }}
        </div>
        <div v-else class="preview-ready">
          <el-icon><CircleCheck /></el-icon>
          邮件字段已填写完整，可复制正文
        </div>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  CircleCheck,
  CopyDocument,
  Delete,
  DocumentAdd,
  DocumentCopy,
  EditPen,
  FolderOpened,
  Plus,
  Refresh,
} from "@element-plus/icons-vue";
import { ElMessage, ElMessageBox } from "element-plus";
import { invokeToolByChannel } from "../bridge/tauri";
import type { TestEmailAssistantGenerateResult, TestEmailAssistantInspectResult } from "../types";
import {
  BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
  DEFAULT_TEST_EMAIL_TEMPLATE,
  DEFAULT_TEST_EMAIL_TITLE_TEMPLATE,
  type TestEmailBodyTemplate,
  getMissingPlaceholders,
  hasTestEmailTemplateNameConflict,
  isMultilineFieldName,
  mergePlaceholders,
  extractPlaceholders,
  normalizeTestEmailBodyTemplates,
  renderEmailTemplate,
  renderEmailTitle,
} from "../utils/testEmailAssistant";

const LAST_EMAIL_TEMPLATE_ID_SETTING_KEY = "test-email-assistant:last-email-template-id";
const EMAIL_TITLE_PLACEHOLDERS = extractPlaceholders(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE);

const templatePath = ref("");
const wordPlaceholders = ref<string[]>([]);
const emailTemplate = ref(DEFAULT_TEST_EMAIL_TEMPLATE);
const builtinEmailTemplate = ref<TestEmailBodyTemplate>({
  id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  name: BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
  content: DEFAULT_TEST_EMAIL_TEMPLATE,
});
const customEmailTemplates = ref<TestEmailBodyTemplate[]>([]);
const activeEmailTemplateId = ref(BUILTIN_TEST_EMAIL_TEMPLATE_ID);
const loadedEmailTemplateContent = ref(DEFAULT_TEST_EMAIL_TEMPLATE);
const templatePersistencePending = ref(true);
const values = reactive<Record<string, string>>({});
const inspecting = ref(false);
const generating = ref(false);
const outputPath = ref("");
const errorMessage = ref("");

const emailPlaceholders = computed(() => extractPlaceholders(emailTemplate.value));
const emailOnlyPlaceholders = computed(() =>
  emailPlaceholders.value.filter((name) => !wordPlaceholders.value.includes(name)),
);
const allPlaceholders = computed(() =>
  mergePlaceholders(
    wordPlaceholders.value.map((name) => `{{${name}}}`).join(" "),
    emailTemplate.value,
  ),
);
const missingEmailPlaceholders = computed(() =>
  getMissingPlaceholders(emailPlaceholders.value, values),
);
const missingWordPlaceholders = computed(() =>
  getMissingPlaceholders(wordPlaceholders.value, values),
);
const emailPreview = computed(() => renderEmailTemplate(emailTemplate.value, values));
const emailTitle = computed(() => renderEmailTitle(values));
const missingEmailTitlePlaceholders = computed(() =>
  getMissingPlaceholders(EMAIL_TITLE_PLACEHOLDERS, values),
);
const titleFieldAvailable = computed(() =>
  EMAIL_TITLE_PLACEHOLDERS.every((name) => allPlaceholders.value.includes(name)),
);
const canCopyEmailTitle = computed(
  () => titleFieldAvailable.value && missingEmailTitlePlaceholders.value.length === 0,
);
const hasValues = computed(() => Object.values(values).some((value) => value.length > 0));
const isEmailTemplateDirty = computed(
  () => emailTemplate.value !== loadedEmailTemplateContent.value,
);
const activeCustomEmailTemplate = computed(
  () =>
    customEmailTemplates.value.find((template) => template.id === activeEmailTemplateId.value) ??
    null,
);
const activeEmailTemplate = computed(() => {
  if (activeEmailTemplateId.value === BUILTIN_TEST_EMAIL_TEMPLATE_ID) {
    return builtinEmailTemplate.value;
  }
  return activeCustomEmailTemplate.value;
});
const canSaveEmailTemplateChanges = computed(
  () =>
    !templatePersistencePending.value &&
    !!activeEmailTemplate.value &&
    isEmailTemplateDirty.value &&
    !!emailTemplate.value.trim(),
);

watch(
  allPlaceholders,
  (names) => {
    for (const name of names) {
      if (!(name in values)) values[name] = "";
    }
  },
  { immediate: true },
);

onMounted(() => {
  void initializePanel();
});

async function initializePanel() {
  await loadEmailTemplates();
  await restoreLastEmailTemplate();
  await restoreLastWordTemplate();
}

function formatError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function parseLastEmailTemplateId(value: unknown): string | null {
  if (typeof value === "string") return value;
  if (value === null || typeof value !== "object") return null;
  const storedValue = (value as { value?: unknown }).value;
  return typeof storedValue === "string" ? storedValue : null;
}

function isMessageBoxCancellation(error: unknown): boolean {
  return error === "cancel" || error === "close";
}

function findEmailTemplateById(id: string): TestEmailBodyTemplate {
  if (id === BUILTIN_TEST_EMAIL_TEMPLATE_ID) {
    return builtinEmailTemplate.value;
  }
  const template = customEmailTemplates.value.find((item) => item.id === id);
  if (!template) throw new Error(`找不到邮件正文模板：${id}`);
  return template;
}

function requireActiveEmailTemplate(action: string): TestEmailBodyTemplate | null {
  const template = activeEmailTemplate.value;
  if (!template) {
    errorMessage.value = `${action}失败：找不到当前模板`;
    return null;
  }
  return template;
}

function requireActiveCustomEmailTemplate(action: string): TestEmailBodyTemplate | null {
  if (activeEmailTemplateId.value === BUILTIN_TEST_EMAIL_TEMPLATE_ID) {
    errorMessage.value = `${action}失败：内置默认模板不支持此操作`;
    return null;
  }
  const template = activeCustomEmailTemplate.value;
  if (!template) {
    errorMessage.value = `${action}失败：找不到当前自定义模板`;
    return null;
  }
  return template;
}

function applyEmailTemplate(template: TestEmailBodyTemplate, clearError = true) {
  activeEmailTemplateId.value = template.id;
  loadedEmailTemplateContent.value = template.content;
  emailTemplate.value = template.content;
  if (clearError) errorMessage.value = "";
}

async function selectEmailTemplate(id: string) {
  if (templatePersistencePending.value || id === activeEmailTemplateId.value) return;

  let template: TestEmailBodyTemplate;
  try {
    template = findEmailTemplateById(id);
  } catch (error) {
    errorMessage.value = `切换邮件正文模板失败：${formatError(error)}`;
    return;
  }

  if (isEmailTemplateDirty.value) {
    try {
      await ElMessageBox.confirm(
        "当前邮件正文尚未保存，切换模板会丢失这些修改。",
        "切换邮件正文模板",
        {
          type: "warning",
          confirmButtonText: "放弃修改并切换",
          cancelButtonText: "继续编辑",
        },
      );
    } catch (error) {
      if (isMessageBoxCancellation(error)) return;
      errorMessage.value = `切换邮件正文模板失败：${formatError(error)}`;
      return;
    }
  }

  applyEmailTemplate(template);
  await persistLastEmailTemplateSelection(template.id);
}

function validateEmailTemplateName(name: string, excludedId?: string): true | string {
  const trimmedName = name.trim();
  if (!trimmedName) return "请输入模板名称";
  if (Array.from(trimmedName).length > 50) return "模板名称不能超过 50 个字符";
  if (hasTestEmailTemplateNameConflict(customEmailTemplates.value, trimmedName, excludedId)) {
    return "模板名称已存在";
  }
  return true;
}

async function loadEmailTemplates() {
  templatePersistencePending.value = true;
  errorMessage.value = "";
  try {
    const templates = await invokeToolByChannel(
      "tool:test-email-assistant:list-email-templates",
      {},
    );
    const normalizedTemplates = normalizeTestEmailBodyTemplates(templates);
    const savedBuiltinTemplate = normalizedTemplates.find(
      (template) => template.id === BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    if (savedBuiltinTemplate) builtinEmailTemplate.value = savedBuiltinTemplate;
    customEmailTemplates.value = normalizedTemplates.filter(
      (template) => template.id !== BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    applyEmailTemplate(builtinEmailTemplate.value, false);
  } catch (error) {
    errorMessage.value = `加载邮件正文模板失败：${formatError(error)}`;
  } finally {
    templatePersistencePending.value = false;
  }
}

async function restoreLastEmailTemplate() {
  templatePersistencePending.value = true;
  try {
    const storedValue = await invokeToolByChannel("tool:settings:get", {
      key: LAST_EMAIL_TEMPLATE_ID_SETTING_KEY,
    });
    const templateId = parseLastEmailTemplateId(storedValue);
    if (!templateId?.trim() || templateId === BUILTIN_TEST_EMAIL_TEMPLATE_ID) return;

    const template = customEmailTemplates.value.find((item) => item.id === templateId);
    if (template) applyEmailTemplate(template, false);
  } catch (error) {
    const restoreError = `恢复上次邮件正文模板失败：${formatError(error)}`;
    errorMessage.value = errorMessage.value
      ? `${errorMessage.value}；${restoreError}`
      : restoreError;
  } finally {
    templatePersistencePending.value = false;
  }
}

async function persistLastEmailTemplateSelection(templateId: string) {
  templatePersistencePending.value = true;
  errorMessage.value = "";
  try {
    await invokeToolByChannel("tool:settings:set", {
      key: LAST_EMAIL_TEMPLATE_ID_SETTING_KEY,
      value: templateId,
    });
  } catch (error) {
    errorMessage.value = `保存上次邮件正文模板失败：${formatError(error)}`;
  } finally {
    templatePersistencePending.value = false;
  }
}

async function persistEmailTemplateChange<T>(
  operation: () => Promise<T>,
  failureContext: string,
): Promise<T | null> {
  templatePersistencePending.value = true;
  errorMessage.value = "";
  try {
    return await operation();
  } catch (error) {
    errorMessage.value = `${failureContext}：${formatError(error)}`;
    return null;
  } finally {
    templatePersistencePending.value = false;
  }
}

async function saveEmailTemplateAs() {
  if (templatePersistencePending.value) return;
  if (!emailTemplate.value.trim()) {
    errorMessage.value = "另存邮件正文模板失败：正文不能为空";
    return;
  }

  let name: string;
  try {
    const result = await ElMessageBox.prompt("输入新模板名称", "另存邮件正文模板", {
      confirmButtonText: "保存",
      cancelButtonText: "取消",
      inputPlaceholder: "模板名称",
      inputValidator: (value) => validateEmailTemplateName(value),
    });
    name = result.value.trim();
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `另存邮件正文模板失败：${formatError(error)}`;
    return;
  }

  const validationResult = validateEmailTemplateName(name);
  if (validationResult !== true) {
    errorMessage.value = `另存邮件正文模板失败：${validationResult}`;
    return;
  }

  const newTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:create-email-template", {
        name,
        content: emailTemplate.value,
      })) as TestEmailBodyTemplate,
    "另存邮件正文模板失败",
  );
  if (!newTemplate) return;

  customEmailTemplates.value = [...customEmailTemplates.value, newTemplate];
  applyEmailTemplate(newTemplate);
  await persistLastEmailTemplateSelection(newTemplate.id);
  ElMessage.success("邮件正文模板已保存");
}

async function saveEmailTemplateChanges() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveEmailTemplate("保存邮件正文模板");
  if (!currentTemplate) return;
  if (!emailTemplate.value.trim()) {
    errorMessage.value = "保存邮件正文模板失败：正文不能为空";
    return;
  }
  if (!isEmailTemplateDirty.value) return;

  const savedTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:update-email-template", {
        id: currentTemplate.id,
        name: currentTemplate.name,
        content: emailTemplate.value,
      })) as TestEmailBodyTemplate,
    "保存邮件正文模板失败",
  );
  if (!savedTemplate) return;

  if (savedTemplate.id === BUILTIN_TEST_EMAIL_TEMPLATE_ID) {
    builtinEmailTemplate.value = savedTemplate;
  } else {
    customEmailTemplates.value = customEmailTemplates.value.map((template) =>
      template.id === currentTemplate.id ? savedTemplate : template,
    );
  }
  loadedEmailTemplateContent.value = savedTemplate.content;
  errorMessage.value = "";
  ElMessage.success("邮件正文模板修改已保存");
}

async function renameEmailTemplate() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveCustomEmailTemplate("重命名邮件正文模板");
  if (!currentTemplate) return;

  let name: string;
  try {
    const result = await ElMessageBox.prompt("输入新的模板名称", "重命名邮件正文模板", {
      inputValue: currentTemplate.name,
      confirmButtonText: "保存",
      cancelButtonText: "取消",
      inputValidator: (value) => validateEmailTemplateName(value, currentTemplate.id),
    });
    name = result.value.trim();
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `重命名邮件正文模板失败：${formatError(error)}`;
    return;
  }

  const validationResult = validateEmailTemplateName(name, currentTemplate.id);
  if (validationResult !== true) {
    errorMessage.value = `重命名邮件正文模板失败：${validationResult}`;
    return;
  }
  if (name === currentTemplate.name) return;

  const savedTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:update-email-template", {
        id: currentTemplate.id,
        name,
        content: currentTemplate.content,
      })) as TestEmailBodyTemplate,
    "重命名邮件正文模板失败",
  );
  if (!savedTemplate) return;

  customEmailTemplates.value = customEmailTemplates.value.map((template) =>
    template.id === currentTemplate.id ? savedTemplate : template,
  );
  errorMessage.value = "";
  ElMessage.success("邮件正文模板已重命名");
}

async function deleteEmailTemplate() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveCustomEmailTemplate("删除邮件正文模板");
  if (!currentTemplate) return;

  const message = isEmailTemplateDirty.value
    ? `确定删除“${currentTemplate.name}”吗？当前未保存的正文修改也会丢失。`
    : `确定删除“${currentTemplate.name}”吗？删除后无法恢复。`;
  try {
    await ElMessageBox.confirm(message, "删除邮件正文模板", {
      type: "warning",
      confirmButtonText: "删除",
      cancelButtonText: "取消",
    });
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `删除邮件正文模板失败：${formatError(error)}`;
    return;
  }

  const deleted = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:delete-email-template", {
        id: currentTemplate.id,
      })) as { ok: boolean },
    "删除邮件正文模板失败",
  );
  if (!deleted) return;

  customEmailTemplates.value = customEmailTemplates.value.filter(
    (template) => template.id !== currentTemplate.id,
  );
  applyEmailTemplate(findEmailTemplateById(BUILTIN_TEST_EMAIL_TEMPLATE_ID));
  await persistLastEmailTemplateSelection(BUILTIN_TEST_EMAIL_TEMPLATE_ID);
  ElMessage.success("邮件正文模板已删除");
}

async function chooseTemplate() {
  try {
    const selected = await open({
      multiple: false,
      filters: [{ name: "Word 文档", extensions: ["docx"] }],
    });
    if (!selected) return;
    const path = typeof selected === "string" ? selected : selected.path;
    if (!path) return;

    inspecting.value = true;
    errorMessage.value = "";
    outputPath.value = "";
    const result = (await invokeToolByChannel("tool:test-email-assistant:inspect-template", {
      templatePath: path,
    })) as TestEmailAssistantInspectResult;
    applyWordTemplateInspection(result, path);
    ElMessage.success(`已识别 ${result.placeholders.length} 个 Word 字段`);
  } catch (error) {
    templatePath.value = "";
    wordPlaceholders.value = [];
    errorMessage.value = error instanceof Error ? error.message : String(error);
  } finally {
    inspecting.value = false;
  }
}

async function restoreLastWordTemplate() {
  inspecting.value = true;
  try {
    const result = (await invokeToolByChannel(
      "tool:test-email-assistant:restore-last-word-template",
      {},
    )) as TestEmailAssistantInspectResult | null;
    if (!result) return;
    applyWordTemplateInspection(result);
  } catch (error) {
    const detail = formatError(error);
    const restoreError = detail.startsWith("恢复上次 Word 模板失败")
      ? detail
      : `恢复上次 Word 模板失败：${detail}`;
    errorMessage.value = errorMessage.value
      ? `${errorMessage.value}；${restoreError}`
      : restoreError;
  } finally {
    inspecting.value = false;
  }
}

function applyWordTemplateInspection(result: TestEmailAssistantInspectResult, fallbackPath = "") {
  templatePath.value = result.templatePath || fallbackPath;
  wordPlaceholders.value = result.placeholders;
  outputPath.value = "";
}

function clearValues() {
  for (const name of Object.keys(values)) values[name] = "";
  outputPath.value = "";
  errorMessage.value = "";
}

async function copyEmail() {
  if (missingEmailPlaceholders.value.length > 0) {
    errorMessage.value = `复制正文失败：请填写 ${missingEmailPlaceholders.value.join("、")}`;
    return;
  }
  try {
    await navigator.clipboard.writeText(emailPreview.value);
    errorMessage.value = "";
    ElMessage.success("邮件正文已复制");
  } catch (error) {
    errorMessage.value = `复制正文失败：${error instanceof Error ? error.message : String(error)}`;
  }
}

async function copyEmailTitle() {
  if (!titleFieldAvailable.value) {
    errorMessage.value = "复制标题失败：请先选择含「应用系统名称」字段的 Word 模板";
    return;
  }
  if (missingEmailTitlePlaceholders.value.length > 0) {
    errorMessage.value = `复制标题失败：请填写 ${missingEmailTitlePlaceholders.value.join("、")}`;
    return;
  }
  try {
    await navigator.clipboard.writeText(emailTitle.value);
    errorMessage.value = "";
    ElMessage.success("邮件标题已复制");
  } catch (error) {
    errorMessage.value = `复制标题失败：${error instanceof Error ? error.message : String(error)}`;
  }
}

async function generateDocument() {
  if (missingWordPlaceholders.value.length > 0) {
    errorMessage.value = `生成测试报告失败：请填写 ${missingWordPlaceholders.value.join("、")}`;
    return;
  }
  generating.value = true;
  errorMessage.value = "";
  outputPath.value = "";
  try {
    const result = (await invokeToolByChannel("tool:test-email-assistant:generate-document", {
      templatePath: templatePath.value,
      values: { ...values },
    })) as TestEmailAssistantGenerateResult;
    outputPath.value = result.outputPath;
    ElMessage.success("Word 测试报告已生成");
  } catch (error) {
    const message = formatError(error);
    errorMessage.value = message;
    ElMessage.error(message);
  } finally {
    generating.value = false;
  }
}

async function revealOutput() {
  if (!outputPath.value) return;
  try {
    await invokeToolByChannel("tool:system:reveal-in-folder", { path: outputPath.value });
  } catch (error) {
    errorMessage.value = `打开所在位置失败：${error instanceof Error ? error.message : String(error)}`;
  }
}
</script>

<style scoped>
.test-email-assistant-panel {
  min-width: 0;
  padding: 2px 0 24px;
  color: var(--lc-text);
}

.section-heading,
.generate-row,
.output-result,
.placeholder-summary,
.output-copy,
.preview-actions,
.email-title-row {
  display: flex;
  align-items: center;
  min-width: 0;
}

.section-index {
  color: var(--el-color-primary);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.08em;
}

.generate-hint p {
  margin: 0;
  color: var(--el-text-color-secondary);
  font-size: 13px;
  line-height: 1.6;
}

.section-heading > :last-child,
.generate-row > .el-button,
.output-result > .el-button {
  flex: 0 0 auto;
}

.assistant-section {
  min-width: 0;
  padding: 18px 2px;
  border-top: 1px solid var(--lc-border);
}

.section-heading {
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 12px;
}

.section-heading > div {
  display: flex;
  align-items: baseline;
  gap: 9px;
  min-width: 0;
}

.section-heading h3 {
  margin: 0;
  font-size: 15px;
  line-height: 1.4;
}

.section-status,
.fields-count,
.suggested-name {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.template-path {
  width: 100%;
}

.placeholder-summary {
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 11px;
}

.summary-label,
.fields-heading {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.summary-label {
  margin-right: 4px;
}

.field-help,
.template-note {
  margin: 10px 0 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.5;
}

.email-template-toolbar,
.template-library-controls,
.template-library-actions,
.template-library-status {
  display: flex;
  align-items: center;
  min-width: 0;
}

.email-template-toolbar {
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 8px 12px;
  margin-bottom: 10px;
}

.template-library-controls {
  flex: 1 1 250px;
  gap: 9px;
}

.email-template-select {
  flex: 1 1 150px;
  min-width: 0;
}

.email-template-select :deep(.el-select__wrapper),
.email-template-select :deep(.el-select__selection),
.email-template-select :deep(.el-select__selected-item) {
  min-width: 0;
}

.email-template-select :deep(.el-select__selected-item) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.template-library-status {
  flex: 0 0 auto;
  gap: 6px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  white-space: nowrap;
}

.template-dirty-status {
  box-sizing: border-box;
  width: 58px;
  justify-content: center;
}

.template-library-actions {
  flex: 0 0 auto;
  gap: 6px;
}

.template-library-actions > .el-button + .el-button {
  margin-left: 0;
}

.assistant-workspace {
  display: grid;
  grid-template-columns: minmax(260px, 0.92fr) minmax(0, 1.08fr);
  min-width: 0;
}

.assistant-workspace > .assistant-section {
  min-width: 0;
}

.email-section {
  padding-right: 20px;
  border-right: 1px solid var(--lc-border);
}

.preview-section {
  padding-left: 20px;
}

.email-template-input :deep(textarea) {
  min-height: 150px;
  line-height: 1.6;
}

.fields-heading {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  margin: 18px 0 10px;
  font-weight: 600;
}

.fields-form :deep(.el-form-item) {
  margin-bottom: 12px;
}

.fields-form :deep(.el-form-item__label) {
  margin-bottom: 4px;
  line-height: 1.3;
  white-space: normal;
  overflow-wrap: anywhere;
}

.preview-actions {
  flex: 0 0 auto;
  gap: 8px;
}

.preview-actions > .el-button + .el-button {
  margin-left: 0;
}

.email-title-row {
  gap: 8px;
  margin-bottom: 10px;
  padding: 9px 12px;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-md);
  background: var(--lc-surface-1);
}

.email-title-label {
  flex: 0 0 auto;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.email-title-text {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  font-size: 13px;
  line-height: 1.5;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.email-preview {
  box-sizing: border-box;
  min-height: 230px;
  max-height: 430px;
  margin: 0;
  padding: 14px;
  overflow: auto;
  border: 1px solid var(--lc-border);
  border-radius: var(--lc-radius-md);
  background: var(--lc-surface-1);
  color: var(--lc-text);
  font-family: inherit;
  font-size: 13px;
  line-height: 1.7;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.validation-message {
  margin-top: 10px;
  color: var(--el-color-danger);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.preview-ready {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 10px;
  color: var(--el-color-success);
  font-size: 12px;
}

.word-generation {
  margin-top: 6px;
  padding-top: 16px;
  border-top: 1px solid var(--lc-border);
}

.generate-row {
  justify-content: space-between;
  gap: 18px;
}

.generate-hint {
  min-width: 0;
}

.output-result {
  justify-content: space-between;
  gap: 14px;
  margin-top: 16px;
  padding: 11px 12px;
  border: 1px solid var(--el-color-success-light-5);
  border-radius: var(--lc-radius-md);
  background: var(--el-color-success-light-9);
}

.output-copy {
  gap: 9px;
  min-width: 0;
  color: var(--el-color-success);
}

.output-copy > div {
  display: flex;
  flex-direction: column;
  min-width: 0;
  gap: 3px;
}

.output-copy span {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.assistant-error {
  margin: 14px 2px 0;
  padding: 10px 12px;
  border: 1px solid var(--el-color-danger-light-5);
  border-radius: var(--lc-radius-md);
  background: var(--el-color-danger-light-9);
  color: var(--el-color-danger);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

@media (max-width: 760px) {
  .generate-row,
  .output-result {
    align-items: stretch;
    flex-direction: column;
  }

  .generate-row > .el-button,
  .output-result > .el-button {
    width: 100%;
  }

  .email-template-toolbar {
    align-items: stretch;
    flex-direction: column;
  }

  .template-library-controls {
    flex: 0 1 auto;
    flex-wrap: wrap;
    width: 100%;
  }

  .email-template-select {
    flex-basis: 220px;
  }

  .template-library-actions {
    width: 100%;
  }

  .template-primary-action {
    flex: 1 1 120px;
  }

  .assistant-workspace {
    display: block;
  }

  .email-section {
    padding-right: 2px;
    border-right: 0;
  }

  .preview-section {
    padding-left: 2px;
  }

  .preview-actions {
    flex-wrap: wrap;
    justify-content: flex-end;
  }
}
</style>
