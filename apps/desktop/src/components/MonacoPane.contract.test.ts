import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = readFileSync(new URL("./MonacoPane.vue", import.meta.url), "utf8");

describe("MonacoPane paste wiring", () => {
  it("emits a paste event and disposes the listener with the editor", () => {
    expect(source).toContain('(event: "paste"): void');
    expect(source).toContain("onDidPaste");
    expect(source).toContain('emit("paste")');
    expect(source).toContain("pasteDisposable?.dispose()");
  });
});
