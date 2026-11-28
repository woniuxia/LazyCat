# 01 移除离线手册功能与全部耦合

**What to build:** 彻底移除「离线手册」（`manual-*`）工具：前端面板与注册、Rust 两个模块与启动逻辑、`resources/manuals` 离线资源、打包配置与脚本闸门、抓取链路。只做移除与必要引用清理，不顺手重构、不改文档（文档在 04）。完整背景见 `../spec.md`。

**Blocked by:** 无

**Status:** resolved

## 改动范围（探查基线，2026-11-28 快照，以实际代码为准）

前端删除：

- `apps/desktop/src/components/ManualPanel.vue`

前端编辑：

- `composables/toolCatalog.ts`：删 `group.id: "manuals"`「离线手册」整组（`manual-vue3` / `manual-element-plus` / `manual-mdn-js` 三项）
- `tool-registry.ts`：删 `manualComponent` 与 `getToolComponent` 的 `manual-` 前缀分支，函数回归纯 map 查找
- `App.vue`：删 `manual-` 前缀的 props 注入分支
- `bridge/tauri.ts`：删 `tool:manuals:list` 通道映射

Rust 删除：

- `apps/desktop/src-tauri/src/tools/manuals.rs`（整文件，含 `MANUAL_SERVERS` 静态服务句柄表）
- `apps/desktop/src-tauri/src/manual_server.rs`（整文件，含每手册独立 `127.0.0.1:0` 静态服务、路径穿越防护与 MDN 注入补丁）

Rust 编辑：

- `tools/mod.rs`：删 `pub mod manuals`、dispatch 分支、`supported_actions()` 条目
- `main.rs`：删手册静态服务启动块（打包态 `resource_dir()/manuals` 与开发态回退路径）
- `tools/contract_tests.rs`：`DOMAINS` 删 `"manuals"` 及其 channel 断言

资源与打包：

- 删除 `resources/manuals/` 整目录（148MB / 1714 个 Git 跟踪文件，含 `README.md`）
- `apps/desktop/src-tauri/tauri.conf.json` 与 `tauri.conf.webview2.json`：删 `"../../../resources/manuals/": "manuals/"` 资源映射
- `scripts/release-all-win.ps1`：`$required` 列表删 `"manuals"`（不删则缺目录直接 `throw`）

抓取链路（决策 Q7）：

- 删 `scripts/scrape-mdn-js.mjs`
- 根 `package.json`：删 `manuals:sync:mdn-js` script 与 devDependency `puppeteer-core`（全仓仅该脚本使用）
- 重新生成 lockfile

## 验收清单

- [x] `grep -rn "tool:manuals\|manual-vue3\|manual-element-plus\|manual-mdn-js\|manual_server" apps/desktop --include=*.ts --include=*.vue --include=*.rs` 零命中
- [x] `resources/manuals/` 目录不存在；`grep -rn "manuals" package.json scripts/ apps/desktop/src-tauri/tauri.conf*.json` 零命中
- [x] `scrape-mdn-js` 与 `puppeteer-core` 全仓零命中（`.worktrees/` 除外）；lockfile 仅剩对应移除差异
- [x] `scripts/release-all-win.ps1` 通过 PowerShell 语法解析（`[System.Management.Automation.Language.Parser]::ParseFile`）且 `$required` 与实际交付产物一致
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿 — **未达成**：1018 passed / 4 failed，4 个失败均在 `release_package_log`，已用 stash 回退到 HEAD 复现同样 4 个失败，与本改动无关（详见 Comments）
- [ ] `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 全绿（顺带再生 `components.d.ts`） — typecheck、build:web 绿；`pnpm test` 3 个失败均为既有问题（详见 Comments）
- [x] `git diff --check` 干净
- [x] 未执行 `pnpm package:win`（Tauri 全量构建耗时，打包闸门以语法解析 + 列表复核代替），如需实测另行申请

## Comments

### 2026-11-28 实施完成（resolved，带 2 项未达成项）

**改动**：前端删 `ManualPanel.vue`，`toolCatalog` 删手册分组，`tool-registry` 去掉 `manual-` 前缀分支（函数回归纯 map 查找），`App.vue` 删 props 注入，`bridge/tauri.ts` 删 `tool:manuals:list`；Rust 删 `tools/manuals.rs`、`manual_server.rs`、`tools/mod.rs` 三处注册、`main.rs` 的 `mod` 与启动块、`contract_tests` 的 `DOMAINS` 条目；删 `resources/manuals/`（1714 文件 / 148MB）、`scripts/scrape-mdn-js.mjs`、`package.json` 的 `manuals:sync:mdn-js` 与 `puppeteer-core`；`tauri.conf*.json` 两条资源映射与 `release-all-win.ps1` 的 `$required` 条目同步。`components.d.ts` 由 `build:web` 再生（净删 `ManualPanel` 一行）。lockfile 净 -189 行，无其他依赖变动。

**验证（均实际运行）**：

- `cargo test`：1018 passed / 4 failed / 3 ignored。4 个失败全部是 `tools::release_package_log` 的临时目录类用例。**基线对照**：`git stash` 回退 `apps/desktop` 后单跑 `cargo test release_package_log` 得到同样 4 个失败（21 passed / 4 failed），确认与本次改动无关。
- `pnpm test`：1409 passed / 3 failed（130 文件）。三个失败都是 5s 超时：`FollowUpPanel` 的 fade 用例在**未改动基线上同样失败**（stash 后单跑仍超时）；`useReleasePackageRuntime` 与 `ReleasePackagePanel` 两例在全量并发下超时但**单独运行 74/74 全绿**，属既有抖动。
- `pnpm typecheck`：两包全通过；`pnpm --filter @lazycat/desktop build:web`：成功（仅既有 chunk 体积提示），并成功再生 `components.d.ts`。
- `git diff --check` 干净；`tauri.conf.json` / `tauri.conf.webview2.json` / `package.json` JSON 解析通过；`release-all-win.ps1` PowerShell AST 解析零错误。
- `pnpm install --lockfile-only` 后仅 189 行删除。

**偏差**：① 执行中曾误把手册通道行替换成 `tool:snippets:list`（引入了一条本不存在的通道），已当次回滚为纯删除并用 `git diff` 复核；② 环境注意：Git Bash 里的 perl 会让 `openssl-sys` 构建失败，`cargo test` 必须在 PowerShell（Strawberry Perl）下执行。

### 2026-11-28 收尾补记（33283a1 之后）

当时标为「未达成」的 `cargo test` 4 个失败已由 `33283a1` 修复：根因不是此前判断的「临时目录类」，而是 `release_package_log.rs:18` 的 `MAX_AGE_DAYS = 90` 清理逻辑与写死的 2026-07/08 测试夹具相撞（到期日约 2026-11-24）。夹具改为相对 `Local::now()` 后，**HEAD 全量 `cargo test` 为 908 passed / 0 failed / 3 ignored**。`pnpm test` 121 文件 / 1328 用例、`pnpm test:e2e` 8/8（playwright 只用 `vite preview`，并不需要 Tauri 实机）、`pnpm typecheck`、`build:web`、`git diff --check` 均通过。

打包闸门 `$required` 仍只做过 PowerShell AST 解析与列表复核，未执行 `pnpm package:win`，勾选项的证据范围以此为准。
