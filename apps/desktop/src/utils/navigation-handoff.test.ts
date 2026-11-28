import { describe, expect, it } from "vitest";
import type { HotkeyNavigatePayload } from "./hotkeyNavigate";
import { resolveHotkeyNavigation } from "./navigation-handoff";

const isRealToolId = (toolId: string) =>
  new Set(["formatter", "todo", "data-dictionary"]).has(toolId);

function hotkey(overrides: Partial<HotkeyNavigatePayload> = {}): HotkeyNavigatePayload {
  return {
    target: "formatter",
    didMoveToCursorMonitor: false,
    wasWindowVisible: false,
    wasWindowFocused: false,
    ...overrides,
  };
}

describe("navigation handoff", () => {
  it("resolves focus and prefill from one hotkey intent", () => {
    expect(
      resolveHotkeyNavigation(
        hotkey({
          target: "todo",
          itemId: "12",
          text: "来自 Spotlight",
          source: "clipboard-suggestion",
        }),
        isRealToolId,
      ),
    ).toMatchObject({
      targetToolId: "todo",
      focus: { kind: "todo", itemId: 12 },
      pendingInput: { toolId: "todo", text: "来自 Spotlight", source: "clipboard-suggestion" },
    });
  });

  it("does not create focus for invalid ids or unknown sources", () => {
    expect(
      resolveHotkeyNavigation(
        hotkey({ target: "todo", itemId: "0", text: "x", source: "keyword" }),
        isRealToolId,
      ),
    ).toMatchObject({ targetToolId: "todo" });
    expect(
      resolveHotkeyNavigation(
        hotkey({ target: "todo", itemId: "0", text: "x", source: "keyword" }),
        isRealToolId,
      ),
    ).not.toHaveProperty("pendingInput");
  });
});
