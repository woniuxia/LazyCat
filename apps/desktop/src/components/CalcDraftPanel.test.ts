import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const panelSource = readFileSync(new URL("./CalcDraftPanel.vue", import.meta.url), "utf8");
const panelsCss = readFileSync(new URL("../styles/panels.css", import.meta.url), "utf8");
const responsiveCss = readFileSync(new URL("../styles/responsive.css", import.meta.url), "utf8");

function cssRule(source: string, selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return source.match(new RegExp(`(?:^|\\n)\\s*${escaped}\\s*\\{[\\s\\S]*?\\n\\}`))?.[0] ?? "";
}

describe("CalcDraftPanel", () => {
  it("places the input band and actions above the history list", () => {
    const inputIndex = panelSource.indexOf("calc-row calc-row-active");
    const actionsIndex = panelSource.indexOf("calc-draft-actions");
    const listIndex = panelSource.indexOf("calc-draft-list");

    expect(inputIndex).toBeGreaterThan(-1);
    expect(actionsIndex).toBeGreaterThan(inputIndex);
    expect(listIndex).toBeGreaterThan(actionsIndex);
  });

  it("keeps the pending preview out of the input band and inside the actions row", () => {
    const inputBand = panelSource.slice(
      panelSource.indexOf("calc-row calc-row-active"),
      panelSource.indexOf("calc-draft-actions"),
    );
    const actionsRow = panelSource.slice(
      panelSource.indexOf("calc-draft-actions"),
      panelSource.indexOf("calc-draft-list"),
    );

    expect(inputBand).not.toContain("calc-result-pending");
    expect(actionsRow).toContain("calc-result-pending");
  });

  it("keeps the panel height-bounded so the input band cannot scroll away", () => {
    const rule = cssRule(panelsCss, ".calc-draft");

    expect(rule).toContain("flex: 1;");
    expect(rule).toContain("min-height: 0;");
    expect(rule).toContain("grid-template-rows: auto auto minmax(120px, 1fr);");
  });

  it("keeps the history list the single scroll owner", () => {
    const rule = cssRule(panelsCss, ".calc-draft-list");

    expect(rule).toContain("min-height: 0;");
    expect(rule).toContain("overflow: hidden auto;");
    expect(rule).toContain("overscroll-behavior: contain;");
    expect(rule).not.toContain("overflow: visible");
  });

  it("renders the top band as a neutral header rather than a highlighted row", () => {
    const rule = cssRule(panelsCss, ".calc-row-active");

    expect(rule).toContain("border: 1px solid var(--lc-border);");
    expect(rule).not.toContain("var(--lc-border-active)");
    expect(rule).not.toContain("rgba(14, 165, 233, 0.06)");
  });

  it("hands the scroll back to the tab page on short windows so history stays reachable", () => {
    expect(panelsCss).toContain("@media (max-height: 560px)");
    expect(responsiveCss).toContain("@media (max-width: 1000px) and (max-height: 620px)");

    for (const [source, query] of [
      [panelsCss, "@media (max-height: 560px)"],
      [responsiveCss, "@media (max-width: 1000px) and (max-height: 620px)"],
    ] as const) {
      const block = source.slice(source.indexOf(query));
      expect(block).toContain("grid-template-rows: auto auto auto;");
      expect(block).toContain("overflow: visible;");
    }
  });

  it("collapses the history box when there is nothing to scroll", () => {
    expect(panelsCss).toContain(".calc-draft:has(> .calc-draft-list > .el-empty)");
  });
});
