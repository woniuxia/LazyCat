export const DEFAULT_TEST_EMAIL_TEMPLATE =
  "{{称呼}}：\n\n{{功能需求内容}}已完成开发与自测，现提请测试。\n\n测试步骤：\n{{测试步骤}}\n\n请协助验证，如有问题请及时反馈，谢谢。";

export const DEFAULT_TEST_EMAIL_TITLE_TEMPLATE = "{{应用系统名称}}功能优化测试";

export const BUILTIN_TEST_EMAIL_TEMPLATE_ID = "builtin-default";
export const BUILTIN_TEST_EMAIL_TEMPLATE_NAME = "默认模板";

export const SYSTEM_NAME_PLACEHOLDER = "应用系统名称";
export const SALUTATION_PLACEHOLDER = "称呼";

export interface TestEmailBodyTemplate {
  id: string;
  name: string;
  content: string;
  systemName: string;
  salutation: string;
}

const PLACEHOLDER_OPEN = "{{";
const PLACEHOLDER_CLOSE = "}}";
const MULTILINE_FIELD_KEYWORDS = ["内容", "步骤", "说明", "描述", "备注"] as const;

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== "object") return false;
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

export function normalizeTestEmailBodyTemplates(value: unknown): TestEmailBodyTemplate[] {
  if (!Array.isArray(value)) return [];

  const templates: TestEmailBodyTemplate[] = [];
  const seenIds = new Set<string>();
  const seenNames = new Set<string>();

  for (const item of value) {
    if (!isPlainObject(item)) continue;
    const { id, name, content } = item;
    if (typeof id !== "string" || typeof name !== "string" || typeof content !== "string") {
      continue;
    }

    const isBuiltin = id === BUILTIN_TEST_EMAIL_TEMPLATE_ID;
    const trimmedName = isBuiltin ? BUILTIN_TEST_EMAIL_TEMPLATE_NAME : name.trim();
    const normalizedName = trimmedName.toLowerCase();
    if (!id.trim() || !trimmedName || !content.trim()) {
      continue;
    }
    if (seenIds.has(id) || (!isBuiltin && seenNames.has(normalizedName))) continue;

    seenIds.add(id);
    if (!isBuiltin) seenNames.add(normalizedName);
    templates.push({
      id,
      name: trimmedName,
      content,
      systemName: normalizePresetText(item.systemName),
      salutation: normalizePresetText(item.salutation),
    });
  }

  return templates;
}

function normalizePresetText(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

export function hasTestEmailTemplateNameConflict(
  templates: readonly TestEmailBodyTemplate[],
  name: string,
  excludedId?: string,
): boolean {
  const normalizedName = name.trim().toLowerCase();
  return templates.some(
    (template) =>
      template.id !== excludedId && template.name.trim().toLowerCase() === normalizedName,
  );
}

export function normalizePlaceholderName(rawName: string): string {
  return rawName.trim();
}

/** Finds only flat, single-line placeholders. Invalid nested candidates are skipped as a whole. */
export function extractPlaceholders(text: string): string[] {
  const names: string[] = [];
  const seen = new Set<string>();
  let cursor = 0;

  while (cursor < text.length) {
    const openIndex = text.indexOf(PLACEHOLDER_OPEN, cursor);
    if (openIndex < 0) break;

    const closeIndex = text.indexOf(PLACEHOLDER_CLOSE, openIndex + PLACEHOLDER_OPEN.length);
    if (closeIndex < 0) break;

    const rawName = text.slice(openIndex + PLACEHOLDER_OPEN.length, closeIndex);
    const name = normalizePlaceholderName(rawName);
    const isFlat = !rawName.includes("{") && !rawName.includes("}");
    const isSingleLine = !/[\r\n]/u.test(rawName);

    if (isFlat && isSingleLine && name && !seen.has(name)) {
      seen.add(name);
      names.push(name);
    }

    cursor = closeIndex + PLACEHOLDER_CLOSE.length;
  }

  return names;
}

export function mergePlaceholders(...sources: string[]): string[] {
  return sources.reduce<string[]>((merged, source) => {
    for (const name of extractPlaceholders(source)) {
      if (!merged.includes(name)) merged.push(name);
    }
    return merged;
  }, []);
}

export function isMultilineFieldName(name: string): boolean {
  return MULTILINE_FIELD_KEYWORDS.some((keyword) => name.includes(keyword));
}

/** System name and salutation belong to the email template, so they never appear as fillable fields. */
export function isTemplateOwnedPlaceholder(name: string): boolean {
  return name === SYSTEM_NAME_PLACEHOLDER || name === SALUTATION_PLACEHOLDER;
}

/** Merges Word and email placeholders into one fillable list, keeping first-seen order. */
export function getFillablePlaceholders(
  wordPlaceholders: readonly string[],
  emailPlaceholders: readonly string[],
): string[] {
  const names: string[] = [];
  for (const name of [...wordPlaceholders, ...emailPlaceholders]) {
    if (isTemplateOwnedPlaceholder(name) || names.includes(name)) continue;
    names.push(name);
  }
  return names;
}

export function getMissingPlaceholders(
  placeholders: readonly string[],
  values: Readonly<Record<string, string | undefined>>,
): string[] {
  return placeholders.filter((name) => !(values[name] ?? "").trim());
}

export function renderEmailTemplate(
  template: string,
  values: Readonly<Record<string, string | undefined>>,
): string {
  let cursor = 0;
  let rendered = "";

  while (cursor < template.length) {
    const openIndex = template.indexOf(PLACEHOLDER_OPEN, cursor);
    if (openIndex < 0) {
      rendered += template.slice(cursor);
      break;
    }

    rendered += template.slice(cursor, openIndex);
    const closeIndex = template.indexOf(PLACEHOLDER_CLOSE, openIndex + PLACEHOLDER_OPEN.length);
    if (closeIndex < 0) {
      rendered += template.slice(openIndex);
      break;
    }

    const rawName = template.slice(openIndex + PLACEHOLDER_OPEN.length, closeIndex);
    const name = normalizePlaceholderName(rawName);
    const isRecognized =
      !rawName.includes("{") && !rawName.includes("}") && !/[\r\n]/u.test(rawName) && !!name;
    rendered +=
      isRecognized && Object.prototype.hasOwnProperty.call(values, name)
        ? (values[name] ?? "")
        : template.slice(openIndex, closeIndex + PLACEHOLDER_CLOSE.length);
    cursor = closeIndex + PLACEHOLDER_CLOSE.length;
  }

  return rendered;
}

/**
 * Renders the email title from the shared field values. Only blank-trimmed values are passed to
 * the renderer, so an unfilled system name keeps its placeholder instead of a partial title.
 */
export function renderEmailTitle(values: Readonly<Record<string, string | undefined>>): string {
  const context: Record<string, string> = {};
  for (const name of extractPlaceholders(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE)) {
    const value = (values[name] ?? "").trim();
    if (value) context[name] = value;
  }
  return renderEmailTemplate(DEFAULT_TEST_EMAIL_TITLE_TEMPLATE, context);
}
