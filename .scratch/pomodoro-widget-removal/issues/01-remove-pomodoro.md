# 01 移除番茄钟功能及全部耦合

**What to build:** 按 PM 移除先例（commit bb87675）彻底移除番茄钟（Pomodoro）：前端组件/挂载入口/注册/IPC 通道/事件常量、Rust 工具模块/后台调度器/提示弹窗窗口、capabilities 窗口标签。只做移除与必要的引用清理，不顺手重构、不碰挂件代码、不改文档。完整背景见 `../spec.md`。

**Blocked by:** 无

**Status:** resolved

## 改动范围（探查基线，行号为 2026-09-05 快照，以实际代码为准）

前端删除：
- `apps/desktop/src/components/PomodoroPanel.vue`
- `apps/desktop/src/components/PomodoroPrompt.vue`
- `apps/desktop/src/PomodoroPromptApp.ts`
- `apps/desktop/src/utils/pomodoroSchedule.ts`
- `apps/desktop/src/utils/pomodoroSchedule.test.ts`
- `apps/desktop/src/types/pomodoro.ts`

前端编辑：
- `apps/desktop/src/types/index.ts`（约 102 行：删 pomodoro 类型 re-export）
- `apps/desktop/src/tool-registry.ts`（约 58 行：删 pomodoro 注册）
- `apps/desktop/src/composables/toolCatalog.ts`（约 30 行：删目录项「番茄钟」）
- `apps/desktop/src/bridge/tauri.ts`（约 334–338：删 5 条 `tool:pomodoro:*` 通道映射）
- `apps/desktop/src/bridge/events.ts`（约 16 行：删 POMODORO_STATE_CHANGED）
- `apps/desktop/src/main.ts`（约 17–18：删 `view=pomodoro-prompt` 分支）
- `apps/desktop/components.d.ts`：构建时自动再生，不手改

Rust 删除：
- `apps/desktop/src-tauri/src/tools/pomodoro.rs` 整文件

Rust 编辑：
- `apps/desktop/src-tauri/src/tools/mod.rs`：删 `pub mod pomodoro`（约 31）、dispatch `"pomodoro"`（约 111）、supported_actions 条目（约 163）
- `apps/desktop/src-tauri/src/tools/contract_tests.rs`：ALL_DOMAINS 删 `"pomodoro"`（约 49）
- `apps/desktop/src-tauri/src/background.rs`：删 `emit_pomodoro_refresh_event`（约 139）与 `start_pomodoro_scheduler`（约 145）；若删后整文件仅剩与番茄钟无关的空壳则连同 `main.rs` 的 `mod background` 一起评估删除，反之保留文件
- `apps/desktop/src-tauri/src/main.rs`（约 346：删调度线程启动调用）
- `apps/desktop/src-tauri/src/window_manager.rs`：删 POMODORO_PROMPT_* 常量（约 39–49）、expected_window_title 条目（约 80）、`pomodoro_prompt_url`（约 128）、`position_pomodoro_prompt`（约 140）、`show_pomodoro_prompt`（约 155）
- `apps/desktop/src-tauri/src/events.rs`（约 7、32：删 EVENT_POMODORO_STATE_CHANGED 及 ALL 数组条目）

配置：
- `apps/desktop/src-tauri/capabilities/default.json`（约 8 行：删 `"pomodoro-prompt"` 窗口标签）

## 验收清单

- [ ] 上述文件全部处理完毕；`grep -ri pomodoro apps/desktop` 零命中（数据行的键名不在代码中，不受影响）
- [ ] `user_settings` 表中 `pomodoro.config`/`pomodoro.session` 保留，无任何删除数据的代码
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿
- [ ] `pnpm test` 全绿
- [ ] `pnpm typecheck` 全绿
- [ ] `pnpm --filter @lazycat/desktop build:web` 成功（顺带再生 components.d.ts）
- [ ] `git diff --check` 干净

## Comments

### 2026-09-05 实施完成（resolved）

**状态**：改动范围全部落地，五条验证全绿。说明：本会话接手时工作区已存在与工单范围完全一致的未提交改动（状态已是 claimed，疑似上一轮 agent 实施后未验证未收尾）；本会话逐文件审查了全部 diff（与工单改动范围逐条吻合）、核查了删除后的引用完整性（`clamp_i64_to_i32` 仍有其他调用者、background.rs 全部导入仍被使用、Rust 侧无新编译警告），随后执行完整验证。

**验证结果**（均实际运行）：

- `cargo test`（apps/desktop/src-tauri）：**1033 passed, 0 failed, 3 ignored**，全绿。touch 全部改动的 Rust 文件后 `cargo check` 复核：改动文件零警告（仅有 release_package/tls 等无关文件的既有警告）。
- `pnpm test`：**123 个测试文件 / 1317 个测试全部通过**。
- `pnpm typecheck`：formatters、desktop 两个包 `tsc --noEmit` 全部通过。
- `pnpm --filter @lazycat/desktop build:web`：构建成功（仅既有 chunk >500kB 提示）。
- `git diff --check`：干净（仅 tauri.ts 的 CRLF→LF 行尾提示，非空白错误，命令退出码 0）。

**grep 复查**：`grep -rni pomodoro apps/desktop`（排除 node_modules、dist、dist-renderer、target、.scratch）**零命中**。构建前残留仅 dist-renderer 产物（已再生）与 components.d.ts 2 条目（构建再生后消失，净 diff 仅删 PomodoroPanel/PomodoroPrompt 两行；工单所述 ElRadio/ElTree 预存漂移与 HEAD 一致，属自然合并）。

**数据保留**：全源码树零 `pomodoro` 命中，即不存在任何触碰 `user_settings` 表 `pomodoro.config`/`pomodoro.session` 行的代码，数据保留符合规格。

**偏差**：无。挂件代码（widget 相关）未触碰，文档未改，未执行 commit（留给主会话审查提交）。
