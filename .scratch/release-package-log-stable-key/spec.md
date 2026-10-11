# 上线包日志行稳定序号 key：消除缓冲滑动全量重渲

> 状态：已确认（2026-10-11，根因诊断经挂载面板回路验证，测试接缝与执行方案经用户确认）

## Problem Statement

上线包三个实时日志区（前端、后端、上传）的行 `:key` 使用 v-for 索引（`${entry.runId}-<lane>-${index}`）。日志缓冲饱和（1000 条）后每次追加使整体错位一个位置：同位置 key 字符串不变、行内容全部变化，Vue 对整条 lane 全量重渲（实测饱和 1000 行时追加 1 行产生 1000 次 `setElementText`）。

后端每行日志发送独立 IPC 事件，前端单行处理成本为 O(缓冲大小)，高产出构建时主窗口消化速率低于日志产生速率，Tauri 事件在 webview 队列积压。终态通知在独立 WebviewWindow 立即呈现（`show_notifications`），不受主窗口 JS 队列影响——用户因此看到"打包提醒已出现，但打包日志仍在持续滚动"（主窗口追赶积压）。

## Solution

- 日志行在追加时获得 lane 内单调递增序号 `seq`；模板 `:key` 改用 `entry.seq`。
- 缓冲滑动后未变行的 key 不变且内容不变，Vue 复用节点，仅卸载首行、挂载新行，追加成本降为 O(1)。
- 跟随滚动逻辑、缓冲上限、事件粒度、后端均不变——只消除"滚得贵"，不改变"何时滚"。

## Implementation Decisions

- 类型：`types/release-package.ts` 新增 `export type ReleasePackageLogEntry = ReleasePackageLogEvent & { seq: number }`（交叉类型，模板既有 `entry.line`/`entry.stream` 访问不动）。
- 序号在 `appendReleasePackageLog` 内推导：`current` 为空取 0，否则取末元素 `seq + 1`。保持纯函数（无模块级计数器），缓冲 slice 后仍单调递增；lane 内唯一性成立（单 run 事件源，`beginStart` 重建数组时列表整体卸载，无跨轮 key 冲突）。
- `useReleasePackageRuntime` 三个 lane 字段与 `logs` 合并计算的元素类型改为 entry，逻辑不变。
- 面板三处 `v-for` 去掉未再使用的 `index`，`:key="entry.seq"`。
- 远端日志抽屉不改：其 `:key="entry.index"` 由后端单调分配（`release_package_log_follow.rs` 的 `next_index`），本就稳定。

## Testing Decisions

- 主回归（挂载面板，`ReleasePackagePanel.test.ts`）：测试渲染器增加 `setElementText`/`setText` 操作计数；填满 1000 行缓冲后追加 1 行，断言行文本更新次数 ≤ 小常数（当前实现约 1000 次→红，修复后≈0→绿）。
- 纯函数（`releasePackage.test.ts`）：seq 单调性含缓冲饱和 slice 场景；更新既有 `toEqual` 断言以包含 seq。
- 行为保持：af2216d 引入的跟随测试（饱和后追加仍滚到底、上滚后追加不滚动）原样通过。
- 最低验证：定向测试（`releasePackage.test.ts`、`useReleasePackageRuntime.test.ts`、`ReleasePackagePanel.test.ts`）+ `pnpm typecheck` + `pnpm --filter @lazycat/desktop build:web` + `git diff --check`。
- 行为验收：真实打包路径冒烟需启动产品 UI，按仓库规则需用户批准或用户自行执行；未执行时在完成报告中明确说明，不以自动化结果冒充视觉验收。

## Out of Scope

- 后端合批发送日志事件（事件粒度不变）。
- 滚动与布局读取的 rAF 节流（若修复后高频场景仍有轻微滞后感知，另行立项）。
- 远端日志抽屉、滚动跟随判定、缓冲上限、后端事件管道。
- 其他工具的日志区渲染优化。

## Further Notes

- 提交：`fix(release-package): 日志行改稳定序号 key，消除缓冲滑动全量重渲`，规格随修复一并提交（沿用 release-package-log-scrolling 先例）。
- 无新增持久化、后台能力或架构边界变化，不涉及 ADR。
