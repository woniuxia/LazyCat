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
    "el-dropdown",
    "el-dropdown-menu",
    "el-dropdown-item",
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

function findNodeByAriaLabel(root: HostNode, label: string): HostNode | null {
  return findNode(root, (node) => node.props["aria-label"] === label);
}

function modelValue(node: HostNode | null): unknown {
  if (!node) return undefined;
  return "modelValue" in node.props ? node.props.modelValue : node.props["model-value"];
}

function setInputValue(root: HostNode, ariaLabel: string, value: string): boolean {
  const node = findNodeByAriaLabel(root, ariaLabel);
  const update = node?.props["onUpdate:modelValue"] as ((next: string) => void) | undefined;
  if (!update) return false;
  update(value);
  return true;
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
  {
    id: "custom-one",
    name: "模板一",
    content: "自定义正文一",
    systemName: "OA系统",
    salutation: "张工",
  },
  {
    id: "custom-two",
    name: "模板二",
    content: "自定义正文二",
    systemName: "支付系统",
    salutation: "李老师",
  },
  {
    id: "custom-empty",
    name: "无预设",
    content: "自定义正文三",
    systemName: "",
    salutation: "",
  },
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
  it("starts with the three-column email workspace instead of a duplicate header", () => {
    expect(source).not.toContain('class="assistant-header"');
    expect(source).not.toContain('aria-labelledby="test-email-assistant-title"');
    expect(source).not.toContain("template-bar");
    const workspacePosition = source.indexOf('class="email-workspace"');
    const emailPosition = source.indexOf('class="assistant-section email-section"');
    expect(emailPosition).toBeGreaterThan(-1);
    expect(workspacePosition).toBeGreaterThan(emailPosition);
  });

  it("supports template inspection, merged fields, and the two output actions", () => {
    expect(source).toContain("tool:test-email-assistant:inspect-template");
    expect(source).toContain("tool:test-email-assistant:restore-last-word-template");
    expect(source).toContain("tool:test-email-assistant:generate-document");
    expect(source).toContain('v-for="name in fillablePlaceholders"');
    expect(source).not.toContain("emailOnlyPlaceholders");
    expect(source).toContain("getFillablePlaceholders");
    expect(source).toContain("isMultilineFieldName(name)");
    expect(source).toContain(':autosize="isMultilineFieldName(name)');
    expect(source).toContain("navigator.clipboard.writeText(emailPreview.value)");
    expect(source).toContain("tool:system:reveal-in-folder");
    expect(source).toContain("ElMessage.error(message)");
  });

  it("shows assistant errors above the email workspace so every action stays visible", () => {
    const errorPosition = source.indexOf(
      '<p v-if="errorMessage" class="assistant-error" role="alert">',
    );
    const emailPosition = source.indexOf('class="assistant-section email-section"');
    expect(errorPosition).toBeGreaterThan(-1);
    expect(errorPosition).toBeLessThan(emailPosition);
  });

  it("keeps cancellation quiet and exposes real failures", () => {
    expect(source).toContain("if (!selected) return");
    expect(source).toContain(
      "errorMessage.value = error instanceof Error ? error.message : String(error)",
    );
    expect(source).toContain('error === "cancel" || error === "close"');
    expect(source).toContain('role="alert"');
  });

  it("persists email templates through dedicated SQLite CRUD channels", () => {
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
    expect(source).toContain('aria-label="另存为新模板"');
    expect(source).toContain('aria-label="重命名当前模板"');
    expect(source).toContain('aria-label="删除当前模板"');
  });

  it("protects a dirty template and commits local state only after persistence", () => {
    expect(source).toContain("emailTemplate.value !== loadedEmailTemplate.value.content");
    expect(source).toContain("当前邮件模板尚未保存，切换模板会丢失这些修改");
    expect(source).toContain("当前未保存的修改也会丢失");
    expect(source).toContain("persistEmailTemplateChange");
    expect(source).toContain("customEmailTemplates.value = customEmailTemplates.value.map");
    expect(source).toContain(
      "applyEmailTemplate(findEmailTemplateById(BUILTIN_TEST_EMAIL_TEMPLATE_ID))",
    );
    expect(source).toContain(':disabled="templatePersistencePending"');
  });

  it("keeps template presets out of the fillable field list", () => {
    expect(source).toContain(
      "getFillablePlaceholders(wordPlaceholders.value, emailPlaceholders.value)",
    );
    expect(source).toContain('v-model="systemName"');
    expect(source).toContain('v-model="salutation"');
    expect(source).toContain(
      "wordPlaceholders.value.filter((name) => !isTemplateOwnedPlaceholder(name))",
    );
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

  it("keeps template, params, and preview in that column order", () => {
    const templatePosition = source.indexOf('class="template-column"');
    const paramsPosition = source.indexOf('class="params-column"');
    const previewPosition = source.indexOf('class="preview-column"');
    expect(templatePosition).toBeGreaterThan(-1);
    expect(templatePosition).toBeLessThan(paramsPosition);
    expect(paramsPosition).toBeLessThan(previewPosition);
    const wordBlockPosition = source.indexOf('class="word-block"');
    expect(wordBlockPosition).toBeGreaterThan(previewPosition);
    expect(source).not.toContain('class="assistant-section word-section"');
    expect(source).toContain(
      "grid-template-columns: minmax(0, 1.08fr) minmax(0, 0.92fr) minmax(0, 1fr)",
    );
    expect(source).toContain("@media (max-width: 760px)");
    expect(source).toContain("overflow-wrap: anywhere");
    expect(source).toContain("text-overflow: ellipsis");
  });

  it("keeps template commands beside the selector and floats copy actions over the preview", () => {
    const select = source.indexOf('aria-label="选择邮件模板"');
    const menu = source.indexOf('aria-label="更多模板操作"');
    const saveAs = source.indexOf('aria-label="另存为新模板"');
    const rename = source.indexOf('aria-label="重命名当前模板"');
    const remove = source.indexOf('aria-label="删除当前模板"');
    const save = source.indexOf("保存修改");
    const previewWrap = source.indexOf('class="preview-wrap"');
    const copyTitle = source.indexOf("复制标题");
    const copyBody = source.indexOf("复制正文");
    expect(select).toBeGreaterThan(-1);
    expect(select).toBeLessThan(menu);
    expect(menu).toBeLessThan(saveAs);
    expect(saveAs).toBeLessThan(rename);
    expect(rename).toBeLessThan(remove);
    expect(remove).toBeLessThan(save);
    expect(source).toContain('class="template-toolbar"');
    expect(previewWrap).toBeGreaterThan(-1);
    expect(previewWrap).toBeLessThan(copyTitle);
    expect(copyTitle).toBeLessThan(copyBody);
    expect(source).toContain(".preview-float {");
  });

  it("derives the title from the template system name without a Word placeholder gate", () => {
    expect(source).toContain("navigator.clipboard.writeText(emailTitle.value)");
    expect(source).toContain(':disabled="!canCopyEmailTitle"');
    expect(source).toContain("const canCopyEmailTitle = computed(() => !missingSystemName.value)");
    expect(source).not.toContain("请先选择含「应用系统名称」字段的 Word 模板");
    expect(source).toContain("请先在上方参数中填写系统名");
    expect(source).toContain(':title="emailTitle"');
    expect(source).toContain(".email-title-text");
  });
});

describe("TestEmailAssistantPanel template presets", () => {
  it("applies the stored system name and salutation when a template is selected", async () => {
    const { app, root } = await mountPanel(storedTemplates);

    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("");
    expect(modelValue(findNodeByAriaLabel(root, "称呼"))).toBe("");

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("OA系统");
    expect(modelValue(findNodeByAriaLabel(root, "称呼"))).toBe("张工");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("自定义正文一");
    app.unmount();
  });

  it("overwrites filled presets but never erases typed values with a blank preset", async () => {
    vi.spyOn(ElMessageBox, "confirm").mockResolvedValue("confirm" as never);
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);
    const selector = findNodeByAriaLabel(root, "选择邮件模板");

    expect(setInputValue(root, "系统名", "手填系统")).toBe(true);
    await flushPanel();

    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-empty");
    await flushPanel();
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("手填系统");

    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-one");
    await flushPanel();
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("OA系统");
    expect(modelValue(findNodeByAriaLabel(root, "称呼"))).toBe("张工");
    app.unmount();
  });

  it("saves the edited system name and salutation with the body", async () => {
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(setInputValue(root, "系统名", " 新系统 ")).toBe(true);
    expect(setInputValue(root, "邮件正文", "更新正文")).toBe(true);
    await flushPanel();

    await (findButton(root, "保存修改")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const updateCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:update-email-template",
    );
    expect(updateCall?.[1]).toEqual({
      id: "custom-one",
      name: "模板一",
      content: "更新正文",
      systemName: "新系统",
      salutation: "张工",
    });
    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(success).toHaveBeenCalledWith("邮件模板修改已保存");
    app.unmount();
  });

  it("copies the presets when saving as a new template", async () => {
    vi.spyOn(ElMessageBox, "prompt").mockResolvedValue({ value: "新模板" } as never);
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();
    await (findNodeByAriaLabel(root, "另存为新模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const createCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:create-email-template",
    );
    expect(createCall?.[1]).toEqual({
      name: "新模板",
      content: "自定义正文一",
      systemName: "OA系统",
      salutation: "张工",
    });
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-created");
    app.unmount();
  });

  it("keeps the template menu usable on the built-in template with rename/delete disabled", async () => {
    const { app, root } = await mountPanel(storedTemplates);

    expect(findNodeByAriaLabel(root, "更多模板操作")?.props.disabled).toBe(false);
    expect(findNodeByAriaLabel(root, "另存为新模板")?.props.disabled).toBe(false);
    expect(findNodeByAriaLabel(root, "重命名当前模板")?.props.disabled).toBe(true);
    expect(findNodeByAriaLabel(root, "删除当前模板")?.props.disabled).toBe(true);

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(findNodeByAriaLabel(root, "另存为新模板")?.props.disabled).toBe(false);
    expect(findNodeByAriaLabel(root, "重命名当前模板")?.props.disabled).toBe(false);
    expect(findNodeByAriaLabel(root, "删除当前模板")?.props.disabled).toBe(false);
    app.unmount();
  });

  it("keeps the saved presets when renaming a template", async () => {
    vi.spyOn(ElMessageBox, "prompt").mockResolvedValue({ value: "已重命名" } as never);
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();
    await (findNodeByAriaLabel(root, "重命名当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const renameCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:update-email-template",
    );
    expect(renameCall?.[1]).toEqual({
      id: "custom-one",
      name: "已重命名",
      content: "自定义正文一",
      systemName: "OA系统",
      salutation: "张工",
    });
    expect(findNode(root, (node) => node.props.label === "已重命名")).not.toBeNull();
    app.unmount();
  });

  it("loads built-in presets and returns to them after deleting a custom template", async () => {
    vi.spyOn(ElMessageBox, "confirm").mockResolvedValue("confirm" as never);
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel([
      {
        id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
        name: "默认模板",
        content: "默认正文 {{功能需求内容}}",
        systemName: "默认系统",
        salutation: "各位同事",
      },
      ...storedTemplates,
    ]);

    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("默认系统");
    expect(modelValue(findNodeByAriaLabel(root, "称呼"))).toBe("各位同事");

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-two");
    await flushPanel();
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("支付系统");

    await (findNodeByAriaLabel(root, "删除当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("默认正文 {{功能需求内容}}");
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("默认系统");
    app.unmount();
  });
});

describe("TestEmailAssistantPanel field list", () => {
  it("keeps system name and salutation out of the merged field list", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["应用系统名称", "称呼", "功能需求内容"],
      },
    });

    expect(findNodeByAriaLabel(root, "应用系统名称")).toBeNull();
    expect(findNodes(root, (node) => node.props["aria-label"] === "称呼")).toHaveLength(1);
    expect(
      hasAncestor(findNodeByAriaLabel(root, "称呼"), (node) =>
        String(node.props.class ?? "").includes("params-column"),
      ),
    ).toBe(true);
    expect(findNodes(root, (node) => node.props["aria-label"] === "功能需求内容")).toHaveLength(1);
    app.unmount();
  });

  it("fills the preview from the template salutation and the shared fields", async () => {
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

    expect(setInputValue(root, "称呼", "测试同学")).toBe(true);
    expect(setInputValue(root, "功能需求内容", "1.REQ001 新增登录")).toBe(true);
    expect(setInputValue(root, "测试步骤", "打开页面")).toBe(true);
    await flushPanel();

    const previewText = nodeText(findNodeByAriaLabel(root, "邮件正文预览") as HostNode);
    expect(previewText).toContain("测试同学：");
    expect(previewText).toContain("1.REQ001 新增登录");
    app.unmount();
  });

  it("clears per-report fields but keeps the template presets", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\last-template.docx",
        placeholders: ["功能需求内容"],
      },
    });

    expect(setInputValue(root, "系统名", "OA系统")).toBe(true);
    expect(setInputValue(root, "功能需求内容", "1.REQ001 描述")).toBe(true);
    await flushPanel();

    await (findButton(root, "清空填写")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "功能需求内容"))).toBe("");
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("OA系统");
    app.unmount();
  });
});

describe("TestEmailAssistantPanel word report", () => {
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
    expect(findNodeByAriaLabel(root, "功能需求内容")).not.toBeNull();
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

  it("blocks generation until the parameters hold a system name", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\template.docx",
        placeholders: ["功能需求内容"],
      },
    });

    expect(setInputValue(root, "功能需求内容", "1.REQ001 描述")).toBe(true);
    await flushPanel();

    expect(nodeText(root)).toContain("生成前请在参数中填写系统名");
    expect(findButton(root, "生成 Word 测试报告")?.props.disabled).toBe(true);

    expect(setInputValue(root, "系统名", "OA系统")).toBe(true);
    await flushPanel();

    expect(findButton(root, "生成 Word 测试报告")?.props.disabled).toBe(false);
    app.unmount();
  });

  it("asks for the salutation in the parameters when the Word report needs it", async () => {
    const { app, root } = await mountPanel([], {
      restoredTemplate: {
        templatePath: "C:\\reports\\template.docx",
        placeholders: ["称呼", "功能需求内容"],
      },
    });

    expect(setInputValue(root, "系统名", "OA系统")).toBe(true);
    expect(setInputValue(root, "功能需求内容", "1.REQ001 描述")).toBe(true);
    await flushPanel();

    expect(nodeText(root)).toContain("生成前请在参数中填写称呼");

    expect(setInputValue(root, "称呼", "张工")).toBe(true);
    await flushPanel();

    expect(findButton(root, "生成 Word 测试报告")?.props.disabled).toBe(false);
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
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-two");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("自定义正文二");
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("支付系统");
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

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe(DEFAULT_TEST_EMAIL_TEMPLATE);
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("");
    expect(modelValue(findNode(root, (node) => node.props.class === "template-path"))).toBe(
      "C:\\reports\\last-template.docx",
    );
    expect(nodeText(root)).not.toContain("恢复上次邮件模板失败");
    app.unmount();
  });

  it("loads and saves customized default email template content", async () => {
    const success = vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const { app, root } = await mountPanel([
      {
        id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
        name: "默认模板",
        content: "已保存的默认正文 {{称呼}}",
        systemName: "",
        salutation: "",
      },
      ...storedTemplates,
    ]);

    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("已保存的默认正文 {{称呼}}");

    expect(setInputValue(root, "邮件正文", "更新后的默认正文 {{称呼}}")).toBe(true);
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
        systemName: "",
        salutation: "",
      },
    );
    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(nodeText(root)).toContain("已保存");
    expect(success).toHaveBeenCalledWith("邮件模板修改已保存");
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

    expect(nodeText(root)).toContain("恢复上次邮件模板失败：设置读取失败");
    expect(modelValue(findNode(root, (node) => node.props.class === "template-path"))).toBe(
      "C:\\reports\\last-template.docx",
    );
    app.unmount();
  });

  it("persists a successfully selected custom email template", async () => {
    const { app, root } = await mountPanel(storedTemplates);

    await (
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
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
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-one");
    expect(nodeText(root)).toContain("保存上次邮件模板失败：设置写入失败");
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

    expect(setInputValue(root, "邮件正文", "未保存草稿")).toBe(true);
    await flushPanel();

    const selector = findNodeByAriaLabel(root, "选择邮件模板");
    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-one");
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("未保存草稿");

    await (selector?.props.onChange as (value: string) => Promise<void>)("custom-two");
    await flushPanel();

    expect(confirm).toHaveBeenCalledTimes(2);
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-two");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("自定义正文二");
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

    expect(setInputValue(root, "邮件正文", "另存正文")).toBe(true);
    expect(setInputValue(root, "系统名", "OA系统")).toBe(true);
    await flushPanel();

    const savePromise = (
      findNodeByAriaLabel(root, "另存为新模板")?.props.onClick as () => Promise<void>
    )();
    await flushPanel();

    const createCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:create-email-template",
    );
    expect(createCall?.[1]).toEqual({
      name: "新模板",
      content: "另存正文",
      systemName: "OA系统",
      salutation: "",
    });
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );

    releasePersistence({
      id: "custom-new",
      name: "新模板",
      content: "另存正文",
      systemName: "OA系统",
      salutation: "",
    });
    await savePromise;
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-new");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("另存正文");
    expect(modelValue(findNodeByAriaLabel(root, "系统名"))).toBe("OA系统");
    expect(findNode(root, (node) => node.props.label === "新模板")).not.toBeNull();
    expect(findButton(root, "保存修改")?.props.disabled).toBe(true);
    expect(success).toHaveBeenCalledWith("邮件模板已保存");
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
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();
    expect(setInputValue(root, "邮件正文", "失败后的正文")).toBe(true);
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
      systemName: "OA系统",
      salutation: "张工",
    });
    expect(confirm).not.toHaveBeenCalled();
    expect(success).not.toHaveBeenCalled();
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-one");
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe("失败后的正文");
    expect(nodeText(root)).toContain("保存邮件模板失败：数据库不可写");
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
      findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (value: string) => Promise<void>
    )("custom-one");
    await flushPanel();
    await (findNodeByAriaLabel(root, "重命名当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe("custom-one");
    expect(findNode(root, (node) => node.props.label === "已重命名")).not.toBeNull();

    await (findNodeByAriaLabel(root, "删除当前模板")?.props.onClick as () => Promise<void>)();
    await flushPanel();

    const deleteCall = bridgeHarness.invokeToolByChannel.mock.calls.find(
      ([channel]) => channel === "tool:test-email-assistant:delete-email-template",
    );
    expect(deleteCall?.[1]).toEqual({ id: "custom-one" });
    expect(confirm).toHaveBeenCalledWith(
      expect.stringContaining("已重命名"),
      "删除邮件模板",
      expect.objectContaining({ confirmButtonText: "删除" }),
    );
    expect(modelValue(findNodeByAriaLabel(root, "选择邮件模板"))).toBe(
      BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    );
    expect(modelValue(findNodeByAriaLabel(root, "邮件正文"))).toBe(DEFAULT_TEST_EMAIL_TEMPLATE);
    expect(bridgeHarness.invokeToolByChannel).toHaveBeenCalledWith("tool:settings:set", {
      key: "test-email-assistant:last-email-template-id",
      value: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
    });
    expect(success).toHaveBeenNthCalledWith(1, "邮件模板已重命名");
    expect(success).toHaveBeenNthCalledWith(2, "邮件模板已删除");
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
      expect(findButton(root, "复制标题")?.props.disabled).toBe(true);

      expect(setInputValue(root, "系统名", "  OA系统  ")).toBe(true);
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

  it("copies the title even when the Word template has no system name placeholder", async () => {
    vi.spyOn(ElMessage, "success").mockReturnValue(undefined as never);
    const clipboard = stubClipboardWriteText();
    const { app, root } = await mountPanel(storedTemplates);

    try {
      await (
        findNodeByAriaLabel(root, "选择邮件模板")?.props.onChange as (
          value: string,
        ) => Promise<void>
      )("custom-one");
      await flushPanel();

      expect(nodeText(root)).not.toContain("请先选择含「应用系统名称」字段的 Word 模板");
      expect(findButton(root, "复制标题")?.props.disabled).toBe(false);

      await (findButton(root, "复制标题")?.props.onClick as () => Promise<void>)();
      await flushPanel();

      expect(clipboard.writeText).toHaveBeenCalledWith("OA系统功能优化测试");
    } finally {
      clipboard.restore();
    }

    app.unmount();
  });
});
