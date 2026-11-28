# 04 文档收尾与 ADR

**What to build:** 三个功能移除后的文档闭环：删除功能专属设计文档、更新当前有效文档中的工具清单与经验索引、摘除已失效的经验章节、改写失效警告，并新建 ADR 记录这次移除。只改文档，不改代码。完整背景见 `../spec.md`。

**Blocked by:** 01、02、03

**Status:** resolved

## 改动范围（探查基线，2026-11-28 快照，以实际代码为准）

新建：
- `docs/adr/0014-remove-action-center-inbox-manuals.md`：记录移除动机（动作中心唯一可绑定动作只有上线包、收纳箱是唯一常驻采集+隐私同意、手册 148MB 只为静态快照服务）、8 项已确认决策、数据保留与不 DROP 表的理由、`open_path` 平移、`release_package.rs` 旧库迁移分支保持不动

删除（决策 Q6：功能专属设计/计划文档）：
- `docs/plans/2026-03-16-inbox-hub-design-plan.md`
- `docs/superpowers/plans/2026-07-25-action-center-package-reminder.md`
- `docs/superpowers/plans/2026-07-26-action-center-composite-actions.md`
- `docs/superpowers/specs/2026-07-25-action-center-package-reminder-design.md`
- `docs/superpowers/specs/2026-07-26-action-center-composite-actions-design.md`

编辑：
- `README.md`：删「3 套离线手册」表述与「离线手册（3）」表、删「收纳箱」表行、删 `resources/manuals` 目录说明、更新工具计数（当前文案「51 个工具」与实际已脱节，按删除后的真实数量校准）；「更多工具」表行数与标题一致
- `CONTEXT.md`：标签页缓存契约中「离线手册」举例替换为仍存在的工具类型（契约本身不变）
- `process.md`、`AGENTS.md`：经验索引删 `manuals-and-resources.md` / `vault-and-inbox.md` 旧行、改为新文件名
- `docs/experience/README.md`：领域索引与明细索引同步改名、删已移除功能的描述
- `docs/experience/vault-and-inbox.md` → 改名 `vault.md`：删「Inbox 采集抑制」一节，「跨工具草稿」中属于收纳箱→任务/密码草稿的部分删除，Vault 三节与「临时参考内容保持会话级」保留
- `docs/experience/manuals-and-resources.md` → 改名 `resources.md`：删「离线手册接入」一节，标题改为「资源经验」，「运行时资源必须离线可用」「本地视觉预览」「合成壁纸」保留
- `docs/experience/architecture.md`：示例中把 `types/action-center.ts` 换成仍存在的类型文件；删/改写「完整删除跨层功能」里「不能按 capture 关键词批量清理，因为 Inbox 剪贴板采集仍在用」这条已失效的警告，保留通用的跨层删除方法

不改：
- `CHANGELOG.md`：仓库自 0.2.0 后未维护，番茄钟与 API 工作台移除也未记录；0.1.0 的 `Offline manuals resource placeholders.` 属历史记录，保留。本次移除改由 ADR 0014 留痕
- 历史 plan/spec 中的零散提及（如 `docs/superpowers/plans/2026-07-30-dependency-governance-plan.md` 关于抓取脚本「继续维护」的结论、`docs/plans/2026-07-05-ipc-contract-cross-cutting-plan.md` 中把 InboxPanel 列为待拆文件）——它们是当时事实的记录
- `.scratch/pomodoro-widget-removal/` 等历史工单目录

## 验收清单

- [x] `grep -rn "动作中心\|收纳箱\|离线手册\|action-center\|manual-vue3" README.md CONTEXT.md process.md AGENTS.md docs/` 仅命中 ADR 0014、architecture.md 的“已移除”注记、迁移审计指向 ADR-0014 的三行、以及历史 plan/spec
- [x] `docs/experience/README.md`、`AGENTS.md`、`process.md` 中指向 `vault.md` / `resources.md` 的链接均可达，无指向已删文件的死链（脚本核查 33 个 md 文件全部通过）
- [x] `docs/experience/architecture.md` 不再出现「Inbox 剪贴板采集仍在用」之类已失效警告，示例路径均指向存在的文件
- [x] 5 份功能专属设计文档已删除，且全仓无指向它们的残留引用
- [x] ADR 0014 含动机、8 项决策、数据保留决定、平移与不动的迁移分支
- [x] `git diff --check` 干净

## Comments

### 2026-11-28 实施完成（resolved）

**文档清单**：新建 ADR 0014；删 5 份功能专属 plan/spec；`vault-and-inbox.md` → `vault.md`（去 Inbox 两节，保留卡片的会话级描述）；`manuals-and-resources.md` → `resources.md`（去「离线手册接入」，并在「运行时资源必须离线可用」补上打包资源映射与 `$required` 闸门的提醒）；`architecture.md` 删动作中心那条经验、关键词表去 `动作中心`/`dispatch`、重写「完整删除跨层功能」的现状并补上“删域后适配层会变成成片 dead_code”的教训；README 工具数按 catalog 实际值改为 48、目录结构里 Rust 域改为 39（`contract_tests::DOMAINS` 实数）、删离线手册分组与 `resources/manuals` 行；`CONTEXT.md:203` 的标签页缓存契约改为不点名具体工具；AGENTS/process 经验索引改指 `vault.md` / `resources.md`；`docs/experience/README.md` 迁移审计表的 3 行（079/080/097）改指 ADR 0014 并标为 removed。

**工单之外的两处必要清理**：`docs/experience/release-package.md` 中「外部动作在线程启动前关联运行」整节、`docs/experience/todo.md` 中「事项与动作绑定必须同事务」整节——两者描述的都是已不存在的机制，保留会直接误导后续实现。

**验证**：链接核查脚本对所有变更过的 md（README/AGENTS/process/CONTEXT/docs/experience/docs/adr，共 33 个文件）逐条解析相对链接，**全部可达**；`prettier --check` 仅 `windows-build-and-release.md`（本期未改）有既有格式问题；`git diff --check` 干净。

**未动**：CHANGELOG（据 ADR 0014 留痕）；历史 plan/spec 中的零散提及；`CONTEXT.md` 中用户在本次任务前已存在的「内网智能增强」词条（提交时用 index 隔离，未带入本提交）。
