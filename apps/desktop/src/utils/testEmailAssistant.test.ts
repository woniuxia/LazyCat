import { describe, expect, it } from "vitest";
import {
  BUILTIN_TEST_EMAIL_TEMPLATE_ID,
  BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
  DEFAULT_TEST_EMAIL_TITLE_TEMPLATE,
  SALUTATION_PLACEHOLDER,
  SYSTEM_NAME_PLACEHOLDER,
  extractPlaceholders,
  getFillablePlaceholders,
  getMissingPlaceholders,
  hasTestEmailTemplateNameConflict,
  isMultilineFieldName,
  isTemplateOwnedPlaceholder,
  mergePlaceholders,
  normalizeTestEmailBodyTemplates,
  renderEmailTemplate,
  renderEmailTitle,
} from "./testEmailAssistant";

describe("test email assistant body template utilities", () => {
  it("filters invalid roots and entries", () => {
    expect(normalizeTestEmailBodyTemplates(null)).toEqual([]);
    expect(normalizeTestEmailBodyTemplates({})).toEqual([]);
    expect(
      normalizeTestEmailBodyTemplates([
        null,
        [],
        new Date(),
        { id: 1, name: "模板", content: "正文" },
        { id: "", name: "模板", content: "正文" },
        { id: "id-1", name: " ", content: "正文" },
        { id: "id-2", name: "模板", content: " \n " },
        { id: BUILTIN_TEST_EMAIL_TEMPLATE_ID, name: "伪默认模板", content: "默认正文" },
        { id: "id-3", name: "有效模板", content: "正文" },
      ]),
    ).toEqual([
      {
        id: BUILTIN_TEST_EMAIL_TEMPLATE_ID,
        name: BUILTIN_TEST_EMAIL_TEMPLATE_NAME,
        content: "默认正文",
        systemName: "",
        salutation: "",
      },
      {
        id: "id-3",
        name: "有效模板",
        content: "正文",
        systemName: "",
        salutation: "",
      },
    ]);
  });

  it("keeps trimmed template presets and drops non-text ones", () => {
    expect(
      normalizeTestEmailBodyTemplates([
        {
          id: "id-1",
          name: "模板",
          content: "正文",
          systemName: "  OA系统  ",
          salutation: " 张工 ",
        },
        { id: "id-2", name: "旧模板", content: "旧正文" },
        { id: "id-3", name: "异常模板", content: "正文", systemName: 42, salutation: null },
      ]),
    ).toEqual([
      { id: "id-1", name: "模板", content: "正文", systemName: "OA系统", salutation: "张工" },
      { id: "id-2", name: "旧模板", content: "旧正文", systemName: "", salutation: "" },
      { id: "id-3", name: "异常模板", content: "正文", systemName: "", salutation: "" },
    ]);
  });

  it("trims names while preserving content exactly", () => {
    expect(
      normalizeTestEmailBodyTemplates([
        { id: "id-1", name: "  发布通知  ", content: "  第一行\n第二行  " },
      ]),
    ).toEqual([
      {
        id: "id-1",
        name: "发布通知",
        content: "  第一行\n第二行  ",
        systemName: "",
        salutation: "",
      },
    ]);
  });

  it("deduplicates ids and case-insensitive trimmed names in first-seen order", () => {
    expect(
      normalizeTestEmailBodyTemplates([
        { id: "id-1", name: "模板 A", content: "正文 1" },
        { id: "id-1", name: "模板 B", content: "重复 id" },
        { id: "id-2", name: "  模板 a ", content: "重复名称" },
        { id: "id-3", name: "模板 C", content: "正文 3" },
      ]),
    ).toEqual([
      { id: "id-1", name: "模板 A", content: "正文 1", systemName: "", salutation: "" },
      { id: "id-3", name: "模板 C", content: "正文 3", systemName: "", salutation: "" },
    ]);
  });

  it("detects normalized name conflicts and can exclude the current template", () => {
    const templates = [
      { id: "id-1", name: "发布通知", content: "正文 1", systemName: "", salutation: "" },
      { id: "id-2", name: "回归测试", content: "正文 2", systemName: "", salutation: "" },
    ];

    expect(hasTestEmailTemplateNameConflict(templates, "  发布通知  ")).toBe(true);
    expect(hasTestEmailTemplateNameConflict(templates, "回归测试", "id-2")).toBe(false);
    expect(hasTestEmailTemplateNameConflict(templates, "新模板")).toBe(false);
  });
});

describe("test email assistant placeholder utilities", () => {
  it("normalizes whitespace and deduplicates placeholders in first-seen order", () => {
    expect(extractPlaceholders("{{ 名称 }} / {{名称}} / {{步骤}} / {{ 名称 }}")).toEqual([
      "名称",
      "步骤",
    ]);
    expect(mergePlaceholders("{{Word}} {{共享}}", "{{共享}} {{邮件}} {{Word}}")).toEqual([
      "Word",
      "共享",
      "邮件",
    ]);
  });

  it("rejects empty, multiline, and nested candidates", () => {
    expect(extractPlaceholders("{{}} {{  }} {{跨\n行}} {{外{{内}}}} {{ok}}")).toEqual(["ok"]);
  });

  it("reports only blank required values", () => {
    expect(
      getMissingPlaceholders(["称呼", "内容", "步骤"], { 称呼: "张三", 内容: " ", 步骤: "完成" }),
    ).toEqual(["内容"]);
  });

  it("recognizes semantic fields that need multiline input", () => {
    expect(isMultilineFieldName("功能需求内容")).toBe(true);
    expect(isMultilineFieldName("测试步骤")).toBe(true);
    expect(isMultilineFieldName("补充说明")).toBe(true);
    expect(isMultilineFieldName("字段描述")).toBe(true);
    expect(isMultilineFieldName("备注信息")).toBe(true);
    expect(isMultilineFieldName("应用系统名称")).toBe(false);
  });

  it("renders values including special characters and multiline text", () => {
    expect(renderEmailTemplate("{{称呼}}：{{内容}}", { 称呼: "张三", 内容: "A & <B>\nC" })).toBe(
      "张三：A & <B>\nC",
    );
  });
});

describe("test email assistant fillable field utilities", () => {
  it("marks the template-owned placeholders", () => {
    expect(isTemplateOwnedPlaceholder(SYSTEM_NAME_PLACEHOLDER)).toBe(true);
    expect(isTemplateOwnedPlaceholder(SALUTATION_PLACEHOLDER)).toBe(true);
    expect(isTemplateOwnedPlaceholder("功能需求内容")).toBe(false);
  });

  it("merges Word and email placeholders while excluding template-owned ones", () => {
    expect(
      getFillablePlaceholders(
        [SYSTEM_NAME_PLACEHOLDER, "功能需求内容", SALUTATION_PLACEHOLDER],
        ["称呼", "功能需求内容", "测试步骤"],
      ),
    ).toEqual(["功能需求内容", "测试步骤"]);
  });

  it("keeps Word order first and tolerates either side being empty", () => {
    expect(getFillablePlaceholders(["乙", "甲"], ["甲", "丙"])).toEqual(["乙", "甲", "丙"]);
    expect(getFillablePlaceholders([], ["甲"])).toEqual(["甲"]);
    expect(getFillablePlaceholders([SYSTEM_NAME_PLACEHOLDER], [])).toEqual([]);
  });
});

describe("test email assistant title utilities", () => {
  it("joins the system name with the fixed title suffix", () => {
    expect(renderEmailTitle({ 应用系统名称: "OA系统" })).toBe("OA系统功能优化测试");
  });

  it("trims the system name edges and keeps inner whitespace", () => {
    expect(renderEmailTitle({ 应用系统名称: "  OA 系统  " })).toBe("OA 系统功能优化测试");
  });

  it("keeps the placeholder instead of building a partial title", () => {
    expect(renderEmailTitle({})).toBe(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE);
    expect(renderEmailTitle({ 应用系统名称: "" })).toBe("{{应用系统名称}}功能优化测试");
    expect(renderEmailTitle({ 应用系统名称: "   " })).toBe(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE);
  });

  it("ignores unrelated fields", () => {
    expect(renderEmailTitle({ 功能需求内容: "需求 A" })).toBe(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE);
    expect(renderEmailTitle({ 功能需求内容: "需求 A", 应用系统名称: "支付系统" })).toBe(
      "支付系统功能优化测试",
    );
  });
});
