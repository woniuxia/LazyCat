import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = readFileSync(new URL("./JsonProcessPanel.vue", import.meta.url), "utf8");

describe("JsonProcessPanel source structure", () => {
  it("offers a text/tree segmented control defaulting to text", () => {
    expect(source).toContain("el-segmented");
    expect(source).toContain('{ label: "文本", value: "text" }');
    expect(source).toContain('{ label: "树形", value: "tree" }');
    expect(source).toContain('ref<InputMode>("text")');
  });

  it("guards tree mode behind the shared gate helper", () => {
    expect(source).toContain("canEnterJsonTree");
    expect(source).toContain("ElMessage.error(gate.reason)");
  });

  it("writes tree edits back to the input text immediately", () => {
    expect(source).toContain("JSON.stringify(value, null, 2)");
    expect(source).toContain("lastWrittenBack = text");
    expect(source).toContain("input.value = text");
  });

  it("treats unexpected input writes as a document change", () => {
    expect(source).toContain("if (text === lastWrittenBack) return");
    expect(source).toContain("已切回文本模式");
  });

  it("switches back to text mode before running text operations", () => {
    expect(source).toContain("function ensureTextMode()");
    expect(source).toContain("ensureTextMode();");
    expect(source).toContain("function selectOperation");
    expect(source.match(/@click="selectOperation\('/g)).toHaveLength(3);
  });

  it("treats formatting, minifying and sorting as one active operation", () => {
    expect(source).toContain('ref<JsonOperation>("format")');
    expect(source).toContain('aria-pressed="activeOperation');
    expect(source).toContain("activeOperation === 'format' ? 'primary' : ''");
    expect(source).toContain('@paste="onInputPaste"');
    expect(source).toContain("transformJsonText(input.value, activeOperation.value)");
  });

  it("offers recursive JSON field sorting through the active operation", () => {
    expect(source).toContain("@click=\"selectOperation('sort')\"");
    expect(source).toContain(">字段排序</el-button");
    expect(source).toContain("transformJsonText");
  });

  it("mounts the editable tree on the input side with depth 2", () => {
    expect(source).toContain("JsonTreeViewer");
    expect(source).toContain("editable");
    expect(source).toContain(':default-expand-depth="2"');
  });

  it("shows a read-only output tree toggle only for eligible JSON", () => {
    expect(source).toContain("outputTreeAvailable");
    expect(source).toMatch(/outputMode\.value = "text";/);
    expect(source).toContain(':copy-text="output"');
  });

  it("documents the number precision boundary", () => {
    expect(source).toContain("Number.MAX_SAFE_INTEGER");
  });

  it("upgrades input/output text areas to MonacoPane", () => {
    expect(source).toContain('from "./MonacoPane.vue"');
    expect(source).toContain('language="json"');
    expect(source).toContain("read-only");
    expect(source).toContain("inputEditorRef");
    expect(source).toContain("outputEditorRef");
  });

  it("locates parse failures to the failing line and column", () => {
    expect(source).toContain("parseJsonErrorLocation");
    expect(source).toContain("jsonParseErrorPosition");
    expect(source).toContain("focusLine(location.line, location.column)");
    expect(source).toContain("void nextTick(() => inputEditorRef.value?.focusLine");
  });

  it("backfills output into input through the external-input path", () => {
    expect(source).toMatch(/作为输入\s*<\/el-button/);
    expect(source).toContain(':disabled="!output"');
    expect(source).toContain('data-action="as-input"');
    expect(source).toContain("applyExternalInput(output.value)");
    expect(source).toContain('ElMessage.success("已回填到输入区")');
  });

  it("shows debounced input stats and immediate output stats", () => {
    expect(source).toContain('from "../utils/jsonProcessStats"');
    expect(source).toContain("jsonTextStats");
    expect(source).toContain("statsTimer = setTimeout");
    expect(source).toContain(", 300);");
    expect(source).toContain("column-stats");
    expect(source).toContain("inputStats");
    expect(source).toContain("outputStats");
    expect(source).toContain("outputStats.value = jsonTextStats(text);");
  });
});
