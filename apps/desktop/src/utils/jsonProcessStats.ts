export interface JsonTextStats {
  lines: number;
  bytes: number;
  nodes: number | null;
}

/**
 * JSON 节点数（不含根节点）：对象每个字段计 1、数组每个元素计 1；
 * 字段/元素的值若是对象或数组，递归计入其内部节点。
 * 例如 {"a":1} → 1；[1,2] → 2；{a:{b:1}} → 2；{} → 0。
 * 采用迭代 DFS，深嵌套文档不会栈溢出。
 */
export function countJsonNodes(value: unknown): number {
  let count = 0;
  const stack: unknown[] = [value];
  while (stack.length > 0) {
    const current = stack.pop();
    if (Array.isArray(current)) {
      count += current.length;
      for (const item of current) {
        if (item !== null && typeof item === "object") stack.push(item);
      }
    } else if (current !== null && typeof current === "object") {
      const entries = Object.entries(current);
      count += entries.length;
      for (const [, child] of entries) {
        if (child !== null && typeof child === "object") stack.push(child);
      }
    }
  }
  return count;
}

/** 文本体量统计：空/纯空白返回 null（空态不显示）；解析成功才记节点数。 */
export function jsonTextStats(text: string): JsonTextStats | null {
  if (!text.trim()) return null;
  const lines = text.split("\n").length;
  const bytes = new TextEncoder().encode(text).length;
  let nodes: number | null = null;
  try {
    nodes = countJsonNodes(JSON.parse(text));
  } catch {
    // XML / YAML 或解析失败：仅显示行数与字节数
  }
  return { lines, bytes, nodes };
}

/** 字节格式化：B / KB / MB，1 位小数。 */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
