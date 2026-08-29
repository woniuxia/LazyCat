# E5 result: high-frequency cycling and environment checks after E4

Status: cycling gate passed on 2026-08-29; mixed DPI not testable on this
machine; IME manual checklist pending.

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

## Decision

The last E3 crash signature tied to rebuild paths (FemtoVG texture) did not
reproduce under 100 heavy create/destroy cycles on the persistent-container
route. Mixed DPI and IME remain the two open environment gates before any
product-direction decision.
