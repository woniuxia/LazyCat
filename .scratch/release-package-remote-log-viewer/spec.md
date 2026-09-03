Type: task
Labels: ready-for-agent

# 上线包远端日志查看

## Problem Statement

上线包 `server_upload` 交付后端时，文件提交后通过上传后命令重启服务，此后服务是否真正起来，目前只能靠 HTTP 健康检查（2xx）判断。健康检查失败时看不到服务为什么起不来：启动报错、依赖缺失、崩溃循环、慢启动都没有证据；重启成功后用户也需要持续关注服务运行日志确认稳定。当前要看到这些日志必须离开 LazyCat 另开 SSH 会话手动 `tail`，路径、账号、指纹信任和 Vault 解锁都要重来一遍，观察结果也无法与本次运行关联。

已有能力不能直接复用：上传后命令的输出虽然实时进入"上传日志"区，但命令被明确限定为一次性部署钩子，不承载常驻服务或持续日志会话；健康检查只回答"有没有 2xx"，不提供原因。

## Solution

上线包 `server_upload` 运行中，后端文件提交并进入后置命令/健康检查阶段后，若该环境配置了后端日志文件路径，则自动建立一条**绑定本次运行**的远端日志跟随会话：复用本次部署的 SSH 会话与一次性凭据，以 `tail -n 500 -F <路径>` 先回填最近日志再持续跟随后端进程日志文件，输出经事件通道直达渲染层。面板不自动弹窗，而是常驻一条「远端日志跟随中」状态项，后台已在缓冲；打开独立抽屉查看器即可看到已流过的内容并继续实时跟随。

跟随会话随运行收口（无论是成功、失败还是中止）自动结束并广播"流已停止"，缓冲内容保留在查看器内供继续检查。上传失败重试与命令重试是新的运行，自动跟随重新绑定新运行的会话，无需用户操作。

运行结束后可随时通过手动入口重新查看：重新完成 SSH 主机指纹确认与 Vault 解锁（复用现有确认弹窗的安全顺序与样式），获得一次性日志查看会话，默认 30 分钟无交互自动断开，随时可取消。

远端日志内容**纯观察**：不参与部署成败判定，不写入运行日志 lane，不落盘持久化；查看器内容关闭即弃，需要留档时由用户复制或导出。日志内容视为可能包含敏感数据。

## User Stories

1. As a release operator, I want to configure the backend log file path per environment, so that test and production can watch their own service logs.
2. As a release operator, I want an empty log path to mean disabled, so that environments without backend logs never attempt an extra connection.
3. As a release operator, I want the log path validated as an absolute server path at save time, so that misconfiguration is rejected before deployment rather than during it.
4. As a release operator, I want the backend log path stored in the environment snapshot, so that autostart, retries and later viewing always use the configuration captured at start.
5. As a release operator, I want the automatic follow to begin once the backend files are committed and the environment has a configured log path, so that restarted-service output is observed without opening a separate SSH session.
6. As a release operator, I want the follow to run while the post-upload command and health check execute, so that restart failures are visible at the moment they happen.
7. As a release operator, I want the recent lines backfilled when the follow attaches, so that I immediately see startup context instead of an empty stream.
8. As a release operator, I want a persistent "远端日志跟随中" status item instead of a forced popup, so that the deployment UI is not interrupted.
9. As a release operator, I want the status item to open the viewer with already-buffered lines, so that background logging is not lost when I open late.
10. As a release operator, I want the status item highlighted when the health check fails, so that the failure moment points me straight to the log evidence.
11. As a release operator, I want the automatic follow to end when the run reaches its terminal state, so that no SSH session outlives the deployment that owns its credentials.
12. As a release operator, I want the viewer to state "流已停止" when the run ends, so that a stopped stream is never mistaken for a live one.
13. As a release operator, I want the buffered content to remain visible after the stream stops, so that I can still inspect what was collected.
14. As a release operator, I want a retry run to rebind the follow automatically, so that retry diagnostics continue without extra clicks.
15. As a release operator, I want to stop the follow manually at any time, so that an unneeded stream can be closed immediately.
16. As a release operator, I want `local_archive` runs never to start the follow, so that the feature stays within server upload semantics.
17. As a release operator, I want to view remote logs after the run has ended, so that delayed failures can still be investigated without another deployment.
18. As a release operator, I want a manual viewing session to require the same host fingerprint confirmation and Vault unlock the deployment uses, so that remote access keeps the existing security chain.
19. As a release operator, I want the manual entry to state its re-authentication requirement clearly, so that the cost of post-run viewing is not a surprise.
20. As a release operator, I want a manual session to end automatically after a bounded idle time, so that forgotten viewers do not hold connections.
21. As a release operator, I want to cancel a manual session with the existing cancellation semantics, so that streams respond to user intent and clean up their sockets.
22. As a release operator, I want the viewer to keep only the most recent bounded lines, so that runaway output cannot exhaust memory.
23. As a release operator, I want the viewer to indicate when older lines were dropped, so that completeness is never assumed.
24. As a release operator, I want to pause and resume following, so that I can read a burst without fighting autoscroll.
25. As a release operator, I want to clear the viewer, so that I can restart reading from a clean state.
26. As a release operator, I want to copy and export the viewed content, so that evidence can be shared or archived without any persistence.
27. As a release operator, I want to search within the viewer, so that specific errors can be located.
28. As a release operator, I want the viewer to keep the existing log line style, so that the panel remains visually consistent.
29. As a release operator, I want remote log content to be observational only, so that deployment verdicts remain defined by command exit codes and the health check.
30. As a release operator, I want the absence or failure of log watching never to change the delivery result, so that an observability problem does not manufacture a delivery failure.
31. As a release operator, I want a failed log session reported explicitly without altering the deployment outcome, so that the difference between "已部署" and "已看到日志" stays visible.
32. As a security-conscious user, I want remote log content never written into run-log lanes, run records or the database, so that high-frequency or sensitive output does not widen the persistence boundary.
33. As a security-conscious user, I want remote log content treated as possibly sensitive, so that copy and export carry the same caution as user-command output.
34. As a security-conscious user, I want the follow session to reuse the run's one-time credentials and release them at run terminal, so that the existing one-time credential chain is preserved.
35. As a security-conscious user, I want the tail command built through the existing remote command wrapper with shell quoting, so that the configured path cannot escape the intended command.
36. As a security-conscious user, I want the configuration form to accept only an absolute path and reject shell metacharacters, so that the log path cannot carry injection.
37. As an existing release-package user, I want current upload, retry, cancellation, health-check and notification semantics unchanged, so that adding log viewing does not alter delivery behavior.
38. As an existing release-package user, I want the existing run-log lane contract unchanged, so that build and process output records keep their current meaning.

## Implementation Decisions

- 环境配置新增后端日志文件路径字段，仅后端目标、测试/生产环境各自保存一份，空值表示未启用。属于 release-package 环境表与运行快照的扩展：加载、校验、更新 IPC、面板表单同步扩展；配置在启动时进入不可变环境快照，与既有环境身份绑定规则一致。
- 路径校验：必须是绝对路径；拒绝常见 shell 元字符，配合远端命令封装做 POSIX 单引号转义，禁止路径逃逸命令模板。
- 新增运行级"远端日志跟随会话"管理单元，与运行身份、环境快照和一次性凭据绑定。自动跟随只在 `server_upload` 运行中、后端目标文件已提交并进入后置命令/健康检查阶段时启动；`local_archive` 不触发。
- 跟随会话复用部署阶段的 socket 注册表与一次性认证凭据，不引入第二套凭据生命周期。运行终态（成功、失败、中止、超时等所有收口路径）统一关闭跟随流并广播"流已停止"，与既有终态广播同一时机。
- 取数命令固定语义为"回填 + 跟随"：attach 时 `tail -n 500 -F <路径>` 回填最近 500 行后持续跟随（500 为默认值）。这是接入细节，不引入独立快照模式。
- 远端日志行通过现有事件通道新增独立事件类型直达渲染层，携带运行身份与流标记；**不经过**运行日志持久化 writer，不占用 frontend/backend/upload 任何 lane。
- 手动查看：新 IPC 建立"日志查看会话"，安全顺序复用现有确认链：生产校验与确认（如适用）、主机指纹信任、Vault 状态检查与原地解锁、SSH 认证，随后签发一次性日志会话（短期有效、单次消费语义扩展为一次查看会话）。默认 30 分钟无交互断开，复用现有取消语义与 socket 清理。
- 重试衔接：上传失败重试与命令重试是新运行且重试本身重新完成认证；自动跟随在重试运行进入同一阶段时重新绑定新会话，重绑期间面板缓冲继续，不丢已流内容。
- 前端面板新增常驻状态区，呈现三态：跟随中、流已停止、健康检查失败告警色。抽屉查看器承载内容：跟随/暂停、清屏、复制、导出、搜索；内存环形缓冲默认 5000 行，超出丢弃最旧并明确提示。
- 安全与不变量：远端日志内容视为可能含敏感数据；不落盘、不写运行记录；不参与部署成败判定；跟随会话失败或不可用时显式报告，但不改变部署结果。
- 使用既有术语体系：新术语为"远端日志查看""远端日志跟随会话""远端日志缓冲"，与"运行日志""上传后命令日志"明确区分（见 CONTEXT.md 更新）。

## Testing Decisions

- 测试只断言外部可观察行为：事件序列、会话生命周期状态、IPC 载荷、面板呈现与交互结果；不断言私有结构、线程细节或源码子串。
- 沿用两个已确认的 seam，不引入新测试框架。主 seam 为 Rust 原生层集成：用受控的远端命令通道 fixture（延续 `Box<dyn RemoteFs>` 注入与受控 SSH fixture 既有模式）驱动跟随会话管理单元，断言自动跟随的 attach 时机、500 行回填、行流经事件通道、环形缓冲丢弃、运行终态统一关流、重试自动重绑、手动会话 30 分钟超时与取消、`local_archive` 不触发，以及远端日志内容不经过持久化 writer、不落入任何 lane。
- 次 seam 为挂载的 Vue 面板：mock 现有调用桥，断言状态区三态（跟随中/流已停止/健康检查失败告警色）、抽屉查看器开合、跟随与暂停、清屏、复制、导出、搜索、缓冲溢出提示与丢弃提示。
- 先例：`release-package-log-persistence` 与 `release-package-inline-vault-unlock` 两个 spec 的 seam 描述，`release_package_runtime.rs` 的 fake `RemoteFs`/fake sink 测试，`ReleasePackagePanel.test.ts` 的挂载与 bridge mock 约定。
- 最低自动化验证：定向 Rust release-package 测试、定向面板组件测试、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web`、`git diff --check`。
- 运行时验收需要一台真实服务器：SSH 可达、后端日志文件可读，执行一次真实上传并观察自动跟随、终态关流与手动查看（含重新认证）。真实服务器冒烟与产品 UI 启动均需用户授权；未授权时列为未完成项并明确说明。

## Out of Scope

- 非"日志文件路径"的日志来源：journalctl、docker logs、自定义命令模板、多文件聚合。
- 独立快照模式或"先快照后跟随"的切换。
- 日志内容参与部署成败、健康检查判定，或"启动成功关键字"自动检测。
- 远端日志持久化、历史查看、离线重放或写入运行记录。
- 前端目标日志或 nginx 等静态托管日志。
- 跟随期间把内容追加进运行日志 lane 或上传区。
- 更改上传事务、回滚、上传后命令、健康检查、通知、重试与终态语义。
- 日志筛选规则、关键字高亮或告警规则（仅查看器内搜索）。
- 自动弹出查看器，或改动运行日志卡片的布局语义。
- 应用级常驻后台日志服务，或脱离一次性认证链路的持久 SSH 会话。
- 视觉方向大改或暗色主题新增资产。

## Further Notes

本项目术语体系将新增"**远端日志查看**""**远端日志跟随会话**""**远端日志缓冲**"三条（并入 CONTEXT.md 上线包一节）。它们与"运行日志""上传后命令日志"语义分离：运行日志是受容量保护的过程证据档案，远端日志是高频、可能敏感、观察性的实时流，二者不混存。

跟随会话是现有"认证秘密只存在于一次性链路"模型的自然延伸，而不是例外：它绑定单次运行，运行收口即释放凭据。运行结束后手动查看必须重新认证，这是既有安全模型的显式代价，spec 以 UI 文案明示。

若未来需要"启动成功检测"这类自动判读，应作为独立特性重新设计判定语义，不改变本 spec 的纯观察边界。本特性也不为此预留判定钩子。