# 03 文档收尾与 ADR

**What to build:** 按 d8d683a（PM 文档收尾）与 ebba0c6（历史文档清理）先例，同步所有当前有效文档、删除挂件专属历史设计文档、新建 ADR 0008。不改代码。

**Blocked by:** 01、02

**Status:** resolved

## 改动范围

当前有效文档更新：
- `README.md`：「53 个工具」→「51 个」（约 8 行）；效率增强列表提及（约 17）；删除 `### 桌面挂件（Widget）` 整节（约 61–66）；工具一览表番茄钟/挂件行（约 95）
- `AGENTS.md`（约 95）：经验路由行「JSON 树、Base64、片段、番茄钟等」去掉番茄钟
- `process.md`（约 28）：路由表去掉番茄钟提及
- `docs/experience/other-tools.md`：删 `## 番茄钟触发与倒计时分离` 章节（约 19）与关键词行（约 5）中的 pomodoro；若该文件还有挂件相关经验一并删除；其余章节保留
- `docs/experience/README.md`（约 79）：审计表条目 040（番茄钟后台触发与前端倒计时分离，merged）标记 removed，格式参照 PM 条目的标记方式

历史文档清理（Q3 决策）：
- 删除 `docs/superpowers/specs/2026-05-10-widget-refactor-design.md`、`2026-05-10-widget-shortcuts-design.md`、`2026-05-10-widget-display-simplify-design.md`、`2026-05-13-widget-fresh-style-design.md`
- 其余历史 plan/spec 中对番茄钟/挂件的零散提及**保留原样**（它们描述当时事实）；若 docs/plans/、docs/superpowers/ 存在按目录维护的索引文件且列出了被删文档，同步索引

ADR（Q6 决策）：
- 新建 `docs/adr/0008-*.md`（编号扫 docs/adr/ 现有最大值 +1，命名风格与现有一致），单段或短篇格式参照 0006：
  - 背景：番茄钟与桌面挂件使用频率低、维护成本高（挂件含常驻桌面窗口、状态机、脉冲刷新与全屏/锁屏检测约 4000 行 Rust）
  - 决策：两个功能整体移除；`user_settings` 遗留 KV 保留不删（PM 移除先例）；挂件目录中的 Win32 平台检测模块 guards.rs 平移为 `tools/system_idle.rs` 供 Vault 系统空闲锁继续使用
  - 备选与否决：保留代码隐藏入口（仍付维护成本）、连同 Vault 空闲锁一并删除（伤及独立功能）

## 验收清单

- [ ] `grep -rn "番茄钟\|pomodoro\|桌面挂件" README.md AGENTS.md process.md docs/experience/ CONTEXT.md` 仅剩合理残留（如审计表 removed 标记、ADR 内的背景描述）
- [ ] 4 份挂件专属设计文档已删除，相关索引（若有）同步
- [ ] ADR 0008 存在且风格与现有 ADR 一致
- [ ] `git diff --check` 干净

## Comments

- 2026-09-05 完成（agent）：状态 ready-for-agent → claimed → resolved。未改任何代码文件，未动 `.scratch/json-workbench-review/`，未执行 git commit。

### 改动点

- `README.md`：工具总数 53→51（第 8 行）；效率增强列表去掉桌面挂件（第 17 行）；删除「### 桌面挂件（Widget）」整节（原 61–66 行）；工具一览表删除「桌面挂件」行（原 95 行）。番茄钟从未在 README 出现过（`git log -S "番茄钟" -- README.md` 零命中），无行可删。
- `AGENTS.md`（95 行）与 `process.md`（28 行）：经验路由行去掉「番茄钟」，管道对齐补空格。
- `docs/experience/other-tools.md`：删除「## 番茄钟触发与倒计时分离」章节，关键词行去掉 `pomodoro`；其余章节未动。
- `docs/experience/README.md`：审计表 040 标记 removed（目标列 `—`，依据「番茄钟功能已移除」），格式与空格填充逐字节复用 PM removed 条目（055–057 行）。
- 删除 4 份挂件专属设计文档：`docs/superpowers/specs/2026-05-10-widget-refactor-design.md`、`2026-05-10-widget-shortcuts-design.md`、`2026-05-10-widget-display-simplify-design.md`、`2026-05-13-widget-fresh-style-design.md`。`docs/superpowers/`、`docs/plans/` 无按目录维护的索引文件，无需同步；历史 plan 零散提及（如 `docs/plans/2026-07-13-request-forwarding.md:812`）按 Q3 决策保留原样。
- 新建 `docs/adr/0008-remove-pomodoro-and-widget.md`（既有最大编号 0007 +1，kebab-case 英文命名与现有一致；标题「移除番茄钟与桌面挂件」，单段中文格式参照 0005/0006/0007，覆盖背景、整体移除、遗留 KV 保留、`guards.rs` → `tools/system_idle.rs` 平移、两项否决备选及理由）。

### 验证输出（实际运行）

- `grep -rn "番茄钟" README.md AGENTS.md process.md CONTEXT.md docs/experience/` → 仅 1 处：`docs/experience/README.md:79` 审计表 removed 标记（合理残留）
- `grep -rni "桌面挂件" …` → 0 命中（exit 1）
- `grep -rni "pomodoro" …` → 0 命中（exit 1）
- `grep -rni "widget" README.md AGENTS.md process.md CONTEXT.md docs/experience/` → 0 命中（exit 1）
- `ls docs/adr/` → 0001–0008 齐全，含 `0008-remove-pomodoro-and-widget.md`
- `git diff --check` → 干净（exit 0）

### 偏差说明

- 工单范围全部按规格执行，无范围裁剪。
- 观察到的既有遗留（非本单引入，未扩大范围修正，供后续决策）：① README「更多工具（7）」「网络与系统（10）」小节标题计数与表格实际行数此前已不一致（PM 收尾 d8d683a 即遗留）；② README 目录结构中「54 个面板组件 / 42 个工具域模块」是阶段 1/2 代码删除前的计数；③ `docs/experience/README.md` 末尾「对账结果」计数（merged 111 / removed 7）在 PM 收尾时即未随审计表同步。
