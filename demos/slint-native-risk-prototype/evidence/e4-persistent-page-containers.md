# E4 result: persistent per-tab page containers pass the dynamic-tab gates

Status: passed hard gate on 2026-08-29 (third route, not tried in E3).

## Environment

- Windows reported as Windows 10 Pro, version 2009, build 26200, 64-bit.
- Rust 1.93.1, `x86_64-pc-windows-msvc`.
- Slint and `slint-build` locked to official stable 1.17.1 (unchanged from E3).
- Isolated prototype only; no LazyCat process, database, or user directory.

## Route under test

E3 tested two routes: retaining one pre-created component handle and moving it
between `ComponentContainer` parents (recursion panic), and rebuilding a fresh
handle inside the factory on every switch (state loss plus FemtoVG texture
panic). E4 uses the third option the E3 gate explicitly allowed — keep page
trees alive:

- `MainWindow` owns a fixed pool of 12 `ComponentContainer` slots, one per tool
  in the catalog. Each slot renders only while it is the active slot; visibility
  is the sole switch signal.
- Opening a tool assigns its factory into its slot exactly once; the container
  creates the component there and the instance never moves to another parent
  tree and is never recreated while the tab stays open.
- Closing a tab clears that slot's factory back to the default, which destroys
  the component. Reopening creates a fresh instance with default state.
- No Rust-side snapshot exists any more: state continuity is the live component
  itself. The E3 "outgoing weak handle cannot upgrade after ownership transfer"
  blocker does not apply because ownership never transfers.
- Focus hygiene: before a switch or close re-renders the workspace, the Rust
  layer invokes the window-level `blur-active` callback, which focuses an inert
  `FocusScope` owned by `MainWindow` itself. Focus therefore lands on an
  always-visible main-window node, never inside a page subtree that is about to
  be hidden.

## Gate results (final build; all commands exit zero)

The smokes were review-hardened after a first passing run: steps are dispatched
through a `Step` enum, every verification is fail-closed (a step that never
executes counts as failure, not success), and `--state-smoke` now also asserts
cross-page isolation and uses the `select-tab` strip path instead of re-opening.

| Smoke | Runs | Result |
| --- | --- | --- |
| `--state-smoke`: open tool 0 -> probe -> open tool 1 -> assert tool 1 did NOT inherit the probe (isolation) -> `select-tab` back to tool 0 -> assert probe retained | 10 | 10/10 passed; E3 expected this smoke to fail by design |
| `--focus-smoke`: open/focus probe alternating with real frames; exit code plus stderr grep for E3 signatures (`not in the node list`, `Recursion detected`, `Unable to create Texture`) | 20 | 20/20 passed, 0/20 signature hits (E3 route 1: 9/20 crashed) |
| `--cycle-smoke` (new in E4): probe -> close tab -> reopen -> assert reopened page carries default state; fail-closed | 10 | 10/10 passed, no FemtoVG texture panic on the destroy/recreate path |
| `--startup-smoke`: 12 tabs opened in quick succession | 3 | 3/3 passed |
| Unit test `workspace_keeps_pages_alive_until_close` | - | passed (identity retained across selects, new identity and reused slot after close/reopen) |

An earlier build with weaker assertions had also passed state 11/11, cycle
11/11, and startup 4/4; only the hardened-build numbers above are claimed. A
shown-window screenshot on the final build, taken during `--state-smoke` after
the `select-tab` switch-back frame, visually confirmed the retained probe draft
and `Context C` selection on the re-selected page.

## Boundaries and open risks

- `ListView` inside `ComponentContainer` still triggers the E3 startup
  recursive layout; pages keep the non-virtualized `ScrollView` workaround. The
  missing virtualized long-list primitive remains a real product gap.
- The FemtoVG `Unable to create Texture object` panic was observed in E3 under
  repeated rebuilds. This route never rebuilds while a tab stays open, and the
  single destroy/recreate cycle in `--cycle-smoke` passed; high-frequency
  cycling is now covered separately by `--loop-smoke` in
  [`e5-cycling-and-environment.md`](e5-cycling-and-environment.md).
- `--cycle-smoke` asserts the reopened page shows default state; actual
  component destruction is inferred from the cleared slot factory and the fresh
  instance identity in the unit test, not observed directly.
- `--focus-smoke` proves crash-freedom (exit code) and absence of the E3 stderr
  signatures; it does not exercise IME, mixed DPI, or keyboard input beyond the
  focus probes.
- Switching tabs does not refocus the incoming editor by design; keyboard input
  needs a click or the focus probe.
- The pool has exactly one slot per catalog tool (12). A tool opens at most one
  session; opening an already-open tool activates the existing page. Doubling
  sessions per tool would need a larger pool, not new machinery.
- Verification combined automated smokes with two screenshot observations
  (initial render and post-switch render). A full manual matrix (IME, mixed
  DPI, drag, resize during switch) has not been run.

## Decision

The E3 hard gates for dynamic heterogeneous tool tabs — state continuity on
switch, valid focus, crash-free keyboard path, and destroy-on-close — are met
on Slint 1.17.1 by the persistent per-tab container route with a small, fixed
interface (slot model plus page callbacks). The E3 veto no longer applies to
this route. Whether LazyCat resumes a native Slint GUI direction remains a
product decision outside this prototype.
