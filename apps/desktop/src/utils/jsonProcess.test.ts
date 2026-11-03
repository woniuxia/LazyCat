import { describe, expect, it } from "vitest";
import {
  jsonParseErrorPosition,
  stringifyJsonForOperation,
  stringifyJsonWithSortedKeys,
  transformJsonText,
  type JsonOperation,
} from "./jsonProcess";

function transform(text: string, operation: JsonOperation): string {
  const result = transformJsonText(text, operation);
  if (!result.ok) throw result.error;
  return result.text;
}

describe("stringifyJsonWithSortedKeys", () => {
  it("sorts object fields recursively", () => {
    const value = {
      zebra: 1,
      alpha: { second: 2, first: 1 },
    };

    expect(stringifyJsonWithSortedKeys(value)).toBe(`{
  "alpha": {
    "first": 1,
    "second": 2
  },
  "zebra": 1
}`);
  });

  it("preserves array order while sorting fields in array items", () => {
    const value = [
      { b: 2, a: 1 },
      { d: 4, c: 3 },
    ];

    expect(JSON.parse(stringifyJsonWithSortedKeys(value))).toEqual([
      { a: 1, b: 2 },
      { c: 3, d: 4 },
    ]);
  });

  it("sorts numeric-looking field names lexicographically", () => {
    expect(stringifyJsonWithSortedKeys({ "2": "two", "10": "ten" })).toBe(`{
  "10": "ten",
  "2": "two"
}`);
  });

  it("serializes primitive JSON values unchanged", () => {
    expect(stringifyJsonWithSortedKeys(null)).toBe("null");
    expect(stringifyJsonWithSortedKeys("text")).toBe('"text"');
    expect(stringifyJsonWithSortedKeys(42)).toBe("42");
  });
});

describe("stringifyJsonForOperation", () => {
  it("formats with two-space indentation", () => {
    expect(stringifyJsonForOperation({ b: 2, a: 1 }, "format")).toBe(`{
  "b": 2,
  "a": 1
}`);
  });

  it("minifies without whitespace", () => {
    expect(stringifyJsonForOperation({ b: 2, a: 1 }, "minify")).toBe('{"b":2,"a":1}');
  });

  it("sorts object fields recursively", () => {
    expect(stringifyJsonForOperation({ b: 2, a: { d: 4, c: 3 } }, "sort")).toBe(`{
  "a": {
    "c": 3,
    "d": 4
  },
  "b": 2
}`);
  });
});

describe("transformJsonText", () => {
  it("applies each operation to parsed text", () => {
    expect(transform('{"b":2,"a":1}', "format")).toBe(`{
  "b": 2,
  "a": 1
}`);
    expect(transform('{"b": 2, "a": 1}', "minify")).toBe('{"b":2,"a":1}');
    expect(transform('{"b":2,"a":1}', "sort")).toBe(`{
  "a": 1,
  "b": 2
}`);
  });

  it("returns the parse error instead of throwing", () => {
    const result = transformJsonText('{"a":', "format");
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toBeInstanceOf(SyntaxError);
  });
});

describe("jsonParseErrorPosition", () => {
  it("converts a position error on the first line", () => {
    expect(jsonParseErrorPosition('{"a":}', "Unexpected token } in JSON at position 5")).toEqual({
      line: 1,
      column: 6,
    });
  });

  it("converts a position error on later lines", () => {
    const text = '{\n  "a": 1,\n  "b": }';
    expect(jsonParseErrorPosition(text, "Unexpected token } in JSON at position 19")).toEqual({
      line: 3,
      column: 8,
    });
  });

  it("clamps out-of-range positions to the end of the text", () => {
    expect(jsonParseErrorPosition('{"a"', "Unexpected token x in JSON at position 999")).toEqual({
      line: 1,
      column: 5,
    });
  });

  it("returns null for messages without a position", () => {
    expect(jsonParseErrorPosition('{"a":}', "Unexpected end of JSON input")).toBeNull();
    expect(jsonParseErrorPosition('{"a":}', "expected value at line 3 column 2")).toBeNull();
  });

  it("handles positions pointing at a trailing newline", () => {
    expect(jsonParseErrorPosition("a\n", "Unexpected token x in JSON at position 2")).toEqual({
      line: 2,
      column: 1,
    });
  });
});
