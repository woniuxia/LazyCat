import hljs from "highlight.js/lib/core";
import nginx from "highlight.js/lib/languages/nginx";
import "highlight.js/styles/github.css";

if (!hljs.getLanguage("nginx")) {
  hljs.registerLanguage("nginx", nginx);
}

export function escapeHtml(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** 用已注册语言高亮代码；未知语言退回转义后的纯文本，避免输出原始 HTML。 */
export function highlightCode(code: string, language = "nginx"): string {
  if (!code) return "";
  const normalized = language.trim().toLowerCase();
  if (!normalized || !hljs.getLanguage(normalized)) {
    return escapeHtml(code);
  }
  return hljs.highlight(code, { language: normalized, ignoreIllegals: true }).value;
}
