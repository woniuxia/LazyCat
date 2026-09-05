# 03 文档收尾与 ADR

**What to build:** 按 d8d683a（PM 文档收尾）与 ebba0c6（历史文档清理）先例，同步所有当前有效文档、删除挂件专属历史设计文档、新建 ADR 0008。不改代码。

**Blocked by:** 01、02

**Status:** ready-for-agent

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
