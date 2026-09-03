import { describe, expect, it } from "vitest";
import { countJsonNodes, formatBytes, jsonTextStats } from "./jsonProcessStats";

describe("countJsonNodes", () => {
  it("counts object fields and array elements but not the root", () => {
    expect(countJsonNodes({ a: 1 })).toBe(1);
    expect(countJsonNodes([1, 2])).toBe(2);
    expect(countJsonNodes({})).toBe(0);
    expect(countJsonNodes([])).toBe(0);
  });

  it("returns zero for primitive root values", () => {
    expect(countJsonNodes(42)).toBe(0);
    expect(countJsonNodes("text")).toBe(0);
    expect(countJsonNodes(null)).toBe(0);
    expect(countJsonNodes(true)).toBe(0);
  });

  it("counts nested nodes recursively", () => {
    expect(countJsonNodes({ a: { b: 1 }, c: [1, { d: null }] })).toBe(6);
    expect(countJsonNodes([{ x: [1] }, [2, [3]]])).toBe(7);
  });

  it("handles deep structures iteratively without stack overflow", () => {
    const root: Record<string, unknown> = {};
    let current = root;
    for (let i = 0; i < 50_000; i++) {
      current.next = {};
      current = current.next as Record<string, unknown>;
    }
    expect(() => countJsonNodes(root)).not.toThrow();
    expect(countJsonNodes(root)).toBe(50_000);
  });
});

describe("jsonTextStats", () => {
  it("returns null for empty or whitespace-only text", () => {
    expect(jsonTextStats("")).toBeNull();
    expect(jsonTextStats("   \n  ")).toBeNull();
  });

  it("counts lines and bytes with node count for valid JSON", () => {
    expect(jsonTextStats('{\n  "a": 1\n}')).toEqual({ lines: 3, bytes: 12, nodes: 1 });
    expect(jsonTextStats('{"a":1}')).toEqual({ lines: 1, bytes: 7, nodes: 1 });
    expect(jsonTextStats('"text"')).toEqual({ lines: 1, bytes: 6, nodes: 0 });
  });

  it("counts UTF-8 bytes for multibyte characters", () => {
    expect(jsonTextStats('"汉"')).toEqual({ lines: 1, bytes: 5, nodes: 0 });
  });

  it("keeps node count null when parsing fails", () => {
    const invalid = jsonTextStats("{invalid");
    expect(invalid?.nodes).toBeNull();
    expect(jsonTextStats("<note>xml</note>")).toEqual({ lines: 1, bytes: 16, nodes: null });
  });
});

describe("formatBytes", () => {
  it("formats byte sizes with units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1229)).toBe("1.2 KB");
    expect(formatBytes(1024 * 1024)).toBe("1.0 MB");
  });
});
