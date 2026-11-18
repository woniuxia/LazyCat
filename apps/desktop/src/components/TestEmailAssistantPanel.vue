<template>
  <section class="test-email-assistant-panel">
    <p v-if="errorMessage" class="assistant-error" role="alert">{{ errorMessage }}</p>

    <section class="assistant-section email-section" aria-labelledby="email-section-title">
      <div class="section-heading">
        <div>
          <h3 id="email-section-title">邮件</h3>
        </div>
        <div class="section-meta">
          <span>{{ paramsFieldCount }} 个字段</span>
          <el-button text :icon="Delete" :disabled="!hasValues" @click="clearValues">
            清空填写
          </el-button>
        </div>
      </div>

      <div class="email-workspace">
        <div class="template-column">
          <div class="column-heading">
            <span>邮件模板</span>
            <span class="template-status" :class="{ 'is-dirty': isEmailTemplateDirty }">
              <i class="status-dot" aria-hidden="true" />
              {{ isEmailTemplateDirty ? "未保存" : "已保存" }}
            </span>
          </div>
          <div class="template-toolbar">
            <el-select
              :model-value="activeEmailTemplateId"
              class="email-template-select"
              :disabled="templatePersistencePending"
              aria-label="选择邮件模板"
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
            <el-dropdown trigger="click" :disabled="templatePersistencePending">
              <el-button
                :icon="MoreFilled"
                aria-label="更多模板操作"
                :disabled="templatePersistencePending"
              />
              <template #dropdown>
                <el-dropdown-menu>
                  <el-dropdown-item
                    aria-label="另存为新模板"
                    :disabled="!emailTemplate.trim()"
                    @click="saveEmailTemplateAs"
                  >
                    另存为
                  </el-dropdown-item>
                  <el-dropdown-item
                    aria-label="重命名当前模板"
                    :disabled="!activeCustomEmailTemplate"
                    @click="renameEmailTemplate"
                  >
                    重命名
                  </el-dropdown-item>
                  <el-dropdown-item
                    aria-label="删除当前模板"
                    :disabled="!activeCustomEmailTemplate"
                    @click="deleteEmailTemplate"
                  >
                    删除
                  </el-dropdown-item>
                </el-dropdown-menu>
              </template>
            </el-dropdown>
            <el-button
              type="primary"
              :icon="Check"
              :disabled="!canSaveEmailTemplateChanges"
              @click="saveEmailTemplateChanges"
            >
              保存修改
            </el-button>
          </div>
          <el-input
            v-model="emailTemplate"
            type="textarea"
            :rows="9"
            :disabled="templatePersistencePending"
            resize="vertical"
            class="email-template-input"
            aria-label="邮件正文"
          />
          <div class="template-note">
            使用 &#123;&#123;占位符&#125;&#125; 语法，字段会随模板内容自动更新。
          </div>
        </div>

        <div class="params-column">
          <div class="column-heading">
            <span>参数</span>
            <span class="fields-count">{{ paramsFieldCount }} 项</span>
          </div>
          <el-form label-position="top" class="fields-form">
            <el-form-item label="系统名">
              <el-input
                v-model="systemName"
                aria-label="系统名"
                :disabled="templatePersistencePending"
                clearable
              />
            </el-form-item>
            <el-form-item label="称呼">
              <el-input
                v-model="salutation"
                aria-label="称呼"
                :disabled="templatePersistencePending"
                clearable
              />
            </el-form-item>
            <el-form-item v-for="name in fillablePlaceholders" :key="name" :label="name" required>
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

        <div class="preview-column">
          <div class="column-heading">
            <span>预览</span>
          </div>
          <div class="email-title-row">
            <span class="email-title-label">邮件标题</span>
            <span class="email-title-text" :title="emailTitle">{{ emailTitle }}</span>
          </div>
          <div class="preview-wrap">
            <pre class="email-preview" aria-label="邮件正文预览">{{ emailPreview }}</pre>
            <div class="preview-float">
              <el-button
                :icon="DocumentCopy"
                :disabled="!canCopyEmailTitle"
                @click="copyEmailTitle"
              >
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
          <div v-if="missingEmailPlaceholders.length > 0" class="validation-message" role="alert">
            复制前请填写：{{ missingEmailPlaceholders.join("、") }}
          </div>
          <div v-else class="preview-ready">
            <el-icon><CircleCheck /></el-icon>
            邮件字段已填写完整，可复制正文
          </div>

          <section class="word-block" aria-labelledby="word-section-title">
            <div class="word-block-heading">
              <h4 id="word-section-title">Word 测试报告</h4>
              <span v-if="templatePath" class="section-status">已检查</span>
            </div>
            <div class="word-toolbar">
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
              <el-button
                type="primary"
                :icon="DocumentAdd"
                :loading="generating"
                :disabled="!canGenerateDocument"
                @click="generateDocument"
              >
                生成 Word 测试报告
              </el-button>
            </div>
            <div v-if="wordPlaceholders.length > 0" class="placeholder-summary">
              <span class="summary-label">已识别字段</span>
              <el-tag v-for="name in wordPlaceholders" :key="name" size="small" effect="plain">
                {{ name }}
              </el-tag>
            </div>
            <template v-if="templatePath">
              <div v-if="missingSystemName" class="validation-message" role="alert">
                生成前请在参数中填写系统名
              </div>
              <div v-else-if="missingWordSalutation" class="validation-message" role="alert">
                生成前请在参数中填写称呼
              </div>
              <div
                v-else-if="missingWordPlaceholders.length > 0"
                class="validation-message"
                role="alert"
              >
                生成前请填写：{{ missingWordPlaceholders.join("、") }}
              </div>
            </template>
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
          </section>
        </div>
      </div>
    </section>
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
  FolderOpened,
  MoreFilled,
  Refresh,
} from "@element-plus/icons-vue";
import { ElMessage, ElMessageBox } from "element-plus";
import { invokeToolByChannel } from "../bridge/tauri";
import type { TestEmailAssistantGenerateResult, TestEmailAssistantInspectResult } from "../types";
import {
  BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
  DEFAULT_TEST_EMAIL_TEMPLATE,
  SALUTATION_PLACEHOLDER,
  SYSTEM_NAME_PLACEHOLDER,
  type TestEmailBodyTemplate,
  extractPlaceholders,
  getFillablePlaceholders,
  getMissingPlaceholders,
  hasTestEmailTemplateNameConflict,
  isMultilineFieldName,
  isTemplateOwnedPlaceholder,
  normalizeTestEmailBodyTemplates,
  renderEmailTemplate,
  renderEmailTitle,
} from "../utils/testEmailAssistant";

const LAST_EMAIL_TEMPLATE_ID_SETTING_KEY = "test-email-assistant:last-email-template-id";

interface EmailTemplateSnapshot {
  content: string;
  systemName: string;
  salutation: string;
}

const templatePath = ref("");
const wordPlaceholders = ref<string[]>([]);
const emailTemplate = ref(DEFAULT_TEST_EMAIL_TEMPLATE);
const builtinEmailTemplate = ref<TestEmailBodyTemplate>({
  id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  name: BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
  content: DEFAULT_TEST_EMAIL_TEMPLATE,
  systemName: "",
  salutation: "",
});
const customEmailTemplates = ref<TestEmailBodyTemplate[]>([]);
const activeEmailTemplateId = ref(BUILTIN_TEST_EMAIL_TEMPLATE_ID);
const loadedEmailTemplate = ref<EmailTemplateSnapshot>({
  content: DEFAULT_TEST_EMAIL_TEMPLATE,
  systemName: "",
  salutation: "",
});
const templatePersistencePending = ref(true);
const values = reactive<Record<string, string>>({
  [SYSTEM_NAME_PLACEHOLDER]: "",
  [SALUTATION_PLACEHOLDER]: "",
});
const inspecting = ref(false);
const generating = ref(false);
const outputPath = ref("");
const errorMessage = ref("");

const systemName = computed({
  get: () => values[SYSTEM_NAME_PLACEHOLDER] ?? "",
  set: (value: string) => {
    values[SYSTEM_NAME_PLACEHOLDER] = value;
  },
});
const salutation = computed({
  get: () => values[SALUTATION_PLACEHOLDER] ?? "",
  set: (value: string) => {
    values[SALUTATION_PLACEHOLDER] = value;
  },
});

const emailPlaceholders = computed(() => extractPlaceholders(emailTemplate.value));
const fillablePlaceholders = computed(() =>
  getFillablePlaceholders(wordPlaceholders.value, emailPlaceholders.value),
);
const paramsFieldCount = computed(() => fillablePlaceholders.value.length + 2);
const missingEmailPlaceholders = computed(() =>
  getMissingPlaceholders(emailPlaceholders.value, values),
);
const missingWordPlaceholders = computed(() =>
  getMissingPlaceholders(
    wordPlaceholders.value.filter((name) => !isTemplateOwnedPlaceholder(name)),
    values,
  ),
);
const missingSystemName = computed(() => !systemName.value.trim());
const missingWordSalutation = computed(
  () => wordPlaceholders.value.includes(SALUTATION_PLACEHOLDER) && !salutation.value.trim(),
);
const emailPreview = computed(() => renderEmailTemplate(emailTemplate.value, values));
const emailTitle = computed(() => renderEmailTitle(values));
const canCopyEmailTitle = computed(() => !missingSystemName.value);
const canGenerateDocument = computed(
  () =>
    !!templatePath.value &&
    wordPlaceholders.value.length > 0 &&
    !missingSystemName.value &&
    !missingWordSalutation.value &&
    missingWordPlaceholders.value.length === 0,
);
const hasValues = computed(() =>
  fillablePlaceholders.value.some((name) => (values[name] ?? "").length > 0),
);
const isEmailTemplateDirty = computed(
  () =>
    emailTemplate.value !== loadedEmailTemplate.value.content ||
    systemName.value.trim() !== loadedEmailTemplate.value.systemName ||
    salutation.value.trim() !== loadedEmailTemplate.value.salutation,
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
  fillablePlaceholders,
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
  if (!template) throw new Error(`找不到邮件模板：${id}`);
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

/** A blank preset never erases what the user typed; a filled one takes over the field. */
function applyPresetValue(name: string, value: string) {
  if (value.trim()) values[name] = value;
}

function applyEmailTemplate(template: TestEmailBodyTemplate, clearError = true) {
  activeEmailTemplateId.value = template.id;
  loadedEmailTemplate.value = {
    content: template.content,
    systemName: template.systemName,
    salutation: template.salutation,
  };
  emailTemplate.value = template.content;
  applyPresetValue(SYSTEM_NAME_PLACEHOLDER, template.systemName);
  applyPresetValue(SALUTATION_PLACEHOLDER, template.salutation);
  if (clearError) errorMessage.value = "";
}

function replaceEmailTemplate(template: TestEmailBodyTemplate) {
  if (template.id === BUILTIN_TEST_EMAIL_TEMPLATE_ID) {
    builtinEmailTemplate.value = template;
    return;
  }
  customEmailTemplates.value = customEmailTemplates.value.map((item) =>
    item.id === template.id ? template : item,
  );
}

async function selectEmailTemplate(id: string) {
  if (templatePersistencePending.value || id === activeEmailTemplateId.value) return;

  let template: TestEmailBodyTemplate;
  try {
    template = findEmailTemplateById(id);
  } catch (error) {
    errorMessage.value = `切换邮件模板失败：${formatError(error)}`;
    return;
  }

  if (isEmailTemplateDirty.value) {
    try {
      await ElMessageBox.confirm("当前邮件模板尚未保存，切换模板会丢失这些修改。", "切换邮件模板", {
        type: "warning",
        confirmButtonText: "放弃修改并切换",
        cancelButtonText: "继续编辑",
      });
    } catch (error) {
      if (isMessageBoxCancellation(error)) return;
      errorMessage.value = `切换邮件模板失败：${formatError(error)}`;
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
    errorMessage.value = `加载邮件模板失败：${formatError(error)}`;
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
    const restoreError = `恢复上次邮件模板失败：${formatError(error)}`;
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
    errorMessage.value = `保存上次邮件模板失败：${formatError(error)}`;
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
    errorMessage.value = "另存邮件模板失败：正文不能为空";
    return;
  }

  let name: string;
  try {
    const result = await ElMessageBox.prompt("输入新模板名称", "另存邮件模板", {
      confirmButtonText: "保存",
      cancelButtonText: "取消",
      inputPlaceholder: "模板名称",
      inputValidator: (value) => validateEmailTemplateName(value),
    });
    name = result.value.trim();
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `另存邮件模板失败：${formatError(error)}`;
    return;
  }

  const validationResult = validateEmailTemplateName(name);
  if (validationResult !== true) {
    errorMessage.value = `另存邮件模板失败：${validationResult}`;
    return;
  }

  const newTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:create-email-template", {
        name,
        content: emailTemplate.value,
        systemName: systemName.value.trim(),
        salutation: salutation.value.trim(),
      })) as TestEmailBodyTemplate,
    "另存邮件模板失败",
  );
  if (!newTemplate) return;

  customEmailTemplates.value = [...customEmailTemplates.value, newTemplate];
  applyEmailTemplate(newTemplate);
  await persistLastEmailTemplateSelection(newTemplate.id);
  ElMessage.success("邮件模板已保存");
}

async function saveEmailTemplateChanges() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveEmailTemplate("保存邮件模板");
  if (!currentTemplate) return;
  if (!emailTemplate.value.trim()) {
    errorMessage.value = "保存邮件模板失败：正文不能为空";
    return;
  }
  if (!isEmailTemplateDirty.value) return;

  const savedTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:update-email-template", {
        id: currentTemplate.id,
        name: currentTemplate.name,
        content: emailTemplate.value,
        systemName: systemName.value.trim(),
        salutation: salutation.value.trim(),
      })) as TestEmailBodyTemplate,
    "保存邮件模板失败",
  );
  if (!savedTemplate) return;

  replaceEmailTemplate(savedTemplate);
  loadedEmailTemplate.value = {
    content: savedTemplate.content,
    systemName: savedTemplate.systemName,
    salutation: savedTemplate.salutation,
  };
  values[SYSTEM_NAME_PLACEHOLDER] = savedTemplate.systemName;
  values[SALUTATION_PLACEHOLDER] = savedTemplate.salutation;
  errorMessage.value = "";
  ElMessage.success("邮件模板修改已保存");
}

async function renameEmailTemplate() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveCustomEmailTemplate("重命名邮件模板");
  if (!currentTemplate) return;

  let name: string;
  try {
    const result = await ElMessageBox.prompt("输入新的模板名称", "重命名邮件模板", {
      inputValue: currentTemplate.name,
      confirmButtonText: "保存",
      cancelButtonText: "取消",
      inputValidator: (value) => validateEmailTemplateName(value, currentTemplate.id),
    });
    name = result.value.trim();
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `重命名邮件模板失败：${formatError(error)}`;
    return;
  }

  const validationResult = validateEmailTemplateName(name, currentTemplate.id);
  if (validationResult !== true) {
    errorMessage.value = `重命名邮件模板失败：${validationResult}`;
    return;
  }
  if (name === currentTemplate.name) return;

  const savedTemplate = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:update-email-template", {
        id: currentTemplate.id,
        name,
        content: currentTemplate.content,
        systemName: currentTemplate.systemName,
        salutation: currentTemplate.salutation,
      })) as TestEmailBodyTemplate,
    "重命名邮件模板失败",
  );
  if (!savedTemplate) return;

  replaceEmailTemplate(savedTemplate);
  errorMessage.value = "";
  ElMessage.success("邮件模板已重命名");
}

async function deleteEmailTemplate() {
  if (templatePersistencePending.value) return;
  const currentTemplate = requireActiveCustomEmailTemplate("删除邮件模板");
  if (!currentTemplate) return;

  const message = isEmailTemplateDirty.value
    ? `确定删除“${currentTemplate.name}”吗？当前未保存的修改也会丢失。`
    : `确定删除“${currentTemplate.name}”吗？删除后无法恢复。`;
  try {
    await ElMessageBox.confirm(message, "删除邮件模板", {
      type: "warning",
      confirmButtonText: "删除",
      cancelButtonText: "取消",
    });
  } catch (error) {
    if (isMessageBoxCancellation(error)) return;
    errorMessage.value = `删除邮件模板失败：${formatError(error)}`;
    return;
  }

  const deleted = await persistEmailTemplateChange(
    async () =>
      (await invokeToolByChannel("tool:test-email-assistant:delete-email-template", {
        id: currentTemplate.id,
      })) as { ok: boolean },
    "删除邮件模板失败",
  );
  if (!deleted) return;

  customEmailTemplates.value = customEmailTemplates.value.filter(
    (template) => template.id !== currentTemplate.id,
  );
  applyEmailTemplate(findEmailTemplateById(BUILTIN_TEST_EMAIL_TEMPLATE_ID));
  await persistLastEmailTemplateSelection(BUILTIN_TEST_EMAIL_TEMPLATE_ID);
  ElMessage.success("邮件模板已删除");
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

/** Clears per-report fields only; the template presets stay so the next report starts ready. */
function clearValues() {
  for (const name of fillablePlaceholders.value) values[name] = "";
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
  if (missingSystemName.value) {
    errorMessage.value = "复制标题失败：请先在上方参数中填写系统名";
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
  if (missingSystemName.value) {
    errorMessage.value = "生成测试报告失败：请先在参数中填写系统名";
    return;
  }
  if (missingWordSalutation.value) {
    errorMessage.value = "生成测试报告失败：请先在参数中填写称呼";
    return;
  }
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

.placeholder-summary,
.output-result,
.output-copy,
.section-meta,
.section-heading {
  display: flex;
  align-items: center;
  min-width: 0;
}

.assistant-section {
  min-width: 0;
  padding: 18px 2px;
  border-top: 1px solid var(--lc-border);
}

.column-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 10px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-weight: 600;
}

.column-heading .fields-count {
  font-weight: 400;
}

.template-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-weight: 400;
}

.template-status .status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--el-color-success);
  box-shadow: 0 0 0 3px rgba(52, 211, 153, 0.16);
}

.template-status.is-dirty {
  color: var(--el-color-warning);
}

.template-status.is-dirty .status-dot {
  background: var(--el-color-warning);
  box-shadow: 0 0 0 3px rgba(251, 191, 36, 0.16);
}

.template-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 10px;
}

.template-toolbar > .el-button + .el-button {
  margin-left: 0;
}

.email-template-select {
  flex: 1 1 120px;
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

.email-template-input {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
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

.section-meta {
  flex: 0 0 auto;
  gap: 10px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.section-status,
.fields-count {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.template-path {
  flex: 1 1 auto;
  min-width: 0;
}

.placeholder-summary {
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 11px;
}

.summary-label {
  margin-right: 4px;
}

.template-note {
  margin: 10px 0 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.5;
}

.email-workspace {
  display: grid;
  grid-template-columns: minmax(0, 1.08fr) minmax(0, 0.92fr) minmax(0, 1fr);
  min-width: 0;
}

.template-column,
.params-column,
.preview-column {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.params-column,
.preview-column {
  margin-left: 18px;
  padding-left: 18px;
  border-left: 1px solid var(--lc-border);
}

.email-template-input :deep(textarea) {
  flex: 1 1 auto;
  min-height: 200px;
  line-height: 1.6;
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

.email-title-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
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
  flex: 1 1 auto;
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

.preview-wrap {
  position: relative;
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  min-height: 0;
}

.preview-wrap > .email-preview {
  padding-bottom: 48px;
}

.preview-float {
  position: absolute;
  right: 10px;
  bottom: 10px;
  display: flex;
  gap: 6px;
  padding: 4px;
  border-radius: var(--lc-radius-sm);
  background: rgba(255, 255, 255, 0.92);
  box-shadow: var(--lc-shadow-sm);
  opacity: 0.7;
  transition: opacity var(--lc-duration) var(--lc-ease);
}

.preview-wrap:hover .preview-float,
.preview-float:focus-within {
  opacity: 1;
}

.preview-float > .el-button + .el-button {
  margin-left: 0;
}

.preview-float :deep(.el-button) {
  height: 28px;
  padding: 0 10px;
  font-size: 12px;
}

.word-toolbar {
  display: flex;
  align-items: stretch;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.word-toolbar > .el-button {
  width: 100%;
}

.word-block {
  display: flex;
  flex-direction: column;
  min-width: 0;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--lc-border);
}

.word-block-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 10px;
}

.word-block-heading h4 {
  margin: 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-weight: 600;
}

.output-result > .el-button {
  flex: 0 0 auto;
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

@media (max-width: 1180px) {
  .email-workspace {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }

  .preview-column {
    grid-column: 1 / -1;
    margin-top: 16px;
    margin-left: 0;
    padding-top: 16px;
    padding-left: 0;
    border-top: 1px solid var(--lc-border);
    border-left: 0;
  }
}

@media (max-width: 760px) {
  .output-result {
    align-items: stretch;
    flex-direction: column;
  }

  .output-result > .el-button {
    width: 100%;
  }

  .email-workspace {
    display: block;
  }

  .params-column {
    margin-top: 16px;
    margin-left: 0;
    padding-top: 16px;
    padding-left: 0;
    border-top: 1px solid var(--lc-border);
    border-left: 0;
  }

  .template-toolbar .email-template-select {
    flex: 1 1 100%;
  }

  .preview-column {
    margin-top: 16px;
    margin-left: 0;
    padding-top: 16px;
    padding-left: 0;
    border-top: 1px solid var(--lc-border);
    border-left: 0;
  }

  .preview-float {
    opacity: 1;
  }
}
</style>
