// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createRenderer, defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ElMessage, ElMessageBox } from "element-plus";
import {
  BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  DEFAULT_TEST_EMAIL_TEMPLATE,
} from "../utils/testEmailAssistant";

const dialogHarness = vi.hoisted(() => ({
  open: vi.fn(),
}));
const bridgeHarness = vi.hoisted(() => ({
  invokeToolByChannel: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => dialogHarness);
vi.mock("../bridge/tauri", () => bridgeHarness);

interface HostNode {
  type: string;
  text: string;
  props: Record<string, unknown>;
  children: HostNode[];
  parent: HostNode | null;
}

function hostNode(type: string, text = ""): HostNode {
  return { type, text, props: {}, children: [], parent: null };
}

function createPanelRenderer() {
  return createRenderer<HostNode, HostNode>({
    patchProp(node, key, _previous, value) {
      node.props[key] = value;
    },
    insert(node, parent, anchor) {
      node.parent = parent;
      const index = anchor ? parent.children.indexOf(anchor) : -1;
      if (index >= 0) parent.children.splice(index, 0, node);
      else parent.children.push(node);
    },
    remove(node) {
      const index = node.parent?.children.indexOf(node) ?? -1;
      if (index >= 0) node.parent?.children.splice(index, 1);
      node.parent = null;
    },
    createElement: (type) => hostNode(type),
    createText: (text) => hostNode("#text", text),
    createComment: (text) => hostNode("#comment", text),
    setText(node, text) {
      node.text = text;
    },
    setElementText(node, text) {
      node.text = text;
      node.children = [];
    },
    parentNode: (node) => node.parent,
    nextSibling(node) {
      const siblings = node.parent?.children ?? [];
      const index = siblings.indexOf(node);
      return index >= 0 ? (siblings[index + 1] ?? null) : null;
    },
    setScopeId() {},
    insertStaticContent(content, parent, anchor) {
      const node = hostNode("#static", content);
      node.parent = parent;
      const index = anchor ? parent.children.indexOf(anchor) : -1;
      if (index >= 0) parent.children.splice(index, 0, node);
      else parent.children.push(node);
      return [node, node];
    },
  });
}

function registerElementStubs(
  app: ReturnType<ReturnType<typeof createPanelRenderer>["createApp"]>,
) {
  const generic = defineComponent({
    inheritAttrs: false,
    setup(_props, { attrs, slots }) {
      return () =>
        h(
          "div",
          attrs,
          Object.values(slots).flatMap((slot) => slot?.() ?? []),
        );
    },
  });
  for (const name of [
    "el-select",
    "el-option",
    "el-input",
    "el-tag",
    "el-tooltip",
    "el-form",
    "el-form-item",
    "el-empty",
    "el-icon",
  ]) {
    app.component(name, generic);
  }
  app.component(
    "el-button",
    defineComponent({
      inheritAttrs: false,
      setup(_props, { attrs, slots }) {
        return () => h("button", attrs, slots.default?.());
      },
    }),
  );
}

function nodeText(node: HostNode): string {
  return `${node.text}${node.children.map(nodeText).join("")}`;
}

function findNode(root: HostNode, predicate: (node: HostNode) => boolean): HostNode | null {
  let result: HostNode | null = null;
  const visit = (node: HostNode) => {
    if (!result && predicate(node)) result = node;
    node.children.forEach(visit);
  };
  visit(root);
  return result;
}

function findNodes(root: HostNode, predicate: (node: HostNode) => boolean): HostNode[] {
  const results: HostNode[] = [];
  const visit = (node: HostNode) => {
    if (predicate(node)) results.push(node);
    node.children.forEach(visit);
  };
  visit(root);
  return results;
}

function hasAncestor(node: HostNode | null, predicate: (ancestor: HostNode) => boolean): boolean {
  let ancestor = node?.parent ?? null;
  while (ancestor) {
    if (predicate(ancestor)) return true;
    ancestor = ancestor.parent;
  }
  return false;
}

function findButton(root: HostNode, text: string): HostNode | null {
  return findNode(root, (node) => node.type === "button" && nodeText(node).trim() === text);
}

function findButtonByAriaLabel(root: HostNode, label: string): HostNode | null {
  return findNode(root, (node) => node.type === "button" && node.props["aria-label"] === label);
}

function findNodeByAriaLabel(root: HostNode, label: string): HostNode | null {
  return findNode(root, (node) => node.props["aria-label"] === label);
}

function modelValue(node: HostNode | null): unknown {
  if (!node) return undefined;
  return "modelValue" in node.props ? node.props.modelValue : node.props["model-value"];
}

async function flushPanel(): Promise<void> {
  for (let index = 0; index < 8; index += 1) {
    await Promise.resolve();
    await nextTick();
  }
}

function stubClipboardWriteText() {
  const original = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  const writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  return {
    writeText,
    restore() {
      if (original) Object.defineProperty(navigator, "clipboard", original);
      else Reflect.deleteProperty(navigator, "clipboard");
    },
  };
}

interface MountPanelOptions {
  restoredTemplate?: unknown;
  restoreError?: Error;
  lastEmailTemplateId?: unknown;
  settingsGetError?: Error;
  settingsSetError?: Error;
}

async function mountPanel(templates: unknown[], options: MountPanelOptions = {}) {
  bridgeHarness.invokeToolByChannel.mockImplementation(
    (channel: string, payload: Record<string, unknown>) => {
      if (channel === "tool:test-email-assistant:list-email-templates") {
        return Promise.resolve(templates);
      }
      if (channel === "tool:settings:get") {
        return options.settingsGetError
          ? Promise.reject(options.settingsGetError)
          : Promise.resolve(
              options.lastEmailTemplateId === undefined
                ? null
                : { value: options.lastEmailTemplateId },
            );
      }
      if (channel === "tool:settings:set") {
        return options.settingsSetError
          ? Promise.reject(options.settingsSetError)
          : Promise.resolve({ ok: true });
      }
      if (channel === "tool:test-email-assistant:restore-last-word-template") {
        return options.restoreError
          ? Promise.reject(options.restoreError)
          : Promise.resolve(options.restoredTemplate ?? null);
      }
      if (channel === "tool:test-email-assistant:create-email-template") {
        return Promise.resolve({ id: "custom-created", ...payload });
      }
      if (channel === "tool:test-email-assistant:update-email-template") {
        return Promise.resolve(payload);
      }
      if (channel === "tool:test-email-assistant:delete-email-template") {
        return Promise.resolve({ ok: true });
      }
      return Promise.resolve({});
    },
  );
  const { default: TestEmailAssistantPanel } = await import("./TestEmailAssistantPanel.vue");
  const renderer = createPanelRenderer();
  const root = hostNode("root");
  const app = renderer.createApp(TestEmailAssistantPanel);
  registerElementStubs(app);
  app.mount(root);
  await flushPanel();
  return { app, root };
}

const storedTemplates = [
  { id: "custom-one", name: "模板一", content: "自定义正文一" },
  { id: "custom-two", name: "模板二", content: "自定义正文二" },
];

beforeEach(() => {
  dialogHarness.open.mockReset();
  bridgeHarness.invokeToolByChannel.mockReset();
});

afterEach(() => {
  vi.restoreAllMocks();
});

const source = readFileSync(
  resolve(process.cwd(), "src/components/TestEmailAssistantPanel.vue"),
  "utf8",
);

describe("TestEmailAssistantPanel source structure", () => {
  it("starts with the Word template section without a duplicate assistant header", () => {
    expect(source).not.toContain('class="assistant-header"');
    expect(source).not.toContain('aria-labelledby="test-email-assistant-title"');
  });

  it("supports template inspection, dynamic fields, and the two output actions", () => {
    expect(source).toContain("tool:test-email-assistant:inspect-template");
    expect(source).toContain("tool:test-email-assistant:restore-last-word-template");
    expect(source).toContain("tool:test-email-assistant:generate-document");
    expect(source).toContain('v-for="name in wordPlaceholders"');
    expect(source).toContain('v-for="name in emailOnlyPlaceholders"');
    expect(source).toContain("!wordPlaceholders.value.includes(name)");
    expect(source).not.toContain('class="assistant-section generate-section"');
    expect(source).toContain("isMultilineFieldName(name)");
    expect(source).toContain(':autosize="isMultilineFieldName(name)');
    expect(source).toContain("navigator.clipboard.writeText(emailPreview.value)");
    expect(source).toContain("tool:system:reveal-in-folder");
    expect(source).toContain(
      '<p v-if="errorMessage" class="assistant-error" role="alert">{{ errorMessage }}</p>',
    );
    expect(source).toContain("ElMessage.error(message)");
    const errorPosition = source.indexOf(
      '<p v-if="errorMessage" class="assistant-error" role="alert">',
    );
    const generationPosition = source.indexOf('<div class="word-generation">');
    const workspacePosition = source.indexOf('<div class="assistant-workspace">');
    expect(errorPosition).toBeGreaterThan(generationPosition);
    expect(errorPosition).toBeLessThan(workspacePosition);
  });

  it("keeps cancellation quiet and exposes real failures", () => {
    expect(source).toContain("if (!selected) return");
    expect(source).toContain(
      "errorMessage.value = error instanceof Error ? error.message : String(error)",
    );
    expect(source).toContain('error === "cancel" || error === "close"');
    expect(source).toContain('role="alert"');
  });

  it("persists custom email templates through dedicated SQLite CRUD channels", () => {
    expect(source).toContain("tool:test-email-assistant:list-email-templates");
    expect(source).toContain("tool:test-email-assistant:create-email-template");
    expect(source).toContain("tool:test-email-assistant:update-email-template");
    expect(source).toContain("tool:test-email-assistant:delete-email-template");
    expect(source).toContain("normalizeTestEmailBodyTemplates");
    expect(source).not.toContain("test-email-assistant:email-templates:v1");
    expect(source).not.toContain("useSettings");
  });

  it("uses a controlled selector and exposes explicit template commands", () => {
    expect(source).toContain(':model-value="activeEmailTemplateId"');
    expect(source).toContain('@change="selectEmailTemplate"');
    expect(source).not.toContain('v-model="activeEmailTemplateId"');
    expect(source).toContain(':label="builtinEmailTemplate.name"');
    expect(source).toContain('v-for="template in customEmailTemplates"');
    expect(source).toContain("另存为");
    expect(source).toContain("保存修改");
    expect(source).toContain('aria-label="重命名当前模板"');
    expect(source).toContain('aria-label="删除当前模板"');
  });

  it("protects dirty content and commits local template state only after persistence", () => {
    expect(source).toContain("emailTemplate.value !== loadedEmailTemplateContent.value");
    expect(source).toContain("当前邮件正文尚未保存，切换模板会丢失这些修改");
    expect(source).toContain("当前未保存的正文修改也会丢失");
    expect(source).toContain("persistEmailTemplateChange");
    expect(source).toContain("customEmailTemplates.value = customEmailTemplates.value.map");
    expect(source).toContain(
      "applyEmailTemplate(findEmailTemplateById(BUILTIN_TEST_EMAIL_TEMPLATE_ID))",
    );
    expect(source).toContain(':disabled="templatePersistencePending"');
  });

  it("only adds newly visible fields and keeps hidden values in the session", () => {
    expect(source).toContain('if (!(name in values)) values[name] = "";');
    expect(source).not.toContain("delete values");
  });

  it("leaves output naming to the backend and shows the generated path", () => {
    expect(source).not.toContain("建议文件名");
    expect(source).not.toContain("buildSuggestedDocumentFileName");
    expect(source).toContain(':title="outputPath"');
  });

  it("uses compact responsive layout with long-content wrapping", () => {
    expect(source).toContain("overflow-wrap: anywhere");
    expect(source).toContain("@media (max-width: 760px)");
    expect(source).toContain("grid-template-columns: minmax(260px, 0.92fr) minmax(0, 1.08fr)");
    expect(source).toContain(".email-template-toolbar");
    expect(source).toContain(".template-library-actions");
    expect(source).toContain("flex-basis: 220px");
    expect(source).toContain("text-overflow: ellipsis");
  });

  it("derives the email title from the shared system name and copies it on its own", () => {
    expect(source).toContain("navigator.clipboard.writeText(emailTitle.value)");
    expect(source).toContain(':disabled="!canCopyEmailTitle"');
    expect(source).toContain(
      "EMAIL_TITLE_PLACEHOLDERS.every((name) => allPlaceholders.value.includes(name))",
    );
    expect(source).toContain("复制标题前请先选择含「应用系统名称」字段的 Word 模板");
    expect(source).toContain("missingEmailTitlePlaceholders.join");
    expect(source).toContain(':title="emailTitle"');
    expect(source).toContain(".email-title-text");
  });
});

describe("TestEmailAssistantPanel shared field placement", () => {
  it("restores the last Word template and its fields when the panel opens", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["应用系统名称", "功能需求内容"],
      },
    });

    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith(
      "tool:test-email-assistant:restore-last-word-template",
      {},
    );
    expect(
      modelValue(
        findNode(root, (node) => String(node.props.class ?? "").includes("template-path")),
      ),
    ).toBe("C:\\reports\\last-template.docx");
    expect(findNodeByAriaLabel(root, "应用系统名称")).not.toBeNull();
    expect(findNodes(root, (node) => node.props["aria-label"] === "功能需求内容")).toHaveLength(1);
    app.unmount();
  });

  it("exposes restore failures instead of silently falling back to an empty template", async () => {
    const { app, root } = await mountPanel([], {
      restoreError: new Error("模板文件不存在"),
    });

    expect(nodeText(root)).toContain("恢复上次 Word 模板失败：模板文件不存在");
    expect(modelValue(findNode(root, (node) => node.props.class === "template-path"))).toBe("");
    app.unmount();
  });

  it("shows shared fields once in the Word section and reuses their values in email preview", async () => {
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    dialogHarness.open.mockResolvedValue("C:\\reports\\template.docx");
    const { app, root } = await mountPanel([]);
    bridgeHarness.invokeToolByChannel.mockImplementation((channel: string) => {
      if (channel === "tool:test-email-assistant:inspect-template") {
        return Promise.resolve({
          templatePath: "C:\\reports\\template.docx",
          placeholders: ["称呼", "测试结论"],
        });
      }
      return Promise.resolve({});
    });

    await (findButton(root, "选择")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const sharedInputs = findNodes(root, (node) => node.props["aria-label"] === "称呼");
    expect(sharedInputs).toHaveLength(1);
    expect(
      hasAncestor(sharedInputs[0] ?? null, (node) =>
        String(node.props.class ?? "").includes("template-section"),
      ),
    ).toBe(true);
    expect(findNodeByAriaLabel(root, "功能需求内容")).not.toBeNull();
    expect(
      hasAncestor(findButton(root, "生成 Word 测试报告"), (node) =>
        String(node.props.class ?? "").includes("template-section"),
      ),
    ).toBe(true);

    (sharedInputs[0]?.props["onUpdate:modelValue"] as (value: string) => void)("测试同学");
    await flushPanel();

    expect(nodeText(findNodeByAriaLabel(root, "邮件正文预览") as HostNode)).toContain("测试同学：");
    app.unmount();
  });
});

describe("TestEmailAssistantPanel template library behavior", () => {
  it("restores the last existing custom email template", async () => {
    const { app, root } = await mountPanel(storedTemplates, {
      lastEmailTemplateId: "custom-two",
    });

    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith("tool:settings:get", {
      key: "test-email-assistant:last-email-template-id",
    });
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-two");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("自定义正文二");
    app.unmount();
  });

  it("falls back to the built-in email template for a missing saved template", async () => {
    const { app, root } = await mountPanel(storedTemplates, {
      lastEmailTemplateId: "custom-missing",
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["应用系统名称"],
      },
    });

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe(DEFAULT_TEST_EMAIL_TEMPLATE);
    expect(modelValue(findNode(root, (node) => node.props.class === "template-path"))).toBe(
      "C:\\reports\\last-template.docx",
    );
    expect(nodeText(root)).not.toContain("恢复上次邮件正文模板失败");
    app.unmount();
  });

  it("loads and saves customized default email template content", async () => {
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel([
      {
        id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
        name: "默认模板",
        content: "已保存的默认正文 {{称呼}}",
      },
      ...storedTemplates,
    ]);

    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("已保存的默认正文 {{称呼}}");

    const emailInput = findNodeByAriaLabel(root, "邮件正文模板");
    (emailInput?.props["onUpdate:modelValue"] as (value: string) => void)(
      "更新后的默认正文 {{称呼}}",
    );
    await flushPanel();

    expect(findButton(root, "保存修改")?.props.disabled).toBe(false);
    await (findButton(root, "保存修改")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith(
      "tool:test-email-assistant:update-email-template",
      {
        id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
        name: "默认模板",
        content: "更新后的默认正文 {{称呼}}",
      },
    );
    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(nodeText(root)).toContain("无修改");
    expect(success).toHaveBeenCalledWith("邮件正文模板修改已保存");
    app.unmount();
  });

  it("keeps settings restore failures visible while restoring the Word template", async () => {
    const { app, root } = await mountPanel([], {
      settingsGetError: new Error("设置读取失败"),
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["应用系统名称"],
      },
    });

    expect(nodeText(root)).toContain("恢复上次邮件正文模板失败：设置读取失败");
    expect(modelValue(findNode(root, (node) => node.props.class === "template-path"))).toBe(
      "C:\\reports\\last-template.docx",
    );
    app.unmount();
  });

  it("persists a successfully selected custom email template", async () => {
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件正文模板")?.props.onChange as (
        value: string,
      ) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith("tool:settings:set", {
      key: "test-email-assistant:last-email-template-id",
      value: "custom-one",
    });
    app.unmount();
  });

  it("keeps the selected template and exposes settings write failures", async () => {
    const { app, root } = await mountPanel(storedTemplates, {
      settingsSetError: new Error("设置写入失败"),
    });

    await (
      findNodeByAriaLabel(root, "选择邮件正文模板")?.props.onChange as (
        value: string,
      ) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-one");
    expect(nodeText(root)).toContain("保存上次邮件正文模板失败：设置写入失败");
    app.unmount();
  });

  it("loads custom templates and protects a dirty draft before switching", async () => {
    const confirm = vi
      .spyOn(ElMessageBox, "confirm")
      .mockRejectedValueOnce("cancel")
      .mockResolvedValueOnce("confirm" as never);
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);

    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith(
      "tool:test-email-assistant:list-email-templates",
      {},
    );
    expect(findNode(root, (node) => node.props.value === "custom-one")?.props.label).toBe("模板一");
    expect(findNode(root, (node) => node.props.value === "custom-two")?.props.label).toBe("模板二");

    const emailInput = findNodeByAriaLabel(root, "邮件正文模板");
    (emailInput?.props["onUpdate:modelValue"] as (value: string) => void)("未保存草稿");
    await flushPanel();

    const selector = findNodeByAriaLabel(root, "选择邮件正文模板");
    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-one");
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("未保存草稿");

    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-two");
    await flushPanel();

    expect(confirm).toHaveBeenCalledTimes(2);
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-two");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("自定义正文二");
    app.unmount();
  });

  it("commits a saved-as template only after persistence succeeds", async () => {
    vi.spyOn(ElMessageBox, "prompt").mockResolvedValue({ value: "新模板" } as never);
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel([]);
    let releasePersistence!: (template: unknown) => void;
    bridgeHarness.invokeToolByChannel.mockImplementation(
      (channel: string, payload: Record<string, unknown>) => {
        if (channel !== "tool:test-email-assistant:create-email-template") {
          return Promise.resolve(payload);
        }
        return new Promise<unknown>((resolve) => {
          releasePersistence = resolve;
        });
      },
    );

    const emailInput = findNodeByAriaLabel(root, "邮件正文模板");
    (emailInput?.props["onUpdate:modelValue"] as (value: string) => void)("另存正文");
    await flushPanel();

    const savePromise = (findButton(root, "另存为")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const createCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:create-email-template",
    );
    expect(createCall?.[1]).toEqual({ name: "新模板", content: "另存正文" });
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(nodeText(root)).toContain("0 个字段");

    releasePersistence({ id: "custom-new", name: "新模板", content: "另存正文" });
    await savePromise;
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-new");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("另存正文");
    expect(findNode(root, (node) => node.props.label === "新模板")).not.toBeNull();
    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(nodeText(root)).toContain("无修改");
    expect(success).toHaveBeenCalledWith("邮件正文模板已保存");
    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith("tool:settings:set", {
      key: "test-email-assistant:last-email-template-id",
      value: "custom-new",
    });
    app.unmount();
  });

  it("keeps the active dirty draft when saving changes fails", async () => {
    const confirm = vi.spyOn(ElMessageBox, "confirm").mockResolvedValue("confirm" as never);
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);
    bridgeHarness.invokeToolByChannel.mockImplementation(
      (channel: string, payload: Record<string, unknown>) =>
        channel === "tool:test-email-assistant:update-email-template"
          ? Promise.reject(new Error("数据库不可写"))
          : Promise.resolve(payload),
    );

    await (
      findNodeByAriaLabel(root, "选择邮件正文模板")?.props.onChange as (
        value: string,
      ) => Promise<void>
    )("custom-one");
    await flushPanel();
    const emailInput = findNodeByAriaLabel(root, "邮件正文模板");
    (emailInput?.props["onUpdate:modelValue"] as (value: string) => void)("失败后的正文");
    await flushPanel();

    expect(findButton(root, "保存修改")?.props.disabled).toBe(false);
    await (findButton(root, "保存修改")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const updateCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:update-email-template",
    );
    expect(updateCall?.[1]).toEqual({
      id: "custom-one",
      name: "模板一",
      content: "失败后的正文",
    });
    expect(confirm).not.toHaveBeenCalled();
    expect(success).not.toHaveBeenCalled();
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-one");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe("失败后的正文");
    expect(nodeText(root)).toContain("保存邮件正文模板失败：数据库不可写");
    expect(nodeText(root)).toContain("未保存");
    expect(findButton(root, "保存修改")?.props.disabled).toBe(false);
    app.unmount();
  });

  it("persists rename and delete before returning to the built-in template", async () => {
    vi.spyOn(ElMessageBox, "prompt").mockResolvedValue({ value: "已重命名" } as never);
    const confirm = vi.spyOn(ElMessageBox, "confirm").mockResolvedValue("confirm" as never);
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件正文模板")?.props.onChange as (
        value: string,
      ) => Promise<void>
    )("custom-one");
    await flushPanel();
    await (findButtonByAriaLabel(root, "重命名当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const renameCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:update-email-template",
    );
    expect(renameCall?.[1]).toEqual({
      id: "custom-one",
      name: "已重命名",
      content: "自定义正文一",
    });
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe("custom-one");
    expect(findNode(root, (node) => node.props.label === "已重命名")).not.toBeNull();

    await (findButtonByAriaLabel(root, "删除当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const deleteCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:delete-email-template",
    );
    expect(deleteCall?.[1]).toEqual({ id: "custom-one" });
    expect(confirm).toHaveBeenCalledWith(
      expect.stringContaining("已重命名"),
      "删除邮件正文模板",
      expect.objectContaining({ confirmButtonText: "删除" }),
    );
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件正文模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文模板"))).toBe(DEFAULT_TEST_EMAIL_TEMPLATE);
    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith("tool:settings:set", {
      key: "test-email-assistant:last-email-template-id",
      value: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    });
    expect(success).toHaveBeenNthCalledWith(1, "邮件正文模板已重命名");
    expect(success).toHaveBeenNthCalledWith(2, "邮件正文模板已删除");
    app.unmount();
  });
});

describe("TestEmailAssistantPanel email title behavior", () => {
  it("keeps the copy title action gated until the system name is filled", async () => {
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const clipboard = stubClipboardWriteText();
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["应用系统名称", "功能需求内容"],
      },
    });

    try {
      expect(
        nodeText(
          findNode(root, (node) =>
            String(node.props.class ?? "").includes("email-title-row"),
          ) as HostNode,
        ),
      ).toContain("{{应用系统名称}}功能优化测试");
      expect(nodeText(root)).toContain("复制标题前请填写：应用系统名称");
      expect(findButton(root, "复制标题")?.props.disabled).toBe(true);

      (
        findNodeByAriaLabel(root, "应用系统名称")?.props["onUpdate:modelValue"] as (
          value: string,
        ) => void
      )("  OA系统  ");
      await flushPanel();

      expect(clipboard.writeText).not.toHaveBeenCalled();
      expect(findButton(root, "复制标题")?.props.disabled).toBe(false);

      await (findButton(root, "复制标题")?.props.onClick as () => Promise<void>)();
      await flushPanel();

      expect(clipboard.writeText).toHaveBeenCalledWith("OA系统功能优化测试");
    } finally {
      clipboard.restore();
    }

    app.unmount();
  });

  it("asks for a Word template carrying the system name field when it is missing", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["称呼", "功能需求内容"],
      },
    });

    expect(nodeText(root)).toContain("复制标题前请先选择含「应用系统名称」字段的 Word 模板");
    expect(findButton(root, "复制标题")?.props.disabled).toBe(true);
    app.unmount();
  });
});
