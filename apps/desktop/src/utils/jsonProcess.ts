import type { JsonLocation } from "./jsonSchema";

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
