# E5 result: high-frequency cycling and environment checks after E4

Status: cycling gate passed; IME manual pass completed on 2026-08-29 with the
selection-highlight gap accepted as not required; mixed DPI remains untested
(single-display machine).

## Environment

Same as E4: Windows 10 Pro build 26200, Rust 1.93.1, Slint 1.17.1, isolated
prototype.

## High-frequency open/close cycling

E4's open boundary: the FemtoVG `Unable to create Texture object` panic in E3
appeared under repeated rebuilds, and `--cycle-smoke` covered only a single
destroy/recreate. E5 adds `--loop-smoke`: after the standard startup pages, it
performs 100 close/reopen cycles of the heaviest page (the 2,000-row list
tool), one step every 40 ms with real event-loop frames between steps, then
asserts the finally recreated page still accepts and reads back the probe
(fail-closed: a verification step that never executes counts as failure).

Results:

- Run 1: 100 create/destroy cycles in 250.3 s (debug build), final page
  interactive, exit 0, no FemtoVG texture panic, no recursion panic, no
  focus-id errors.
- Run 2: 100 cycles in 274.1 s, exit 0, same clean stderr.

Two process findings along the way:

- The first run "failed" because a fixed safety timeout (estimated from the
  40 ms step budget) quit the event loop before the verification step ran. The
  fail-closed design caught it instead of reporting a vacuous pass; the fix
  removed the fixed timeout since the loop always self-terminates.
- Performance observation: ~1.25 s per create+destroy cycle of the 2,000-row
  page in a debug build. This is the non-virtualized `ScrollView` workaround
  costing real time and reinforces that the missing virtualized long-list
  primitive is a genuine product gap, not a cosmetic one.

## Mixed DPI / multi-display

The test machine reports a single display (2560x1440). Crossing displays with
different DPI factors cannot be exercised here. Remains open for a docking /
multi-monitor environment.

## IME (Chinese input)

Cannot be exercised through synthetic input; requires manual typing. Checklist
given to the user (results to be appended):

1. Type Chinese into the text tool's TextEdit; composition and commit work,
   no mojibake.
2. Type Chinese into form LineEdits and the list filter LineEdit.
3. After entering Chinese, switch tabs away and back; draft retained.
4. With a selection and both scroll positions moved, switch away and back;
   selection and scroll positions retained.
5. Close the tab and reopen; content is gone.
6. Watch the IME candidate window position while typing inside the embedded
   page; no flicker or offset.

### Manual findings (user-reported, 2026-08-29)

All checklist items were executed by the user:

- Items 1-2: Chinese IME composition and commit work in the TextEdit, form
  LineEdits, and the list filter; no mojibake.
- Item 3: Chinese drafts survive tab switches.
- Item 4, partial pass, accepted: after switching tabs away and back, the
  draft text, both scroll positions, and the ComboBox / row selection
  (the E3 gate's `selection-index`) are all retained, but the TextEdit
  selection highlight is gone. Expected under the current design: switching
  deliberately moves focus to the main-window focus sink via `blur-active`,
  and a Slint TextEdit drops its selection highlight on focus loss. The
  selected character range was never modelled in `PageState` and Slint 1.17.1
  exposes no editable selection range, so it cannot be restored
  programmatically. Recorded as a UX trade-off of the blur hygiene, not a
  defect in the container mechanism. The user judged the selection highlight
  not required, so no design change is made.
- Item 5: closing and reopening clears the content back to defaults.
- Item 6: the IME candidate window follows the caret inside the embedded page
  with no visible offset or flicker.

## Decision

Stage A (residual-risk verification) is complete except mixed DPI, which needs
multi-monitor hardware this machine does not have. IME — explicitly frozen by
E3 — works end to end on the persistent-container route: composition, commit,
candidate positioning, draft retention across switches, and destroy-on-close.
Across E4 and E5, no Slint 1.17.1 crash signature recorded in E3 (focus-id
errors, recursion panic, FemtoVG texture panic) reproduces on this route. The
remaining question is the product decision: a real-tool pilot (B) or archiving
the prototype (C), with mixed DPI re-checked before any release-shaped
commitment.
