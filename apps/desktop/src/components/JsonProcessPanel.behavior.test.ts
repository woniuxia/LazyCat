// @vitest-environment happy-dom
import { createApp, defineComponent, h, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { jsonParseErrorPosition } from "../utils/jsonProcess";
import { parseJsonErrorLocation } from "../utils/jsonSchema";

const harness = vi.hoisted(() => ({
  success: vi.fn(),
  warning: vi.fn(),
  error: vi.fn(),
  focusLineCalls: [] as Array<{ label: string; args: [number, number?] }>,
  gate: vi.fn(),
}));

function defaultGate(text: string): { ok: boolean; value?: unknown; reason?: string } {
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch (error) {
    return { ok: false, reason: `JSON 解析失败: ${(error as Error).message}` };
  }
}

vi.mock("element-plus", () => ({
  ElMessage: {
    success: (...args: unknown[]) => harness.success(...args),
    warning: (...args: unknown[]) => harness.warning(...args),
    error: (...args: unknown[]) => harness.error(...args),
  },
}));

vi.mock("../bridge/tauri", () => ({
  invokeToolByChannel: vi.fn(),
}));

vi.mock("../utils/jsonProcessTree", () => ({
  canEnterJsonTree: (text: string) => harness.gate(text),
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
      emits: ["update:modelValue", "paste"],
      setup(props, { attrs, emit, expose }) {
        expose({
          focusLine(line: number, column = 1) {
            harness.focusLineCalls.push({ label: props.ariaLabel, args: [line, column] });
          },
          focusText(): boolean {
            return false;
          },
          focusEditor(): void {},
        });
        return () =>
          h("textarea", {
            ...attrs,
            value: props.modelValue,
            readOnly: props.readOnly,
            "data-monaco": props.ariaLabel,
            onInput: (event: Event) =>
              emit("update:modelValue", (event.target as HTMLTextAreaElement).value),
            onPaste: () => emit("paste"),
          });
      },
    }),
  };
});

vi.mock("./common/JsonTreeViewer.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "JsonTreeViewer",
      props: ["value", "editable", "copyText", "defaultExpandDepth", "ariaLabel"],
      setup(props) {
        return () => h("div", { "data-tree": props.ariaLabel ?? "json-tree" });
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

const SegmentedStub = defineComponent({
  inheritAttrs: false,
  props: {
    modelValue: { type: String, default: "" },
    options: { type: Array, default: () => [] },
    disabled: { type: Boolean, default: false },
  },
  emits: ["update:modelValue"],
  setup(props, { attrs, emit }) {
    // 布尔 false 会被 Vue 字符串化为 disabled="false" 属性,这里显式按存在性渲染
    return () =>
      h(
        "div",
        { ...attrs, ...(props.disabled ? { disabled: "" } : {}) },
        (props.options as Array<{ label: string; value: string }>).map((option) =>
          h(
            "button",
            {
              "data-segmented": option.value,
              ...(props.disabled ? { disabled: true } : {}),
              onClick: () => emit("update:modelValue", option.value),
            },
            option.label,
          ),
        ),
      );
  },
});

let Panel: typeof import("./JsonProcessPanel.vue").default;
const mountedApps: Array<{ app: App }> = [];
let clipboardWrite: ReturnType<typeof vi.fn>;
let clipboardRead: ReturnType<typeof vi.fn>;

function mountPanel(): HTMLElement {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const app = createApp(Panel);
  app.component("ElSpace", SpaceStub);
  app.component("ElButton", ButtonStub);
  app.component("ElDivider", DividerStub);
  app.component("ElSegmented", SegmentedStub);
  app.mount(root);
  mountedApps.push({ app });
  return root;
}

function unmountLast() {
  const mounted = mountedApps.pop();
  mounted?.app.unmount();
}

async function settle() {
  await nextTick();
  await Promise.resolve();
  await nextTick();
}

function inputTextarea(root: HTMLElement): HTMLTextAreaElement | null {
  return root.querySelector<HTMLTextAreaElement>('textarea[data-monaco="输入 JSON"]');
}

function outputTextarea(root: HTMLElement): HTMLTextAreaElement | null {
  return root.querySelector<HTMLTextAreaElement>('textarea[data-monaco="处理结果"]');
}

function button(root: HTMLElement, action: string): HTMLButtonElement | null {
  return root.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
}

function segmentedButton(root: HTMLElement, value: string): HTMLButtonElement | null {
  return root.querySelector<HTMLButtonElement>(`[data-segmented="${value}"]`);
}

async function setInput(root: HTMLElement, value: string) {
  const input = inputTextarea(root);
  if (!input) throw new Error("输入区 Monaco textarea 不存在");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

/** 模拟 Monaco 的粘贴顺序:先内容变更,再触发 paste 事件。 */
async function pasteInput(root: HTMLElement, value: string) {
  const input = inputTextarea(root);
  if (!input) throw new Error("输入区 Monaco textarea 不存在");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("paste", { bubbles: true }));
  await nextTick();
}

beforeEach(async () => {
  vi.useFakeTimers();
  harness.success.mockReset();
  harness.warning.mockReset();
  harness.error.mockReset();
  harness.focusLineCalls.length = 0;
  harness.gate.mockImplementation(defaultGate);
  clipboardWrite = vi.fn().mockResolvedValue(undefined);
  clipboardRead = vi.fn().mockResolvedValue("");
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: clipboardWrite, readText: clipboardRead },
  });
  vi.resetModules();
  Panel = (await import("./JsonProcessPanel.vue")).default;
});

afterEach(() => {
  for (const { app } of mountedApps.splice(0)) app.unmount();
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.resetModules();
});

describe("JsonProcessPanel 作为输入回填", () => {
  it("supports the format → backfill → sort → backfill → minify chain", async () => {
    const root = mountPanel();
    expect(button(root, "as-input")!.disabled).toBe(true);

    await setInput(root, '{"b":2,"a":1}');
    button(root, "format-json")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "b": 2,\n  "a": 1\n}');
    expect(button(root, "as-input")!.disabled).toBe(false);

    button(root, "as-input")!.click();
    await settle();
    expect(inputTextarea(root)!.value).toBe('{\n  "b": 2,\n  "a": 1\n}');
    expect(harness.success).toHaveBeenLastCalledWith("已回填到输入区");

    button(root, "sort-fields")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 1,\n  "b": 2\n}');

    button(root, "as-input")!.click();
    await settle();
    button(root, "minify-json")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{"a":1,"b":2}');

    button(root, "as-input")!.click();
    await settle();
    // 输入区保留压缩原文,当前处理方式仍是压缩,回填后输出区保持压缩结果
    expect(inputTextarea(root)!.value).toBe('{"a":1,"b":2}');
    expect(outputTextarea(root)!.value).toBe('{"a":1,"b":2}');
  });

  it("keeps tree mode on a valid backfill and falls back to text when the gate rejects", async () => {
    const root = mountPanel();
    await setInput(root, '{"b":2,"a":1}');
    button(root, "format-json")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "b": 2,\n  "a": 1\n}');

    segmentedButton(root, "tree")!.click();
    await settle();
    expect(inputTextarea(root)).toBeNull();
    expect(harness.warning).not.toHaveBeenCalled();

    button(root, "as-input")!.click();
    await settle();
    expect(inputTextarea(root)).toBeNull();
    expect(harness.warning).not.toHaveBeenCalled();
    expect(harness.success).toHaveBeenCalledWith("已回填到输入区");

    // 制造输入(格式化结果)与输出(排序结果)不同的局面后重回树形
    button(root, "sort-fields")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 1,\n  "b": 2\n}');
    segmentedButton(root, "tree")!.click();
    await settle();
    expect(inputTextarea(root)).toBeNull();

    harness.gate.mockImplementation(() => ({ ok: false, reason: "gate 拒绝" }));
    button(root, "as-input")!.click();
    await settle();
    expect(inputTextarea(root)).not.toBeNull();
    expect(inputTextarea(root)!.value).toBe('{\n  "a": 1,\n  "b": 2\n}');
    expect(harness.warning).toHaveBeenCalledWith("已切回文本模式:gate 拒绝");
  });

  it("routes transformation results to the output and keeps copy working", async () => {
    const root = mountPanel();
    await setInput(root, '{"name":"lazycat"}');
    button(root, "format-json")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "name": "lazycat"\n}');

    button(root, "copy-output")!.click();
    await settle();
    expect(clipboardWrite).toHaveBeenCalledWith('{\n  "name": "lazycat"\n}');
    expect(harness.success).toHaveBeenLastCalledWith("已复制");
  });

  it("exposes no format conversion entry points", async () => {
    const root = mountPanel();
    for (const action of [
      "convert-json-to-xml",
      "convert-xml-to-json",
      "convert-json-to-yaml",
      "validate-yaml",
      "format-yaml",
    ]) {
      expect(button(root, action)).toBeNull();
    }
  });
});

describe("JsonProcessPanel 解析失败定位", () => {
  it("focuses the input editor at the error line and column", async () => {
    const root = mountPanel();
    // 该输入的错误消息在旧 V8(带 position)与新 V8(带 line/column)下均可定位
    const text = '{"a":1} trailing';
    await setInput(root, text);
    button(root, "format-json")!.click();
    await settle();

    expect(harness.error).toHaveBeenCalledWith(expect.stringContaining("JSON 解析失败"));
    expect(harness.focusLineCalls).toHaveLength(1);
    const call = harness.focusLineCalls[0];
    expect(call.label).toBe("输入 JSON");

    // 与组件同一条推导链:消息自带行列优先,否则按 position 换算
    const message = String(harness.error.mock.calls[0][0]).replace("JSON 解析失败: ", "");
    const expected = parseJsonErrorLocation(message) ?? jsonParseErrorPosition(text, message);
    expect(expected).not.toBeNull();
    expect(call.args).toEqual([expected!.line, expected!.column]);
  });
});

describe("JsonProcessPanel 一键粘贴", () => {
  it("pastes clipboard text into the input area with a success toast", async () => {
    const root = mountPanel();
    clipboardRead.mockResolvedValue('{"paste":1}');
    button(root, "paste-input")!.click();
    await settle();
    // 输入区保留原文,格式化结果自动展示在输出区
    expect(inputTextarea(root)!.value).toBe('{"paste":1}');
    expect(outputTextarea(root)!.value).toBe('{\n  "paste": 1\n}');
    expect(harness.success).toHaveBeenCalledWith("已粘贴并格式化");
  });

  it("keeps non-JSON external text untouched", async () => {
    const root = mountPanel();
    clipboardRead.mockResolvedValue("<note>xml</note>");
    button(root, "paste-input")!.click();
    await settle();
    expect(inputTextarea(root)!.value).toBe("<note>xml</note>");
    // 非 JSON 不产生格式化产物,输出区保持原状
    expect(outputTextarea(root)!.value).toBe("");
  });

  it("reports empty and unreadable clipboards explicitly", async () => {
    const root = mountPanel();

    clipboardRead.mockResolvedValue("");
    button(root, "paste-input")!.click();
    await settle();
    expect(harness.warning).toHaveBeenCalledWith("剪贴板为空");
    expect(inputTextarea(root)!.value).toBe("");

    clipboardRead.mockRejectedValue(new Error("permission denied"));
    button(root, "paste-input")!.click();
    await settle();
    expect(harness.error).toHaveBeenCalledWith(expect.stringContaining("读取剪贴板失败"));
  });
});

describe("JsonProcessPanel 当前处理方式", () => {
  it("defaults to formatting and marks the active mode", async () => {
    const root = mountPanel();
    expect(button(root, "format-json")!.getAttribute("aria-pressed")).toBe("true");
    expect(button(root, "minify-json")!.getAttribute("aria-pressed")).toBe("false");
    expect(button(root, "sort-fields")!.getAttribute("aria-pressed")).toBe("false");
  });

  it("switches the active mode and applies it to later pastes", async () => {
    const root = mountPanel();

    await pasteInput(root, '{"b":2,"a":1}');
    expect(outputTextarea(root)!.value).toBe('{\n  "b": 2,\n  "a": 1\n}');

    button(root, "minify-json")!.click();
    await settle();
    expect(button(root, "minify-json")!.getAttribute("aria-pressed")).toBe("true");
    expect(button(root, "format-json")!.getAttribute("aria-pressed")).toBe("false");
    expect(outputTextarea(root)!.value).toBe('{"b":2,"a":1}');

    await pasteInput(root, '{"d": 4, "c": 3}');
    expect(outputTextarea(root)!.value).toBe('{"d":4,"c":3}');

    button(root, "sort-fields")!.click();
    await settle();
    expect(button(root, "sort-fields")!.getAttribute("aria-pressed")).toBe("true");
    expect(outputTextarea(root)!.value).toBe('{\n  "c": 3,\n  "d": 4\n}');

    await pasteInput(root, '{"z":1,"a":2}');
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 2,\n  "z": 1\n}');
  });

  it("switches mode on empty input without reporting a parse failure", async () => {
    const root = mountPanel();
    button(root, "minify-json")!.click();
    await settle();
    expect(button(root, "minify-json")!.getAttribute("aria-pressed")).toBe("true");
    expect(harness.error).not.toHaveBeenCalled();
    expect(outputTextarea(root)!.value).toBe("");
  });

  it("keeps the previous output when an automatic paste is invalid", async () => {
    const root = mountPanel();
    await pasteInput(root, '{"a":1}');
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 1\n}');

    harness.error.mockClear();
    harness.warning.mockClear();
    harness.success.mockClear();

    await pasteInput(root, '{"a":');
    expect(inputTextarea(root)!.value).toBe('{"a":');
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 1\n}');
    expect(harness.error).not.toHaveBeenCalled();
    expect(harness.warning).not.toHaveBeenCalled();
    expect(harness.success).not.toHaveBeenCalled();
  });

  it("resets to formatting on remount and recomputes the restored output", async () => {
    const root = mountPanel();
    await setInput(root, '{"b":2,"a":1}');
    button(root, "minify-json")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{"b":2,"a":1}');

    unmountLast();
    const nextRoot = mountPanel();
    expect(button(nextRoot, "format-json")!.getAttribute("aria-pressed")).toBe("true");
    expect(inputTextarea(nextRoot)!.value).toBe('{"b":2,"a":1}');
    expect(outputTextarea(nextRoot)!.value).toBe('{\n  "b": 2,\n  "a": 1\n}');
  });

  it("applies the active mode to the paste button and its toast", async () => {
    const root = mountPanel();
    clipboardRead.mockResolvedValue('{"b":2,"a":1}');
    button(root, "sort-fields")!.click();
    await settle();
    button(root, "paste-input")!.click();
    await settle();
    expect(outputTextarea(root)!.value).toBe('{\n  "a": 1,\n  "b": 2\n}');
    expect(harness.success).toHaveBeenCalledWith("已粘贴并排序");
  });
});

describe("JsonProcessPanel 输出模式切换", () => {
  it("stays resident in the output header, disabled without tree-eligible output", async () => {
    const root = mountPanel();
    const outputSwitch = root.querySelector('[aria-label="输出模式"]');
    expect(outputSwitch).not.toBeNull();
    // 输出为空(非 JSON)时切换器不可用
    expect(outputSwitch!.hasAttribute("disabled")).toBe(true);
  });

  it("enables and switches the output area to tree view after formatting", async () => {
    const root = mountPanel();
    await setInput(root, '{"a":1}');
    await vi.advanceTimersByTimeAsync(300);
    await settle();
    button(root, "format-json")!.click();
    await settle();

    const outputSwitch = root.querySelector('[aria-label="输出模式"]');
    expect(outputSwitch!.hasAttribute("disabled")).toBe(false);

    // 第一个 tree 选项属于顶栏输入切换,第二个才是输出区切换
    const treeOptions = root.querySelectorAll('[data-segmented="tree"]');
    expect(treeOptions.length).toBe(2);
    (treeOptions[1] as HTMLButtonElement).click();
    await settle();
    expect(outputTextarea(root)).toBeNull();
    expect(root.querySelector('[data-tree="处理结果树形查看"]')).not.toBeNull();
  });
});

describe("JsonProcessPanel 体量统计", () => {
  it("keeps the stats bar resident and debounces input stats", async () => {
    const root = mountPanel();
    // 常驻显示:初始为空内容时展示 0 行 · 0 B 占位
    const placeholder = root.querySelector<HTMLElement>(".editor-column .column-stats");
    expect(placeholder?.textContent).toBe("0 行 · 0 B");

    await setInput(root, '{"b":2,"a":1}');
    // 防抖期间保留上一帧统计(初始为空 → 仍为占位)
    expect(root.querySelector(".editor-column .column-stats")?.textContent).toBe("0 行 · 0 B");
    await vi.advanceTimersByTimeAsync(299);
    await settle();
    expect(root.querySelector(".editor-column .column-stats")?.textContent).toBe("0 行 · 0 B");
    await vi.advanceTimersByTimeAsync(1);
    await settle();

    const inputStats = root.querySelector<HTMLElement>(".editor-column .column-stats");
    expect(inputStats?.textContent).toContain("1 行");
    expect(inputStats?.textContent).toContain("13 B");
    expect(inputStats?.textContent).toContain("2 节点");

    await setInput(root, "{invalid");
    await vi.advanceTimersByTimeAsync(300);
    await settle();
    const failedStats = root.querySelector<HTMLElement>(".editor-column .column-stats");
    expect(failedStats?.textContent).toContain("1 行");
    expect(failedStats?.textContent).toContain("8 B");
    expect(failedStats?.textContent).not.toContain("节点");

    await setInput(root, "");
    await settle();
    // 清空内容后统计栏仍在,回到占位文案
    const clearedStats = root.querySelector<HTMLElement>(".editor-column .column-stats");
    expect(clearedStats?.textContent).toBe("0 行 · 0 B");
  });

  it("updates output stats immediately after a transformation", async () => {
    const root = mountPanel();
    expect(root.querySelector(".output-wrap .column-stats")?.textContent).toBe("0 行 · 0 B");

    await setInput(root, '{"a":1}');
    await vi.advanceTimersByTimeAsync(300);
    await settle();

    button(root, "format-json")!.click();
    await settle();

    const outputStats = root.querySelector<HTMLElement>(".output-wrap .column-stats");
    expect(outputStats?.textContent).toContain("3 行");
    expect(outputStats?.textContent).toContain("12 B");
    expect(outputStats?.textContent).toContain("1 节点");
  });
});
