// @vitest-environment happy-dom
import { createApp, defineComponent, h, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const harness = vi.hoisted(() => ({
  success: vi.fn(),
  warning: vi.fn(),
  error: vi.fn(),
  confirm: vi.fn(),
  openDialog: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("element-plus", () => ({
  ElMessage: {
    success: (...args: unknown[]) => harness.success(...args),
    warning: (...args: unknown[]) => harness.warning(...args),
    error: (...args: unknown[]) => harness.error(...args),
  },
  ElMessageBox: {
    confirm: (...args: unknown[]) => harness.confirm(...args),
  },
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...args: unknown[]) => harness.openDialog(...args),
}));

vi.mock("../bridge/tauri", () => ({
  invokeToolByChannel: (...args: unknown[]) => harness.invoke(...args),
}));

const INPUT_PATH = "E:\\pics\\a.png";
const OUTPUT_PATH = "E:\\pics\\a_converted.png";
const SOURCE_PREVIEW = "data:image/jpeg;base64,U09VUkNF";
const RESULT_PREVIEW = "data:image/jpeg;base64,UkVTVUxU";

const ElButtonStub = defineComponent({
  name: "ElButton",
  inheritAttrs: false,
  props: {
    loading: { type: Boolean, default: false },
    disabled: { type: Boolean, default: false },
    type: { type: String, default: "" },
    size: { type: String, default: "" },
  },
  emits: ["click"],
  setup(props, { attrs, emit, slots }) {
    return () =>
      h(
        "button",
        {
          ...attrs,
          disabled: props.disabled || props.loading,
          onClick: () => emit("click"),
        },
        slots.default?.(),
      );
  },
});

const ElIconStub = defineComponent({
  name: "ElIcon",
  setup(_, { slots }) {
    return () => h("i", slots.default?.());
  },
});

/**
 * vitest 不加载 unplugin-vue-components，Element Plus 组件在测试里必须显式登记，
 * 否则模板只能渲染成未解析的自定义元素并刷出大量 Vue 警告。
 */
function slotHostStub(name: string) {
  return defineComponent({
    name,
    inheritAttrs: false,
    setup(_, { attrs, slots }) {
      return () => h("div", { ...attrs }, slots.default?.());
    },
  });
}

const PASSTHROUGH_COMPONENTS: Array<[string, ReturnType<typeof slotHostStub>]> = [
  ["ElInput", slotHostStub("ElInput")],
  ["ElSelect", slotHostStub("ElSelect")],
  ["ElOption", slotHostStub("ElOption")],
  ["ElSlider", slotHostStub("ElSlider")],
  ["ElCheckbox", slotHostStub("ElCheckbox")],
  ["ElInputNumber", slotHostStub("ElInputNumber")],
  ["ElCollapse", slotHostStub("ElCollapse")],
  ["ElCollapseItem", slotHostStub("ElCollapseItem")],
  ["ElSpace", slotHostStub("ElSpace")],
];

let Panel: typeof import("./ImagePanel.vue").default;
const mountedApps: Array<{ app: App }> = [];

function mountPanel(): HTMLElement {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const app = createApp(Panel);
  app.component("ElButton", ElButtonStub);
  app.component("ElIcon", ElIconStub);
  for (const [name, component] of PASSTHROUGH_COMPONENTS) {
    app.component(name, component);
  }
  app.mount(root);
  mountedApps.push({ app });
  return root;
}

function unmountLast() {
  const mounted = mountedApps.pop();
  if (mounted) mounted.app.unmount();
}

async function flush() {
  for (let index = 0; index < 6; index += 1) {
    await nextTick();
    await Promise.resolve();
  }
}

function buttonByText(root: HTMLElement, text: string): HTMLButtonElement {
  const button = Array.from(root.querySelectorAll("button")).find((item) =>
    item.textContent?.includes(text),
  );
  if (!button) throw new Error(`button not found: ${text}`);
  return button as HTMLButtonElement;
}

function sourcePreviewImage(root: HTMLElement): HTMLImageElement | null {
  return root.querySelector<HTMLImageElement>('img[alt="源图片预览"]');
}

function resultPreviewImage(root: HTMLElement): HTMLImageElement | null {
  return root.querySelector<HTMLImageElement>('img[alt="输出图片预览"]');
}

async function pickImage(root: HTMLElement) {
  harness.openDialog.mockResolvedValue(INPUT_PATH);
  buttonByText(root, "选择图片").click();
  await flush();
}

beforeEach(async () => {
  harness.success.mockReset();
  harness.warning.mockReset();
  harness.error.mockReset();
  harness.confirm.mockReset();
  harness.openDialog.mockReset();
  harness.invoke.mockReset();
  harness.invoke.mockImplementation(async (channel: string, payload: { inputPath?: string }) => {
    if (channel === "tool:image:info") {
      const isOutput = payload.inputPath === OUTPUT_PATH;
      return {
        width: isOutput ? 160 : 320,
        height: isOutput ? 100 : 200,
        size: isOutput ? 2048 : 4096,
        format: "PNG",
        previewDataUrl: isOutput ? RESULT_PREVIEW : SOURCE_PREVIEW,
        previewError: null,
      };
    }
    if (channel === "tool:image:convert") {
      return { outputPath: OUTPUT_PATH, width: 160, height: 100, size: 2048 };
    }
    if (channel === "tool:image:copy") {
      return { ok: true };
    }
    throw new Error(`unexpected channel: ${channel}`);
  });
  Panel = (await import("./ImagePanel.vue")).default;
});

afterEach(() => {
  unmountLast();
  document.body.innerHTML = "";
});

describe("ImagePanel 预览与模式切换", () => {
  it("源图预览使用后端返回的缩略图 data URL，不再指向 asset 协议路径", async () => {
    const root = mountPanel();
    await pickImage(root);

    const preview = sourcePreviewImage(root);
    expect(preview).not.toBeNull();
    expect(preview?.getAttribute("src")).toBe(SOURCE_PREVIEW);
    expect(root.innerHTML).not.toContain("asset.localhost");
    expect(root.innerHTML).not.toContain("asset://");
  });

  it("预览失败时显式展示后端给出的原因，而不是留空框", async () => {
    harness.invoke.mockImplementation(async (channel: string) => {
      if (channel === "tool:image:info") {
        return {
          width: 320,
          height: 200,
          size: 4096,
          format: "PNG",
          previewDataUrl: null,
          previewError: "生成预览失败：编码 JPEG 出错（boom）",
        };
      }
      throw new Error(`unexpected channel: ${channel}`);
    });

    const root = mountPanel();
    await pickImage(root);

    expect(sourcePreviewImage(root)).toBeNull();
    expect(root.textContent).toContain("生成预览失败：编码 JPEG 出错（boom）");
  });

  it("切换模式卡片进入压缩模式并隐藏转换专属字段", async () => {
    const root = mountPanel();
    expect(root.textContent).toContain("输出格式");
    expect(root.querySelector('[title="裁剪设置（可选）"]')).not.toBeNull();

    const compressCard = root.querySelector<HTMLButtonElement>('button[data-mode="compress"]');
    expect(compressCard).not.toBeNull();
    expect(compressCard?.getAttribute("aria-pressed")).toBe("false");

    compressCard?.click();
    await flush();

    expect(root.textContent).toContain("压缩格式");
    expect(root.textContent).not.toContain("输出格式");
    expect(root.querySelector('[title="裁剪设置（可选）"]')).toBeNull();
    expect(compressCard?.getAttribute("aria-pressed")).toBe("true");
    expect(buttonByText(root, "压缩图片")).toBeTruthy();
  });

  it("转换完成后用输出文件本身取结果预览", async () => {
    const root = mountPanel();
    await pickImage(root);

    buttonByText(root, "转换图片").click();
    await flush();

    expect(harness.invoke).toHaveBeenCalledWith("tool:image:info", { inputPath: OUTPUT_PATH });
    const preview = resultPreviewImage(root);
    expect(preview).not.toBeNull();
    expect(preview?.getAttribute("src")).toBe(RESULT_PREVIEW);
    expect(root.textContent).toContain(OUTPUT_PATH);
  });

  it("结果卡片提供复制图片按钮，复制的是输出文件", async () => {
    const root = mountPanel();
    await pickImage(root);

    buttonByText(root, "转换图片").click();
    await flush();

    buttonByText(root, "复制图片").click();
    await flush();

    expect(harness.invoke).toHaveBeenCalledWith("tool:image:copy", { path: OUTPUT_PATH });
    expect(harness.success).toHaveBeenCalledWith("图片已复制到剪贴板");
  });
});
