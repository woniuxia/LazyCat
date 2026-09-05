import { describe, expect, it } from "vitest";

import {
  cmykToRgb,
  hexToRgb,
  hslToRgb,
  hsvToRgb,
  hwbToRgb,
  parseColorText,
  relativeLuminance,
  rgbToCmyk,
  rgbToHex,
  rgbToHsl,
  rgbToHsv,
  rgbToHwb,
} from "./color";

describe("parseColorText hex", () => {
  it("解析 #RRGGBB", () => {
    expect(parseColorText("#1890FF")).toEqual({
      ok: true,
      format: "hex",
      rgb: [24, 144, 255],
    });
  });

  it("解析 #RGB 简写", () => {
    expect(parseColorText("#F0A")).toEqual({ ok: true, format: "hex", rgb: [255, 0, 170] });
  });

  it("容忍大小写与前后空白", () => {
    expect(parseColorText("  #ff00aa  ")).toEqual({ ok: true, format: "hex", rgb: [255, 0, 170] });
    expect(parseColorText("#ABC")).toEqual({ ok: true, format: "hex", rgb: [170, 187, 204] });
  });

  it("拒绝无 # 前缀的普通文本误判为 HEX", () => {
    expect(parseColorText("1890FF").ok).toBe(false);
    expect(parseColorText("decade").ok).toBe(false);
    expect(parseColorText("abc").ok).toBe(false);
  });

  it("拒绝长度非法的 HEX", () => {
    expect(parseColorText("#1890F").ok).toBe(false);
    expect(parseColorText("#1890FF0").ok).toBe(false);
    expect(parseColorText("#GGGGGG").ok).toBe(false);
  });
});

describe("parseColorText rgb", () => {
  it("解析 rgb() 逗号分隔", () => {
    expect(parseColorText("rgb(24, 144, 255)")).toEqual({
      ok: true,
      format: "rgb",
      rgb: [24, 144, 255],
    });
  });

  it("解析 rgba() 并忽略 alpha", () => {
    expect(parseColorText("rgba(24, 144, 255, 0.5)")).toEqual({
      ok: true,
      format: "rgba",
      rgb: [24, 144, 255],
    });
  });

  it("解析空格分隔的现代语法", () => {
    expect(parseColorText("rgb(24 144 255)")).toEqual({
      ok: true,
      format: "rgb",
      rgb: [24, 144, 255],
    });
  });

  it("拒绝超范围通道值", () => {
    expect(parseColorText("rgb(300, 144, 255)").ok).toBe(false);
    expect(parseColorText("rgb(-1, 144, 255)").ok).toBe(false);
  });

  it("拒绝通道数量错误", () => {
    expect(parseColorText("rgb(24, 144)").ok).toBe(false);
    expect(parseColorText("rgb(24, 144, 255, 1, 2)").ok).toBe(false);
  });
});

describe("parseColorText hsl", () => {
  it("解析 hsl() 百分比写法", () => {
    expect(parseColorText("hsl(209, 100%, 55%)")).toEqual({
      ok: true,
      format: "hsl",
      rgb: hslToRgb(209, 100, 55),
    });
  });

  it("解析 hsla() 并忽略 alpha", () => {
    expect(parseColorText("hsla(120, 50%, 50%, 0.3)").ok).toBe(true);
  });

  it("容忍省略百分号的 hsl 写法", () => {
    expect(parseColorText("hsl(0, 100, 50)")).toEqual({
      ok: true,
      format: "hsl",
      rgb: hslToRgb(0, 100, 50),
    });
  });

  it("拒绝超范围 hsl 值", () => {
    expect(parseColorText("hsl(400, 100%, 50%)").ok).toBe(false);
    expect(parseColorText("hsl(0, 150%, 50%)").ok).toBe(false);
  });
});

describe("parseColorText 纯数字元组", () => {
  it("解析 3 个数字为 RGB", () => {
    expect(parseColorText("24, 144, 255")).toEqual({
      ok: true,
      format: "tuple",
      rgb: [24, 144, 255],
    });
    expect(parseColorText("24 144 255")).toEqual({ ok: true, format: "tuple", rgb: [24, 144, 255] });
  });

  it("解析 4 个数字元组并忽略第 4 个值", () => {
    expect(parseColorText("24, 144, 255, 1")).toEqual({
      ok: true,
      format: "tuple",
      rgb: [24, 144, 255],
    });
  });

  it("拒绝 2 个或 5 个数字", () => {
    expect(parseColorText("24, 144").ok).toBe(false);
    expect(parseColorText("1, 2, 3, 4, 5").ok).toBe(false);
  });
});

describe("parseColorText 失败路径", () => {
  it("显式拒绝 hsv()/hwb()/cmyk() 函数式写法", () => {
    for (const text of ["hsv(209, 91%, 100%)", "hwb(209, 9%, 0%)", "cmyk(91%, 44%, 0%, 0%)"]) {
      const result = parseColorText(text);
      expect(result.ok).toBe(false);
      if (!result.ok) {
        expect(result.reason).toContain("不支持");
      }
    }
  });

  it("无法识别时返回明确失败原因", () => {
    const result = parseColorText("hello world");
    expect(result.ok).toBe(false);
    if (!result.ok) {
      expect(result.reason.length).toBeGreaterThan(0);
    }
  });

  it("空输入失败", () => {
    expect(parseColorText("").ok).toBe(false);
    expect(parseColorText("   ").ok).toBe(false);
  });
});

describe("格式转换", () => {
  it("hexToRgb 支持简写与非法输入", () => {
    expect(hexToRgb("#1890FF")).toEqual([24, 144, 255]);
    expect(hexToRgb("#F0A")).toEqual([255, 0, 170]);
    expect(hexToRgb("nope")).toBeNull();
  });

  it("rgbToHex 四舍五入并截断到 0-255", () => {
    expect(rgbToHex(24, 144, 255)).toBe("#1890FF");
    expect(rgbToHex(-5, 300, 127.4)).toBe("#00FF7F");
  });

  it("rgbToHsl 已知值", () => {
    expect(rgbToHsl(24, 144, 255)).toEqual([209, 100, 55]);
  });

  it("hslToRgb 灰色无边色偏移", () => {
    expect(hslToRgb(0, 0, 50)).toEqual([128, 128, 128]);
  });

  it("rgbToHsv 已知值", () => {
    expect(rgbToHsv(24, 144, 255)).toEqual([209, 91, 100]);
  });

  it("hsvToRgb 往返", () => {
    // h/s/v 取整后的既有舍入行为，往返允许 ±1 通道误差
    expect(hsvToRgb(209, 91, 100)).toEqual([23, 143, 255]);
  });

  it("rgbToHwb / hwbToRgb 往返", () => {
    const [h, w, b] = rgbToHwb(24, 144, 255);
    expect(hwbToRgb(h, w, b)).toEqual([23, 143, 255]);
  });

  it("rgbToCmyk / cmykToRgb 往返", () => {
    const [c, m, y, k] = rgbToCmyk(24, 144, 255);
    expect([c, m, y, k]).toEqual([91, 44, 0, 0]);
    expect(cmykToRgb(c, m, y, k)).toEqual([23, 143, 255]);
  });

  it("relativeLuminance 黑白端点", () => {
    expect(relativeLuminance("#000000")).toBe(0);
    expect(relativeLuminance("#FFFFFF")).toBeCloseTo(1, 5);
  });

  it("非法 hex 输入 relativeLuminance 返回 0", () => {
    expect(relativeLuminance("xyz")).toBe(0);
  });
});

describe("往返一致性", () => {
  const samples: Array<[number, number, number]> = [
    [0, 0, 0],
    [255, 255, 255],
    [24, 144, 255],
    [250, 128, 114],
    [16, 185, 129],
  ];

  const maxChannelDiff = (a: [number, number, number], b: [number, number, number]) =>
    Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2]));

  for (const [r, g, b] of samples) {
    it(`hex ↔ rgb ↔ hsl ↔ hex 保持 ${r},${g},${b} 在取整容差内稳定`, () => {
      const roundTrip = hslToRgb(...rgbToHsl(r, g, b));
      expect(maxChannelDiff(roundTrip, [r, g, b])).toBeLessThanOrEqual(2);
    });

    it(`hsv 往返 ${r},${g},${b} 在取整容差内稳定`, () => {
      const [h, s, v] = rgbToHsv(r, g, b);
      expect(maxChannelDiff(hsvToRgb(h, s, v), [r, g, b])).toBeLessThanOrEqual(2);
    });
  }
});
