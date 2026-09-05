// @vitest-environment happy-dom
import { createApp, defineComponent, h, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const harness = vi.hoisted(() => ({
  success: vi.fn(),
  warning: vi.fn(),
  error: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("element-plus", () => ({
  ElMessage: {
    success: (...args: unknown[]) => harness.success(...args),
    warning: (...args: unknown[]) => harness.warning(...args),
    error: (...args: unknown[]) => harness.error(...args),
  },
}));

vi.mock("../bridge/tauri", () => ({
  invokeToolByChannel: (...args: unknown[]) => harness.invoke(...args),
}));

vi.mock("./MonacoPane.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "MonacoPane",
      props: {
        modelValue: { type: String, default: "" },
        language: { type: String, default: "plaintext" },
        readOnly: { type: Boolean, default: false },
        ariaLabel: { type: String, default: "代码编辑器" },
        wordWrap: { type: Boolean, default: false },
      },
      emits: ["update:modelValue"],
      setup(props, { attrs, emit }) {
        return () =>
          h("textarea", {
            ...attrs,
            value: props.modelValue,
            readOnly: props.readOnly,
            "data-monaco": props.ariaLabel,
            onInput: (event: Event) =>
              emit("update:modelValue", (event.target as HTMLTextAreaElement).value),
          });
      },
    }),
  };
});

const SpaceStub = defineComponent({
  setup(_, { slots }) {
    return () => h("div", slots.default?.());
  },
});

const ButtonStub = defineComponent({
  inheritAttrs: false,
  props: { disabled: { type: Boolean, default: false } },
  emits: ["click"],
  setup(props, { attrs, emit, slots }) {
    return () =>
      h(
        "button",
        { ...attrs, disabled: props.disabled, onClick: () => emit("click") },
        slots.default?.(),
      );
  },
});

const DividerStub = defineComponent({
  setup() {
    return () => h("span");
  },
});

let Panel: typeof import("./FormatConvertPanel.vue").default;
const mountedApps: Array<{ app: App; root: HTMLElement }> = [];
let clipboardWrite: ReturnType<typeof vi.fn>;

function mountPanel(): HTMLElement {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const app = createApp(Panel);
  app.component("ElSpace", SpaceStub);
  app.component("ElButton", ButtonStub);
  app.component("ElDivider", DividerStub);
  app.mount(root);
  mountedApps.push({ app, root });
  return root;
}

async function settle() {
  await nextTick();
  await Promise.resolve();
  await nextTick();
}

function textarea(root: HTMLElement, label: string): HTMLTextAreaElement | null {
  return root.querySelector<HTMLTextAreaElement>(`textarea[data-monaco="${label}"]`);
}

function inputTextarea(root: HTMLElement): HTMLTextAreaElement | null {
  return textarea(root, "格式互转输入");
}

function outputTextarea(root: HTMLElement): HTMLTextAreaElement | null {
  return textarea(root, "格式互转输出");
}

function button(root: HTMLElement, action: string): HTMLButtonElement | null {
  return root.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
}

async function setInput(root: HTMLElement, value: string) {
  const input = inputTextarea(root);
  if (!input) throw new Error("输入区 Monaco textarea 不存在");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

beforeEach(async () => {
  harness.success.mockReset();
  harness.warning.mockReset();
  harness.error.mockReset();
  harness.invoke.mockReset();
  clipboardWrite = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: clipboardWrite, readText: vi.fn().mockResolvedValue("") },
  });
  vi.resetModules();
  Panel = (await import("./FormatConvertPanel.vue")).default;
});

afterEach(() => {
  for (const { app } of mountedApps.splice(0)) app.unmount();
  document.body.innerHTML = "";
  vi.resetModules();
});

describe("FormatConvertPanel 格式互转", () => {
  it("converts JSON to XML and echoes the result to the read-only output", async () => {
    const root = mountPanel();
    await setInput(root, '{"name":"lazycat"}');
    harness.invoke.mockResolvedValue("<name>lazycat</name>");

    button(root, "convert-json-to-xml")!.click();
    await settle();

    expect(harness.invoke).toHaveBeenCalledWith("tool:convert:json-to-xml", {
      input: '{"name":"lazycat"}',
    });
    expect(outputTextarea(root)!.value).toBe("<name>lazycat</name>");
  });

  it("converts XML to JSON and JSON to YAML with unchanged channels and payloads", async () => {
    const root = mountPanel();
    await setInput(root, "<note>ok</note>");
    harness.invoke.mockResolvedValue('{"note":"ok"}');

    button(root, "convert-xml-to-json")!.click();
    await settle();

    expect(harness.invoke).toHaveBeenCalledWith("tool:convert:xml-to-json", {
      input: "<note>ok</note>",
    });
    expect(outputTextarea(root)!.value).toBe('{"note":"ok"}');

    await setInput(root, '{"a":1}');
    harness.invoke.mockResolvedValue("a: 1");
    button(root, "convert-json-to-yaml")!.click();
    await settle();

    expect(harness.invoke).toHaveBeenCalledWith("tool:convert:json-to-yaml", {
      input: '{"a":1}',
    });
    expect(outputTextarea(root)!.value).toBe("a: 1");
  });

  it("warns on empty input without invoking the backend", async () => {
    const root = mountPanel();

    button(root, "convert-json-to-xml")!.click();
    await settle();

    expect(harness.warning).toHaveBeenCalledWith("请输入内容");
    expect(harness.invoke).not.toHaveBeenCalled();
  });

  it("reports conversion failures, keeps the input, and clears the stale output", async () => {
    const root = mountPanel();
    await setInput(root, "not json");
    harness.invoke.mockResolvedValueOnce("上一次的结果");
    button(root, "convert-json-to-xml")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe("上一次的结果");

    harness.invoke.mockReset();
    harness.invoke.mockRejectedValue(new Error("JSON 解析失败: 行 1 列 1"));
    button(root, "convert-json-to-xml")!.click();
    await settle();

    expect(harness.error).toHaveBeenCalledWith("JSON 解析失败: 行 1 列 1");
    expect(inputTextarea(root)!.value).toBe("not json");
    expect(outputTextarea(root)!.value).toBe("");
  });
});

describe("FormatConvertPanel YAML 校验与格式化", () => {
  it("reports a successful validation without touching the output", async () => {
    const root = mountPanel();
    await setInput(root, "a: 1");
    harness.invoke.mockResolvedValue({ valid: true, error: null });

    button(root, "validate-yaml")!.click();
    await settle();

    expect(harness.invoke).toHaveBeenCalledWith("tool:convert:yaml-validate", {
      input: "a: 1",
    });
    expect(harness.success).toHaveBeenCalledWith("YAML 语法正确");
    expect(harness.error).not.toHaveBeenCalled();
    expect(outputTextarea(root)!.value).toBe("");
  });

  it("reports validation failures and clears any stale output", async () => {
    const root = mountPanel();
    await setInput(root, '{"a":1}');
    harness.invoke.mockResolvedValueOnce("a: 1");
    button(root, "convert-json-to-yaml")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe("a: 1");

    await setInput(root, "a: [1");
    harness.invoke.mockReset();
    harness.invoke.mockResolvedValue({ valid: false, error: { message: "bad indent" } });
    button(root, "validate-yaml")!.click();
    await settle();

    expect(harness.error).toHaveBeenCalledWith("YAML 语法错误: bad indent");
    expect(harness.success).not.toHaveBeenCalled();
    expect(inputTextarea(root)!.value).toBe("a: [1");
    expect(outputTextarea(root)!.value).toBe("");
  });

  it("formats YAML into the output", async () => {
    const root = mountPanel();
    await setInput(root, "a:   1");
    harness.invoke.mockResolvedValue({ output: "a: 1\n" });

    button(root, "format-yaml")!.click();
    await settle();

    expect(harness.invoke).toHaveBeenCalledWith("tool:convert:yaml-format", {
      input: "a:   1",
      indent: 2,
    });
    expect(outputTextarea(root)!.value).toBe("a: 1\n");
  });

  it("warns when validating or formatting empty input", async () => {
    const root = mountPanel();

    button(root, "validate-yaml")!.click();
    await settle();
    button(root, "format-yaml")!.click();
    await settle();

    expect(harness.warning).toHaveBeenNthCalledWith(1, "请输入 YAML 内容");
    expect(harness.warning).toHaveBeenNthCalledWith(2, "请输入 YAML 内容");
    expect(harness.invoke).not.toHaveBeenCalled();
  });
});

describe("FormatConvertPanel 复制与清空", () => {
  it("copies the output and reports copy failures visibly", async () => {
    const root = mountPanel();
    await setInput(root, '{"a":1}');
    harness.invoke.mockResolvedValue("a: 1");
    button(root, "convert-json-to-yaml")!.click();
    await settle();

    button(root, "copy-output")!.click();
    await settle();
    expect(clipboardWrite).toHaveBeenCalledWith("a: 1");
    expect(harness.success).toHaveBeenLastCalledWith("已复制");

    clipboardWrite.mockRejectedValue(new Error("denied"));
    button(root, "copy-output")!.click();
    await settle();
    expect(harness.error).toHaveBeenLastCalledWith("复制失败");
  });

  it("warns when there is nothing to copy", async () => {
    const root = mountPanel();

    button(root, "copy-output")!.click();
    await settle();

    expect(harness.warning).toHaveBeenCalledWith("没有可复制的结果");
    expect(clipboardWrite).not.toHaveBeenCalled();
  });

  it("clears both input and output", async () => {
    const root = mountPanel();
    await setInput(root, '{"a":1}');
    harness.invoke.mockResolvedValue("a: 1");
    button(root, "convert-json-to-yaml")!.click();
    await settle();

    button(root, "clear-all")!.click();
    await settle();

    expect(inputTextarea(root)!.value).toBe("");
    expect(outputTextarea(root)!.value).toBe("");
  });
});

describe("FormatConvertPanel 状态保留", () => {
  it("restores input and output after unmount and remount within the same run", async () => {
    mountPanel();
    const first = mountedApps[0].root;
    await setInput(first, '{"a":1}');
    harness.invoke.mockResolvedValue("a: 1");
    button(first, "convert-json-to-yaml")!.click();
    await settle();
    mountedApps[0].app.unmount();
    document.body.innerHTML = "";

    const root = mountPanel();
    expect(inputTextarea(root)!.value).toBe('{"a":1}');
    expect(outputTextarea(root)!.value).toBe("a: 1");
  });
});
