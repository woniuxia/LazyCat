Type: task
Labels: ready-for-agent

# 关注事项：结束关注复用快速输入、动作默认内容与一键清空

## Problem Statement

用户在处理关注事项的生命周期动作时，四个动作的输入区体验不一致，且重复输入成本高。

**结束关注拿不到快速输入。** 继续关注和确认完成的弹窗下方都有“快速输入”，用户点一下就填好常用措辞；结束关注的弹窗只有一个空的“结束原因”输入框。写结束原因时，用户只能每次手打同样的句子。当前代码里这个差异是**被一条测试刻意锁定的**（“结束关注时不提供结果类快速输入”）：当时的理由是模板池里是面向外部结果的措辞（已完成、已取消），出现在“结束原因”下方会造成“我停止跟踪”与“外部已完成”的语义混淆。

**三个动作每次都要从零开始写。** 继续关注、确认完成、结束关注各自最常用的内容其实高度固定，但三个弹窗都以空输入框打开。用户必须每次重新组织同一句话，或者手动去点模板——而点模板只是**追加**，无法替代“先有一句合理的默认内容”。

**填错了不能一键重来。** 预填内容一旦和手动输入、模板追加混在一起，用户想推翻重来时只能自己全选删除；进展弹窗的输入框同样没有任何清空手段。

## Solution

让关注事项的生命周期输入区在“可见的辅助手段”和“打开即合理”两件事上保持一致，且不改变任何领域规则。

**结束关注恢复快速输入。** 结束关注的弹窗重新显示与其他动作同一个快速输入模板池，用户写结束原因时能复用已有措辞。模板池继续是全局共享的单池，用户可新增、编辑、删除。

**三个动作有各自固定的默认内容。** 打开继续关注时输入框已预填“正在处理中”，确认完成预填“已完成”，结束关注预填“已取消”。这三条是**固定常量**，与用户可编辑的模板池完全解耦：模板池怎么增删、怎么按使用频率重排，都不会改变这三个默认值，因此同一动作每次打开看到的预填内容完全可预期。

**两个文本输入区都能一键清空。** 生命周期弹窗和记录进展弹窗的输入框都提供常驻的清空控件，清空只清空、不回填默认内容，也不弹提示；用户点“确认”时由既有的必填校验拦住空内容。

记录进展不做预填（不预填符合“进展是真实反馈”的语义），编辑进展既不加清空也不做预填，重新关注维持现状（不显示快速输入、不要求内容）。领域动作、数据库、IPC 和提醒语义零改动。

## User Stories

1. As a LazyCat user, I want 结束关注 to offer the same quick inputs as 继续关注 and 确认完成, so that writing a stop reason costs as little effort as the other lifecycle actions.
2. As a LazyCat user, I want the quick input template pool to remain one shared pool, so that I maintain my common phrasings in exactly one place.
3. As a LazyCat user, I want 打开继续关注 to already contain a sensible default progress text, so that I can confirm a routine round without typing.
4. As a LazyCat user, I want 打开确认完成 to be pre-filled with a completion result, so that confirming a known result is a one-click action.
5. As a LazyCat user, I want 打开结束关注 to be pre-filled with a stop reason, so that stopping tracking does not demand fresh wording.
6. As a LazyCat user, I want each lifecycle action to have its own fixed default text, so that what I see when the dialog opens is predictable.
7. As a LazyCat user, I want the three defaults to stay fixed no matter how I edit or reorder my quick input templates, so that my template maintenance never silently changes what a dialog pre-fills.
8. As a LazyCat user, I want the default text to be fully editable before submitting, so that a sensible default never blocks a precise wording.
9. As a LazyCat user, I want the default text to be replaced on every open rather than remembered from last time, so that each action starts from its own known state.
10. As a LazyCat user, I want clicking a quick input to append to the pre-filled content instead of replacing it, so that a default draft and a template phrase can be combined.
11. As a LazyCat user, I want duplicated text from combining a default with the same template phrase to be left alone rather than silently merged, so that my clicks always produce a visible effect.
12. As a LazyCat user, I want a persistent clear control on the lifecycle text area, so that I can discard pre-filled and accumulated text in one action.
13. As a LazyCat user, I want a persistent clear control on the 进展记录 text area, so that rewriting a long progress note does not require manual selection.
14. As a LazyCat user, I want clearing to leave the input empty instead of restoring the default text, so that I can tell the clear action actually worked.
15. As a LazyCat user, I want clearing not to raise an immediate error, so that I am not scolded while I am about to type.
16. As a LazyCat user, I want submitting an empty content after clearing to be rejected with the existing required-content message, so that no empty entry reaches the timeline.
17. As a LazyCat user, I want a previously shown validation error to disappear as soon as I start typing, so that the form stops complaining once I act.
18. As a LazyCat user, I want 结束关注 to still require a non-empty 结束原因, so that a stop decision is always explained in the timeline.
19. As a LazyCat user, I want 继续关注 to still require both content and a new 复查时间, so that rescheduling cannot create an empty history entry.
20. As a LazyCat user, I want 确认完成 to still require content, so that the basis of a confirmed 外部结果 remains visible.
21. As a LazyCat user, I want 重新关注 to keep its current behavior of not showing quick inputs and not requiring content, so that this change does not expand its scope.
22. As a LazyCat user, I want 记录进展 to open empty, so that a new 进展记录 never starts from words I did not write.
23. As a LazyCat user, I want 编辑进展 to open with the existing entry text and no clear control added, so that editing an existing record stays a focused correction.
24. As a LazyCat user, I want a stop reason I chose from a result-flavored template to be recorded as my free-text reason, so that the 关注状态 and 外部结果 stored by the domain never depend on that wording.
25. As a LazyCat user, I want the 外部结果 of a 结束关注 item to stay 未知, so that stopping tracking is never presented as an external completion.
26. As a LazyCat user, I want the timeline entry produced by each lifecycle action to render with its existing label, so that history remains readable.
27. As a LazyCat user, I want each action's default text to be recorded as ordinary authored content in the timeline, so that the history reflects exactly what the action submitted.
28. As a LazyCat user, I want quick inputs to keep appending on a new line rather than overwriting, so that multi-part notes stay intact.
29. As a LazyCat user, I want to keep adding, editing and deleting quick input templates, so that my own phrasing library keeps growing.
30. As a LazyCat user, I want a newly added template to appear in the 结束关注 dialog too, so that the shared pool is genuinely shared.
31. As a LazyCat user, I want editing a template to change it everywhere, so that I never maintain two copies of a phrase.
32. As a LazyCat user, I want duplicate template text to stay rejected on add and edit, so that the pool remains unambiguous.
33. As a LazyCat user, I want deleting a template to keep requiring confirmation, so that a shared phrase is not lost by a stray click.
34. As a LazyCat user, I want the maximum template length to keep applying, so that a template cannot become an essay that floods the input.
35. As a LazyCat user, I want clicking a template to keep counting as usage and keep affecting the pool ordering, so that my most useful phrases surface first.
36. As a LazyCat user, I want pre-filled default text not to count as template usage, so that the ordering reflects phrases I actually choose.
37. As a LazyCat user, I want to be able to submit pre-filled text without editing it, so that a one-click confirmation of a routine action is possible.
38. As a LazyCat user, I want an empty template pool to still let all three actions work with their default text, so that deleting every template does not break a workflow.
39. As a LazyCat user, I want the quick input area to render identically in 继续关注, 确认完成 and 结束关注, so that the dialogs feel like the same form with different fields.
40. As a LazyCat user, I want the quick input area to stay hidden in 重新关注, so that an action that needs no content does not pretend to need one.
41. As a LazyCat user, I want a failed lifecycle write to keep my edited input in the open dialog, so that a rejected action does not lose what I wrote.
42. As a LazyCat user, I want a failed template write to be reported explicitly, so that the application never pretends a quick input change succeeded.
43. As a LazyCat user, I want the clear control to be available regardless of whether the dialog is pre-filled or empty, so that its presence does not surprise me between actions.
44. As a LazyCat user, I want quick input templates to survive an application restart, so that my phrasing library is durable.
45. As a LazyCat user, I want this change to require no migration of my existing 关注事项 or timeline, so that upgrading cannot rewrite my history.
46. As an existing LazyCat user, I want 关注事项, Todo and notification behavior outside these dialogs to be unchanged, so that an input-area improvement does not regress the feature.
47. As a LazyCat user, I want the whole flow to keep working fully offline, so that input assistance never depends on a network or account.
48. As an LazyCat user, I want the improvement to work in the default light theme, the narrow-window layout and the dialog overflow case, so that the added controls do not degrade the existing visual baseline.

## Implementation Decisions

- Scope is a renderer-only change to the 关注事项 panel and its quick input component. The Rust 关注事项 domain module, SQLite schema, IPC channel contracts and the reminder scheduler are not touched.
- The quick input visibility rule for lifecycle dialogs expands from 继续关注 / 确认完成 to also include 结束关注. 重新关注 continues to render no quick input area and to require no content.
- 结束关注 reuses the existing global 快速输入模板 pool. The previously recorded reason for withholding it — result-flavored templates appearing under a “结束原因” label — is deliberately retired: the domain stores 关注状态 and 外部结果 (see ADR 0009: 结束关注 keeps 外部结果 unknown), so a free-text reason can never write a result, and withholding the pool only cost the user typing effort.
- Three fixed default content constants are introduced for the lifecycle actions: 继续关注, 确认完成 and 结束关注. They are compile-time constants in the renderer, deliberately **decoupled from the 快速输入模板 pool** so that user template maintenance cannot change what a dialog pre-fills.
- Default text is written into the lifecycle content field at the moment the dialog opens, replacing whatever the field held before. No default is applied to 记录进展 or 编辑进展.
- Pre-filling is not a template usage: it does not increment any 快速输入模板 usage count and does not affect pool ordering.
- Appending a template to pre-filled text keeps the existing append-on-new-line behavior with no implicit de-duplication. A user who combines a default with the identical template phrase gets the phrase twice and removes it with the clear control or by editing.
- Clear controls use the text area component's native clearable capability on both the lifecycle text area and the 进展记录 text area. Clearing only empties the field; it does not restore the default text and does not raise an immediate message. Empty submission continues to be rejected by the existing required-content validation, and the existing “clear the field error when the value changes” behavior already covers the post-clear typing path.
- Because pre-filled text is recorded as ordinary authored content, submitting an unedited default produces a normal timeline entry. This is accepted as the price of opening with a default, and it is bounded by the three fixed strings.
- The 编辑进展 dialog intentionally does not gain a clear control in this iteration. The 进展记录 dialog does gain one; the two share a dialog implementation, so the difference is expressed through the same prop-driven path rather than a second dialog.
- The quick input component keeps its current props and events; it is reused unchanged in the third action.
- Validation messages, the 必填 semantics of all four lifecycle actions, the template pool persistence key and format, the template add/edit/delete flows, and the serialized template mutation queue are unchanged.

## Testing Decisions

- A good test asserts observable user behavior through a rendered panel and the bridge contract it calls: what the dialog shows, what value the input holds, and which domain channel received which content. Tests must not assert private helper names, component internals, source-code substrings or incidental DOM nesting.
- No new seam is introduced. The rendering seam is the already-established mounted 关注事项 panel with mocked Tauri commands (existing harness in the panel test: a mounted app, a mocked command bridge, helpers for selecting an item, clicking a lifecycle action and submitting a dialog). Pre-filling, third-action quick input visibility, clearing and the required-content block are all observable there, and this is the highest existing seam that covers them.
- The existing rendered-panel tests are extended rather than replaced:
  - The guard test asserting that 结束关注 offers no quick inputs is **inverted** into an assertion that the action shows the quick input area and opens with its pre-filled content, and the inverted test documents the retired rationale in its comment.
  - The existing “quick inputs append in progress and lifecycle dialogs” test is updated for the new initial value of the lifecycle input, since appending now starts from the default text instead of an empty field.
  - New coverage: each of the three actions opens with its own default text; 重新关注 still shows no quick input area and opens empty; the clear control exists on both text areas and clearing leaves the field empty; submitting after clearing is rejected by required-content validation without a domain channel call.
- The 快速输入模板 utility seam keeps its existing pure-function tests unchanged. The three default content constants and the lifecycle quick-input visibility rule stay inside the 关注事项 panel as renderer-local constants and are asserted only through the mounted-panel seam, so no new seam and no new exported helper are introduced. This follows the repository rule that pure-function tests are added only where grouping, deadline derivation or stable sorting would be substantially harder to prove through the panel.
- Minimum automated verification: the targeted 关注事项 panel and utility tests, workspace type checking, the desktop renderer build, and `git diff --check`. No new end-to-end framework is added.
- Runtime acceptance needs the product UI because this is a dense dialog surface: each of the four actions opened in turn to confirm the pre-filled text, the quick input area and the clear control; append and clear in combination; empty submission blocked; long pre-filled plus appended text without overflow; narrow window; and the default light theme. The product UI is not launched during implementation without explicit authorization, so visual acceptance is explicitly reported as not performed until it happens.

## Out of Scope

- Any change to the Rust 关注事项 domain actions, the SQLite schema, migrations, IPC channel names or payload shapes, and the reminder scheduler.
- Any change to domain validation rules: 继续关注 keeps requiring content and a new 复查时间, 确认完成 and 结束关注 keep requiring content, 重新关注 keeps requiring only a new 复查时间, and no action gains or loses a field.
- A separate 结束原因 template pool, or any second pool of any kind.
- User-configurable default content (a settings surface that lets the user choose what each action pre-fills), and any persisted storage for the defaults.
- Pre-filling the 记录进展 dialog, pre-filling the 编辑进展 dialog, or adding a clear control to the 编辑进展 dialog.
- Implicit de-duplication when appending a template, a “restore default” action after clearing, and an undo for the clear action.
- Showing a validation error or a message at the moment of clearing.
- Changing the 快速输入模板 pool's ordering rule, usage counting, persistence format, validation limits, or its add/edit/delete interaction.
- Changing 关注状态, 外部结果, ending-mode semantics or the timeline entry kinds, including the wording of the existing 结束关注 / 确认完成 labels.
- Reintroducing a 确认取消 action or any other retired lifecycle action.
- A visual redesign of the dialogs, new shortcut keys, or any change to the established light-theme visual direction.
- Packaging installers, publishing a release, or launching the product UI as part of implementation.

## Further Notes

The glossary in `CONTEXT.md` is the canonical language for this change: 关注事项, 进展记录, 复查时间, 责任人, 确认结果, 结束关注, 继续关注, 重新关注, 关注状态, 外部进展, 待复查, 外部期限已到, 快速输入模板. The 快速输入模板 entry currently defines the templates as text used to help fill 进展或结果; extending the feature to 结束关注 requires broadening that definition to also cover a stop reason, so `CONTEXT.md` is updated as part of this work.

ADRs must be respected: ADR 0009 records that 确认取消 was retired and that 结束关注 keeps an unknown 外部结果, which is why reusing result-flavored templates in the 结束关注 dialog is a wording concern only and not a domain-semantics change. No new ADR is proposed: this change is reversible UI behavior, it is not surprising to a future reader once the reason is recorded, and the trade-offs were already settled in conversation, so it does not satisfy the bar for an ADR in this repository.

The design conversation that produced this spec is to be recorded as a decision record in the Comments section of the existing 关注事项 spec under `.scratch/follow-up-items/`, including the rejected alternatives (a separate 结束原因 pool, defaults sourced dynamically from the top-ranked template, restoring the default after clearing, and adding a clear control to 编辑进展 with one). That Comments entry and the `CONTEXT.md` wording change are planned documentation deliverables of the implementation phase; neither has been written yet.
