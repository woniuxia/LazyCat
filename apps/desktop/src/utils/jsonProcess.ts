import type { JsonLocation } from "./jsonSchema";

/** JSON→JSON 处理方式：工作台同一时间只有一种处于生效状态。 */
export type JsonOperation = "format" | "minify" | "sort";

/** 解析并转换的结果：非法 JSON 不抛异常，由调用方决定提示还是静默。 */
export type JsonTransformResult = { ok: true; text: string } | { ok: false; error: unknown };

/**
 * 浏览器端 JSON.parse 的错误是 V8 风格、只有字符偏移没有行列
 * （如 "Unexpected token } in JSON at position 12"），且 "Unexpected end of JSON input"
 * 等消息不含偏移。据此把偏移换算成相对 text 的 1 基行列；无法换算返回 null。
 */
export function jsonParseErrorPosition(text: string, message: string): JsonLocation | null {
  const match = message.match(/in JSON at position (\d+)/i);
  if (!match) return null;
  const position = Math.min(Number(match[1]), text.length);
  const prefix = text.slice(0, position);
  const lastBreak = prefix.lastIndexOf("\n");
  return lastBreak < 0
    ? { line: 1, column: position + 1 }
    : { line: prefix.split("\n").length, column: position - lastBreak };
}

/**
 * 递归收集 JSON 对象字段，再利用 replacer 的属性列表稳定控制各层输出顺序。
 * 数组索引不参与排序，数组元素仍按原顺序序列化。
 */
export function stringifyJsonWithSortedKeys(value: unknown, space = 2): string {
  const keys = new Set<string>();

  function collectKeys(current: unknown) {
    if (Array.isArray(current)) {
      current.forEach(collectKeys);
      return;
    }
    if (current === null || typeof current !== "object") return;

    for (const [key, child] of Object.entries(current)) {
      keys.add(key);
      collectKeys(child);
    }
  }

  collectKeys(value);
  return JSON.stringify(value, [...keys].sort(), space);
}

/** 按处理方式序列化 JSON 值；format/minify/sort 共用一个入口，避免三处语义漂移。 */
export function stringifyJsonForOperation(
  value: unknown,
  operation: JsonOperation,
  space = 2,
): string {
  switch (operation) {
    case "format":
      return JSON.stringify(value, null, space);
    case "minify":
      return JSON.stringify(value);
    case "sort":
      return stringifyJsonWithSortedKeys(value, space);
  }
}

/**
 * 解析文本并按处理方式序列化；解析失败返回错误而不是抛出。
 * 自动路径（粘贴）据此静默跳过，显式路径再取 error 做提示与定位。
 */
export function transformJsonText(text: string, operation: JsonOperation): JsonTransformResult {
  try {
    return { ok: true, text: stringifyJsonForOperation(JSON.parse(text), operation) };
  } catch (error) {
    return { ok: false, error };
  }
}
