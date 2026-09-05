# Spec：移除番茄钟与桌面挂件

- 日期：2026-09-05
- 状态：已确认（grill-with-docs 会话，6 项决策逐题用户确认）
- 先例：PM 功能移除（bb87675 代码单提交 + d8d683a 文档单提交，数据保留不 drop）；工作台移除（文档先行 + ebba0c6 历史文档清理）

## 目标

彻底移除「番茄钟」与「桌面挂件」两个工具的全部代码、注册、配置与文档引用，使：

- 侧边栏/工具目录不再出现两个入口；
- Rust 与前端无死代码、无孤儿模块；
- Vault 系统空闲锁功能不受影响；
- 遗留用户数据按 PM 移除先例保留。

## 已确认决策

| # | 问题 | 结论 |
| --- | --- | --- |
| Q1 | `tools/widget/guards.rs` 被 Vault 直接 import（`vault.rs:18`、`vault_lock.rs:3`），删挂件会波及 Vault | **平移**：guards.rs 整体搬到 `src-tauri/src/tools/system_idle.rs`（中立共享位置），Vault 改引用路径，挂件其余照删。guards 是纯 Win32 平台检测（空闲秒数/锁屏/全屏前台），与挂件业务无关 |
| Q2 | 遗留 KV 数据（`user_settings` 表 `pomodoro.config`/`pomodoro.session`、`widget.*` 11 键） | **保留不动**：无专属表、无迁移目录，遗留行永不被读取；不加清理代码 |
| Q3 | 历史设计/计划文档 | **删 4 份挂件专属设计文档**（docs/superpowers/specs/2026-05-10-widget-* 三份、2026-05-13-widget-fresh-style-design.md）；历史 plan/spec 中零散提及保留原样（描述当时事实）；当前有效文档（README/AGENTS/process/experience）更新 |
| Q4 | 多 agent 实施拓扑 | **串行三阶段**：阶段1 番茄钟 → 验证+提交 → 阶段2 挂件 → 验证+提交 → 阶段3 文档与 ADR → 提交。不用 worktree，每阶段独立可验收可回退 |
| Q5 | 验收口径 | **非视觉验收**：每阶段定向测试；最终 `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web`、`cargo test`、`git diff --check` |
| Q6 | 决策留痕 | **新建 ADR 0008**：记录移除动机、数据保留决策、guards 平移 |

## 关键事实（2026-09-05 探查结论）

- 挂件与番茄钟业务零耦合：挂件是 Todo 仪表盘桌面窗口（数据源 todo 表 + usage 表），番茄钟是独立提示弹窗 + 后台 30s 调度器。
- 两者均无专属数据表，仅共享 `user_settings` KV 表；schema 由 `tools/helpers.rs` 运行时 `CREATE TABLE IF NOT EXISTS` 维护。
- `WIDGET_COLOR_MODE`（`widget://color-mode`）在 events.rs/events.ts 定义但全仓无 emit/listen，属死代码，直接删。
- 挂件的 navigation-handoff 三件套（useNavigationHandoff.ts、navigation-handoff.ts+test、types/navigation-handoff.ts）与 action-center/clipboard/follow-up 共享，**只能摘除 widget 分支，文件保留**。
- 无 i18n/locale 文件，中文文案硬编码在组件与 toolCatalog 内，随组件删除。
- 无全局快捷键、无托盘项、Spotlight 无专属 provider，仅靠 toolCatalog 自动收录。
- `apps/desktop/components.d.ts` 为自动生成文件，构建时再生；工作区已有的 2 行 Element Plus 脏改动（ElRadio/ElTree）与任务无关，随本次提交一并带入。

## 工单

1. [01 移除番茄钟功能及全部耦合](issues/01-remove-pomodoro.md)
2. [02 移除桌面挂件功能及全部耦合](issues/02-remove-widget.md)（Blocked by 01）
3. [03 文档收尾与 ADR](issues/03-docs-closeout.md)（Blocked by 01、02）

## 非目标

- 不删除 `user_settings` 中的遗留 KV 行；
- 不动 usage 工具（30 天点击统计仍服务于其他功能）；
- 不做 UI 启动视觉冒烟（用户已接受非视觉验收）；
- 不清理本工单目录 `.scratch/pomodoro-widget-removal/`；
- 不改 CONTEXT.md（全仓零提及番茄钟/挂件）。
