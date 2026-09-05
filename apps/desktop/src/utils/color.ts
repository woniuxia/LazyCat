// 颜色纯函数模块：格式互转、WCAG 相对亮度与智能粘贴解析。
// 从 ColorPanel.vue 抽出，转换算法与四舍五入行为保持不变。

export function hexToRgb(hex: string): [number, number, number] | null {
  const clean = hex.replace("#", "");
  // support 3-char shorthand: #F0A -> #FF00AA
  if (/^[0-9a-f]{3}$/i.test(clean)) {
    return [
      parseInt(clean[0] + clean[0], 16),
      parseInt(clean[1] + clean[1], 16),
      parseInt(clean[2] + clean[2], 16),
    ];
  }
  const m = clean.match(/^([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
  if (!m) return null;
  return [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)];
}

export function rgbToHex(r: number, g: number, b: number): string {
  return (
    "#" +
    [r, g, b]
      .map((v) =>
        Math.max(0, Math.min(255, Math.round(v)))
          .toString(16)
          .padStart(2, "0"),
      )
      .join("")
      .toUpperCase()
  );
}

export function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b),
    min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, Math.round(l * 100)];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) / 6;
  else if (max === g) h = ((b - r) / d + 2) / 6;
  else h = ((r - g) / d + 4) / 6;
  return [Math.round(h * 360), Math.round(s * 100), Math.round(l * 100)];
}

export function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  h /= 360;
  s /= 100;
  l /= 100;
  if (s === 0) {
    const v = Math.round(l * 255);
    return [v, v, v];
  }
  const hue2rgb = (p: number, q: number, t: number) => {
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [
    Math.round(hue2rgb(p, q, h + 1 / 3) * 255),
    Math.round(hue2rgb(p, q, h) * 255),
    Math.round(hue2rgb(p, q, h - 1 / 3) * 255),
  ];
}

export function rgbToHsv(r: number, g: number, b: number): [number, number, number] {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b),
    min = Math.min(r, g, b);
  const d = max - min;
  const v = max;
  const s = max === 0 ? 0 : d / max;
  let h = 0;
  if (max !== min) {
    if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) / 6;
    else if (max === g) h = ((b - r) / d + 2) / 6;
    else h = ((r - g) / d + 4) / 6;
  }
  return [Math.round(h * 360), Math.round(s * 100), Math.round(v * 100)];
}

export function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  h /= 360;
  s /= 100;
  v /= 100;
  const i = Math.floor(h * 6);
  const f = h * 6 - i;
  const p = v * (1 - s);
  const q = v * (1 - f * s);
  const t = v * (1 - (1 - f) * s);
  let r = 0,
    g = 0,
    b = 0;
  switch (i % 6) {
    case 0:
      r = v;
      g = t;
      b = p;
      break;
    case 1:
      r = q;
      g = v;
      b = p;
      break;
    case 2:
      r = p;
      g = v;
      b = t;
      break;
    case 3:
      r = p;
      g = q;
      b = v;
      break;
    case 4:
      r = t;
      g = p;
      b = v;
      break;
    case 5:
      r = v;
      g = p;
      b = q;
      break;
  }
  return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)];
}

export function rgbToHwb(r: number, g: number, b: number): [number, number, number] {
  const [h] = rgbToHsv(r, g, b);
  const w = Math.min(r, g, b) / 255;
  const bl = 1 - Math.max(r, g, b) / 255;
  return [h, Math.round(w * 100), Math.round(bl * 100)];
}

export function hwbToRgb(h: number, w: number, b: number): [number, number, number] {
  w /= 100;
  b /= 100;
  if (w + b >= 1) {
    const gray = Math.round((w / (w + b)) * 255);
    return [gray, gray, gray];
  }
  const [r0, g0, b0] = hslToRgb(h, 100, 50);
  const f = (v: number) => Math.round((v / 255) * (1 - w - b) * 255 + w * 255);
  return [f(r0), f(g0), f(b0)];
}

export function rgbToCmyk(r: number, g: number, b: number): [number, number, number, number] {
  const r1 = r / 255,
    g1 = g / 255,
    b1 = b / 255;
  const k = 1 - Math.max(r1, g1, b1);
  if (k === 1) return [0, 0, 0, 100];
  const c = (1 - r1 - k) / (1 - k);
  const m = (1 - g1 - k) / (1 - k);
  const y = (1 - b1 - k) / (1 - k);
  return [Math.round(c * 100), Math.round(m * 100), Math.round(y * 100), Math.round(k * 100)];
}

export function cmykToRgb(c: number, m: number, y: number, k: number): [number, number, number] {
  c /= 100;
  m /= 100;
  y /= 100;
  k /= 100;
  return [
    Math.round(255 * (1 - c) * (1 - k)),
    Math.round(255 * (1 - m) * (1 - k)),
    Math.round(255 * (1 - y) * (1 - k)),
  ];
}

export function hslToHex(h: number, s: number, l: number): string {
  h = ((h % 360) + 360) % 360;
  const [r, g, b] = hslToRgb(h, s, l);
  return rgbToHex(r, g, b);
}

export function relativeLuminance(hex: string): number {
  const rgb = hexToRgb(hex);
  if (!rgb) return 0;
  const [r, g, b] = rgb.map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

// ─── 智能粘贴解析 ─────────────────────────────────────────

export type ColorParseResult =
  | {
      ok: true;
      rgb: [number, number, number];
      format: "hex" | "rgb" | "rgba" | "hsl" | "hsla" | "tuple";
    }
  | { ok: false; reason: string };

const UNSUPPORTED_REASON =
  "暂不支持该函数式写法，粘贴识别支持 #HEX、rgb()/rgba()、hsl()/hsla() 或数字元组";
const UNKNOWN_REASON =
  "无法识别的颜色格式，粘贴识别支持 #HEX、rgb()/rgba()、hsl()/hsla() 或数字元组";

function parseNumberToken(token: string): number | null {
  if (!/^[+-]?\d+(\.\d+)?$/.test(token)) return null;
  const n = Number(token);
  return Number.isFinite(n) ? n : null;
}

function parseRgbChannel(token: string): number | null {
  const n = parseNumberToken(token);
  if (n === null || n < 0 || n > 255) return null;
  return n;
}

// 提取函数式写法括号内的参数 token 列表
function splitFunctionArgs(text: string): string[] | null {
  const open = text.indexOf("(");
  const close = text.lastIndexOf(")");
  if (open === -1 || close === -1 || close < open) return null;
  return text
    .slice(open + 1, close)
    .trim()
    .split(/[\s,]+/)
    .filter((t) => t.length > 0);
}

// 解析 3 或 4 个通道值；第 4 个值视为 alpha，接受但不改变当前颜色
function parseChannelValues(tokens: string[]): [number, number, number] | null {
  const values: number[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const n = i === 3 ? parseNumberToken(tokens[i]) : parseRgbChannel(tokens[i]);
    if (n === null) return null;
    values.push(n);
  }
  return [Math.round(values[0]), Math.round(values[1]), Math.round(values[2])];
}

function parseRgbFunction(text: string): ColorParseResult {
  const tokens = splitFunctionArgs(text);
  if (!tokens || (tokens.length !== 3 && tokens.length !== 4)) {
    return { ok: false, reason: UNKNOWN_REASON };
  }
  const rgb = parseChannelValues(tokens);
  if (!rgb) return { ok: false, reason: UNKNOWN_REASON };
  return {
    ok: true,
    format: /^rgba$/i.test(text.slice(0, text.indexOf("("))) ? "rgba" : "rgb",
    rgb,
  };
}

function parseHslFunction(text: string): ColorParseResult {
  const tokens = splitFunctionArgs(text);
  if (!tokens || (tokens.length !== 3 && tokens.length !== 4)) {
    return { ok: false, reason: UNKNOWN_REASON };
  }
  const stripPercent = (t: string) => (t.endsWith("%") ? t.slice(0, -1) : t);
  const h = parseNumberToken(stripPercent(tokens[0]));
  const s = parseNumberToken(stripPercent(tokens[1]));
  const l = parseNumberToken(stripPercent(tokens[2]));
  if (h === null || s === null || l === null) return { ok: false, reason: UNKNOWN_REASON };
  if (h < 0 || h > 360 || s < 0 || s > 100 || l < 0 || l > 100) {
    return { ok: false, reason: UNKNOWN_REASON };
  }
  return {
    ok: true,
    format: /^hsla$/i.test(text.slice(0, text.indexOf("("))) ? "hsla" : "hsl",
    rgb: hslToRgb(h, s, l),
  };
}

// 解析用户粘贴的颜色文本；无法识别或明确不支持时返回失败原因，由调用方呈现。
export function parseColorText(text: string): ColorParseResult {
  const input = text.trim();
  if (!input) return { ok: false, reason: UNKNOWN_REASON };

  if (/^(hsv|hwb|cmyk)\s*\(/i.test(input)) {
    return { ok: false, reason: UNSUPPORTED_REASON };
  }

  // #RGB / #RRGGBB（要求 # 前缀，避免把恰好为 3/6 位 HEX 的普通文本误当颜色）
  if (/^#[0-9a-f]{3}$|^#[0-9a-f]{6}$/i.test(input)) {
    const rgb = hexToRgb(input);
    if (rgb) return { ok: true, format: "hex", rgb };
  }

  if (/^rgba?\s*\(/i.test(input)) return parseRgbFunction(input);
  if (/^hsla?\s*\(/i.test(input)) return parseHslFunction(input);

  // 纯数字元组：3 或 4 个数字，按 RGB 解释（第 4 个值视为 alpha，忽略）
  const tokens = input
    .split(/[\s,]+/)
    .filter((t) => t.length > 0);
  if (tokens.length === 3 || tokens.length === 4) {
    if (tokens.every((t) => parseNumberToken(t) !== null)) {
      const rgb = parseChannelValues(tokens);
      if (rgb) return { ok: true, format: "tuple", rgb };
    }
  }

  return { ok: false, reason: UNKNOWN_REASON };
}
