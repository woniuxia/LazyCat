# 上线包运行生命周期重构——第①层设计

**范围**：上线包子系统的通用机制层。取消传播机制令牌化 + 进程树回收改造。
**不在本设计内**：运行状态归属（第②层）、状态词汇收敛、面板拆分、IPC 契约重构。
**文档性质**：实现前的设计基线。A/B 两个阶段的行为契约、唯一事实源、失败释放路径和验证口径。
**契约来源**：领域词汇以 `CONTEXT.md` 为准——中止请求（:220）、上传停止闸门（:222）、中止清理异常（:225）、迟到中止（:227）、构建进程树中止（:244）、运行日志截断（:203）、远端进程状态未知（:240）。本设计只引用它们，不新增 ADR（理由见 §9）。

---

## 1. 目标与非目标

### 目标

1. 结束"取消意图靠裸 `Arc<AtomicBool>` 参数穿过数十个生产函数签名"的现状，改为携带语义的令牌类型；顺带让**一个事实只有一个名字**（§3.2）。
2. 使构建进程树在**应用异常退出**时也能被回收——这是当前实现的真实缺陷，不是重构顺带项。
3. 两个阶段都保持可独立回退；A 阶段行为保持，B 阶段的行为变化必须在 §7.2 显式列出并单独验收。

### 非目标（本设计明确不做）

- 不合并「中止请求」与「上传停止闸门」——它们是两个不同事实（理由见 §3.2）。
- 不引入运行状态读侧，不改 `ACTIVE_RUN` 的归属（第②层）。
- 不改 `#[cfg(not(test))]` 下的 action_center 写入（独立行为决策）。
- 不改前端任何代码。本设计全部落在 Rust 侧；B 阶段同样不需要前端改动（理由见 §3.4 的日志模型澄清）。
- 不把测试观察标志令牌化（见 §3.3）。
- 不改变日志的**分 lane 落盘模型与截断策略**（见 §3.5）。

### 影响范围

| 面 | 内容 |
| --- | --- |
| 生产源码 | `apps/desktop/src-tauri/src/tools/` 下 `release_package_runtime.rs`、`release_package_archive.rs`、`release_package_transfer.rs`、`release_package_remote.rs`、`release_package_deploy.rs` |
| 行为面 | 中止路径、进程创建与回收、实时日志推送、`on_app_exit` 退出清理 |
| 不动 | 前端代码；IPC action 名与状态字符串（`"cancelled"` 等）；SQLite 表结构；`release_package_log.rs` 的落盘截断策略 |
| 依赖面 | `apps/desktop/src-tauri/Cargo.toml`（B 阶段新增 processkit）与 `Cargo.lock` |
| 回退面 | A 与 B 各自可独立回退到本设计之前的提交；B 回退不影响 A 的成果 |

---

## 2. 现状事实（已核实）

### 2.1 计数口径与实测

原稿的"取消标志位在生产代码约 100 处（runtime 56 / deploy 12 / archive 12 / remote 15 / transfer 5）"**无法用任何口径复现**（deploy 实测至少是所列数字的 4 倍）。以下口径可复现，实施时以本表为准：

口径：`mod tests` 之前的行内 `\bcancelled\b` 标识符出现次数。复现命令（在 `apps/desktop/src-tauri/src/tools/` 下执行）：

```powershell
Get-ChildItem -Filter "release_package*.rs" | ForEach-Object {
  $l = @(Get-Content $_); $t = ($l | Select-String '^\s*mod tests\b' | Select-Object -First 1).LineNumber
  $p = if ($t) { $l[0..($t-2)] } else { $l }
  "{0}: {1}" -f $_.Name, ($p | Select-String '\bcancelled\b' -AllMatches | ForEach-Object { $_.Matches.Count } | Measure-Object -Sum).Sum
}
```

| 文件 | `cancelled` 出现 | 携带标志的函数签名 | `load`/`store` 调用 |
| --- | --- | --- | --- |
| `release_package_runtime.rs` | 116 | 17 | 19 |
| `release_package_deploy.rs` | 51 | 11 | 13 |
| `release_package_archive.rs` | 45 | 10 | 1 |
| `release_package_remote.rs` | 34 | 15 | 10 |
| `release_package_transfer.rs` | 22 | 4 | 3 |
| `release_package_log_follow.rs` | 1 | 0 | 0 |
| **合计** | **269** | **57** | **46** |

另：闸门标志（`upload_stop` / `stop_requested` / `user_cancelled`）生产区出现 39 处（runtime 18 / deploy 21）。

**工作量以"57 处签名 + 46 处读写点 + 39 处闸门引用"为准**，不以"约 100 处"为准。原稿的 56/12/12/15/5 与本表比例完全不同，任何据此做的排期都要重算。

### 2.2 事实表

| 事实 | 证据 |
| --- | --- |
| 三个入口各自重复装载与回滚 | `release_package_runtime.rs:2621`、`:2756`、`:2850` 的 `start` / `upload_retry` / `command_retry`，各自重建 `cancelled`+`upload_stop`+`finished`+`cancel_won`+`claim_lock`+`ActiveRun`（2629–2635 / 2763–2769 / 2860–2866），回滚 `*active = None` 在 2663–2667 / 2793–2797 / 3076 |
| 中止与终态认领共用一把锁 | `claim_pipeline_result`（:2581，锁在 :2588）与 `request_cancel`（:2609，锁在 :2610）同用 `claim_lock` |
| 进程树回收是 shell 调用 | `terminate_process_tree:244–263` → `taskkill /PID <pid> /T /F`，并对"没有此任务的实例/进程不存在/not found"宽容为成功（:251–262） |
| 异常退出路径无回收 | `on_app_exit:3099` 的唯一调用点是 `main.rs:398–399` 的 `RunEvent::ExitRequested`；全 crate 无 `panic::set_hook`；`ProcessSlots`（:276–298）无 `Drop`；`ActiveRunGuard::drop`（:319–327）只清槽位、不终止进程树。崩溃/强杀时 `taskkill` 不执行 |
| 退出清理顺序靠源码断言测试保证 | `release_package_runtime.rs:3182–3219` 的两个测试用 `include_str!` 读取本文件源码，断言**子串相对位置**（非字节偏移，见 §8.2） |
| 仓库已有局部 runtime 先例 | `request_forward/preflight.rs:262` 是"线程内局部 runtime + `block_on`"。**`dns.rs:13` 不是先例**：它是进程级 `static DNS_RUNTIME: OnceLock<Runtime>`（全进程共享），不是局部 runtime |
| 同一闸门事实在两层有两个名字 | `release_package_runtime.rs:2016–2020` 的 `deploy_parallel(remotes, plan, Arc::clone(&cancelled), upload_stop, …)` 按位置绑定：deploy 的 `user_cancelled` **就是** runtime 的 `cancelled`，`stop_requested` **就是** `upload_stop`——同一对 `Arc`，四个名字 |
| 现有测试不锁定两个令牌的区别 | `:4931` 的 `internal_upload_stop_does_not_mark_user_cancelled` 中，`upload_stop`（:4933）从未传入被测函数，`claim_pipeline_result`（:2581–2587）**没有该参数**；:4957 的断言是同义反复（详见 §3.2） |
| 管线线程内不存在 tokio runtime | 管线在 `thread::Builder::new()` / `thread::spawn` 的裸 OS 线程中运行（`runtime.rs:2214` / `:2687` / `:2815` / `:2904` / `:119`，`deploy.rs:994`）；`release_package*` 内 runtime 创建点为零；`tool_execute` 是同步 `#[tauri::command]` |

### 2.3 依赖核实（已外部核实）

| 事项 | 结论 |
| --- | --- |
| `tokio_util::sync::CancellationToken` | tokio-util 0.7.18 的 `src/lib.rs:57` 是 `pub mod sync;`，**无 feature gate**；仓库已声明 `features = ["rt"]`（`Cargo.toml:60`）→ Cargo.toml 不改 |
| `processkit` | **3.3.4**，2026-08-22，MIT，owner ZelAnton。crate 自述"Since **1.0** follows Semantic Versioning（最后一次破坏性发布是 2.1.0）" |
| processkit 与 A 阶段共用同一类型 | processkit 的 `CancellationToken` 是 `tokio_util::sync::CancellationToken` 的 **re-export**（"so callers can use `processkit::CancellationToken` without a direct `tokio-util` dependency"）→ `Command::cancel_on(token)` 可直接接 A 阶段建立的令牌，无需类型转换 |
| 新增传递依赖 | `tokio-stream ^0.1`（lock 中尚无）+ `mutants ^0.0.4`（非 optional）。`async-trait` 0.1.89 / `thiserror` 2.0.18 / `encoding_rs` 0.8.35 / `windows-sys` 0.61.2 **已在 lock 中**，不产生重复版本 |

---

## 3. 核心设计决策

### 3.1 用 `CancellationToken` 取代裸 `AtomicBool`

**唯一事实源**：一次运行的"用户已请求中止"这一事实，由一个 `CancellationToken` 持有。

选择理由：

- 它是 `Clone` + `Send` + `Sync`，且 clone 之间共享同一取消状态——正好替代当前 `Arc<AtomicBool>` 的共享语义。
- `is_cancelled()` 是同步查询，**不要求把阻塞管线改成 async**。
- `child_token()` 提供父子取消关系，为第②层预留"按阶段细分"的扩展点。
- `drop_guard()` 提供"守卫 drop 即取消"的失败释放路径。

类型映射：

| 现状 | 目标 |
| --- | --- |
| `cancelled: Arc<AtomicBool>`（按值） | `CancellationToken`（按值，clone 即共享） |
| `cancelled: &AtomicBool` | `&CancellationToken` |
| `cancelled.load(Ordering::Acquire)` | `cancelled.is_cancelled()` |
| `cancelled.store(true, Ordering::Release)` | `cancelled.cancel()` |

**注意**：`cancel()` 不是原子操作——文档明确说明并发调用期间，另一个线程可能在某个子节点上先看到 `true`、在另一个子节点上看到 `false`。因此**不得**把"先查再决定"改写成依赖单次原子读的竞态逻辑。现有 `claim_pipeline_result:2595` 的 `cancelled.load(...) && !committed` 判定在锁内执行，语义不受影响。

### 3.2 「中止请求」与「上传停止闸门」是两个事实，不合并

读 `release_package_deploy.rs` 的实际语义后可以确认：

| 事实 | `CONTEXT.md` 词汇 | 含义 | 置位者 | 可否清除 |
| --- | --- | --- | --- | --- |
| `cancelled` / `user_cancelled` | **中止请求**（:220） | 用户中止意图 | 仅 `request_cancel:2614`（IPC `cancel` 或应用退出触发） | 否 |
| `upload_stop` / `stop_requested` | **上传停止闸门**（:222） | 让尚未提交的目标停止继续 | `request_cancel:2615`（用户中止时），以及**任一上传目标失败时**（`deploy.rs:1006–1014`，`result.is_err() && !user_cancelled` 时 `stop_requested.swap(true)`） | 否（只置位） |

闸门在部署并发内部承担"一个目标失败 → 让兄弟目标停止"的职责，读点见 `release_package_deploy.rs:966–974`（读到后产生 `并行上传因其他目标失败而停止` 错误）与 `:1007`。

**结论**：A 阶段保持两个独立令牌，并统一名称——runtime 与 deploy 两侧都叫「上传停止闸门」，`user_cancelled` 这个别名随 `cancelled` 一起消失。这是"一个事实只有一个名字"的落地：当前同一对 `Arc` 有四个名字（§2.2），改名只需穿过 `deploy_parallel` 一个绑定点（`runtime.rs:2016–2020`）与其参数名。

**为什么不能用"合并两个令牌"来简化**：两者置位者不同（用户意图 vs 目标失败连锁），合并后无法表达"只停止未提交目标、但不标记用户已中止"这一组合，会破坏 `_Avoid_` 中列出的语义区分，并与 `CONTEXT.md:214`「目标级结果」的要求冲突。

**原稿此处有两处论证错误，实施时不要沿用**：

1. 原稿称"这个语义区分在系统里实现了两遍"（`user_cancelled`/`stop_requested` 与 `cancelled`/`upload_stop`）——**不成立**。它们是同一对 `Arc`（证据见 §2.2），是**一个事实的四个名字**，不是两遍实现；第②层没有"收敛两套实现"的议题，只有"改名已由本阶段完成"的既成事实。
2. 原稿称 `:4931` 的回归测试是"任何合并两个令牌的方案都会破坏它"的**硬约束**——**不成立**。该测试把 `upload_stop` 构造成 `true` 后从未传入被测函数（`claim_pipeline_result` 无此参数），断言恒真，检不出任何合并方案。保留两个令牌的理由是上一条语义论证，与这条测试无关。**该测试本身建议在 A3 中改写为真正锁定语义的断言**（"目标失败置位闸门但不置位中止请求"），否则这道防线是空的。

### 3.3 测试观察标志不参与令牌化

`release_package_deploy.rs` 的 `probe.sibling_started`（:1515 字段，:1676/:1682/:1689/:1705 使用）与 `probe.commit_started`（:1498/:1760/:2407）是测试注入的探针，不表达取消意图。把它们令牌化会把测试脚手架焊进生产接口。迁移时按名称排除，**排除清单只含 `probe.*` 前缀字段**。

**注意不要按名称扩大排除范围**：`transport_interrupted` 有**生产**实例——`release_package_deploy.rs:982` 创建（`let transport_interrupted = Arc::new(AtomicBool::new(false));`），:1011 置位，:1058 读取；测试探针另有一个同名字段（:1518）。按名称白名单排除它会把生产标志一起排除掉。

### 3.4 进程树回收改用 processkit 的 `ProcessGroup`

**问题**：当前 `taskkill /PID <pid> /T /F` 只在应用主动走到清理路径时执行。应用崩溃、被任务管理器强杀或断电时，构建进程树会变成孤儿继续运行，且下次启动无法发现它们。这违反 `CONTEXT.md:244`「**构建进程树中止**」在异常路径上的覆盖（"单独结束父进程不算中止完成"）。

**方案**：把 `run_powershell`（`release_package_runtime.rs:141–228`）的进程创建与回收交给 `processkit::Command` / `ProcessGroup`：

- 包含机制由平台决定：Windows 用 Job Object（`Mechanism::JobObject`），其 `ParentDeathCleanup` 为 `WholeTree`——**这是固定的平台能力报告，不依赖任何开关**（crate 文档："guaranteed regardless of the knob"）。拥有者崩溃时由内核关闭 Job 句柄回收整棵树。
- 取消通过 `Command::cancel_on(token)` 绑定，取消后整棵树被拆除，消费路径解析为 `ErrorReason::Cancelled`。
- 逐行输出通过 `RunningProcess::events()`，它把 stdout/stderr 合并为单一有序序列（见下方日志模型澄清）。
- `create_no_window()` 取代当前的 `CREATE_NO_WINDOW`（`runtime.rs:158`）——漏掉这一步会在 Windows 上弹出控制台窗口。

**必须记录的边界（processkit 文档自述）**：

- kill-on-drop 保证**依赖 `Drop` 运行**。`panic = "abort"` 或拥有者被 `SIGKILL`/断电时 Drop 不执行。此时 Windows 仍通过 Job Object 句柄关闭回收——**这正是我们要覆盖的场景**；Linux 的 parent-death 信号只覆盖直接子进程；macOS/BSD 无等价机制。本项目 Windows-first，结论成立，但需在经验文档写明。
- 进程组机制下，调用 `setsid` 的子进程可以逃逸容器。Job Object 机制无此问题。
- `spawn_detached` 有意反转该保证，本设计不得使用。

**async 接入形态**：processkit 是 async-first，本管线是阻塞线程。照抄仓库既有先例 `request_forward/preflight.rs:262`（线程内局部 runtime + `block_on`）。**不得**从已在 tokio runtime 内的线程调用 `block_on`（会 panic）——现有管线在 `thread::spawn` 的独立线程中运行，且这些线程内不存在 tokio runtime（证据见 §2.2），满足该前提。

**日志模型澄清（避免误判为行为变更）**：现有日志的**分区键是 `phase`，不是 stream**——`LogLane::{Frontend, Backend, Upload}` 由 `LogLane::from_phase(&event.phase)` 决定（`release_package_log.rs:21–45`，写入点 `runtime.rs:522–531`）；stdout/stderr 从来只是**行属性**（UI 上是 `[stdout]` 前缀 + 一个红色 class，落盘上是记录文本中间的方括号字段）。因此 `events()` 合并两个流**不破坏**三日志区模型：消费侧仍按 phase 把行送进对应 lane，前端零改动。真正的差别是同一 lane 内两个流的交错由"两个读取线程的到达序"变为"单一有序序列"——确定性更好，但**旧顺序本身不确定，不能逐行当作基线**（见 §8.3）。

**`ProcessSlots` 的处置（原稿遗漏的接口变化点）**：`ProcessSlots`（:270–298）持有 frontend/backend 两个 pid 槽位，`request_cancel:2616` 通过 `terminate_all()` 依赖它同步杀树。改用 `cancel_on(token)` 后 pid 槽位退役、`run_powershell` 的 `pid_slot` 参数消失，`terminate_all()` 的职责移交 processkit 组。B 阶段必须显式处理这三处：`ProcessSlots` 类型、`ActiveRun.process_slots` 字段、`request_cancel` 中的调用。

### 3.5 有界输出的责任归属

**落盘截断**由既有 `release_package_log.rs` 负责，语义以 `CONTEXT.md:203`「运行日志截断」为准：按**单个日志区（lane）**计量，超过容量后保留启动部分与最新部分，并记录中间被丢弃的**字节数**（`START_LIMIT` 1MB / `TAIL_LIMIT` 19MB / `discarded_bytes` / `omission_marker`）。

processkit 的 `OutputBufferPolicy` 是**内存中保留行数**的上限，用途不同。两者**不是替代关系**：B 阶段不得用 `OutputBufferPolicy` 替换落盘截断策略。是否需要在 `events()` 流式模式下额外设置内存上限，由 B1 实测确认（流式消费不缓冲时可能根本不需要）。

---

## 4. 状态所有权与生命周期

### 4.1 令牌归属

| 阶段 | 令牌归属 |
| --- | --- |
| A 阶段（本设计） | 两个令牌由 `start` / `upload_retry` / `command_retry` 各自创建，克隆进 `ActiveRun` 与工作线程。所有权形态与现状一致，仅类型与名称改变 |
| 第②层（本设计之外） | 令牌随 `RunRegistry` 的活动运行条目持有 |

A 阶段不改变归属，是为了让第②层可以在不重做 A 的前提下把令牌移进注册表条目。

### 4.2 生命周期契约（不变量）

以下不变量在 A/B 两阶段都必须保持，逐条对应现有实现：

1. **单活动运行**：任一时刻至多一次运行占据 `ACTIVE_RUN` 槽位。三个入口都以"槽位为空且未 `SHUTTING_DOWN`"为前置条件（:2640–2645 / :2774 / :2883）。
2. **中止请求幂等**：中止请求一旦置位不可撤销。重复的中止请求返回"未请求中止"而不报错（`CONTEXT.md:227` 迟到中止语义）。前端另有一层 latch（`cancelRequested`，二次点击不发 IPC）。
3. **中止与终态认领互斥**：两者在 `claim_lock` 下竞争。中止先到且未提交 → 结果为 `cancelled`；认领先到 → 中止请求不再改变终态。
4. **令牌不跨运行**：两个令牌每次运行新建。
5. **闸门单向**：上传停止闸门只置位，从不复位。全库无 `store(false)` 复位（唯一的 `store(false)` 在 `remote.rs:76` 的 `shutdown_requested`，与本设计无关）。
6. **加锁顺序单向**：`request_cancel` 在 `ACTIVE_RUN` 锁内获取 `claim_lock`（`cancel:3089–3097` → `request_cancel:2610`）；`claim_pipeline_result` 只获取 `claim_lock`。全仓不存在反向持锁路径，**A/B 两阶段都不得引入** `claim_lock` → `ACTIVE_RUN` 的获取顺序。
7. **终态只在收口后形成**：`CONTEXT.md:220` 明确"只有后端完成收口后才形成最终的『已中止』状态"。因此 `cancelled` 终态的推送必须发生在**中止的进程树拆除确认之后**，不能因为收到中止请求就提前推终态（见 §5）。

### 4.3 与状态机词汇的关系

`is_terminal_status`（`:566–568`，反向匹配 `!matches!(status, "running" | "uploading" | "prechecking")`）决定 `PersistentEventSink::status`（`:533–549`）何时 `finalize` 运行清单。A 阶段**不改动**它——它属于第②层的状态词汇议题。A 阶段必须保证：令牌化不改变任何 `emit_status` 的调用时机与顺序，因此 `finalize` 的触发点保持不变。

### 4.4 恢复语义

**崩溃残留有两半，恢复路径都已存在，本设计只引用不新建**：

| 残留 | 既有机制 | 本设计职责 |
| --- | --- | --- |
| 孤儿**进程** | 无（这正是 §3.4 要补的） | B 阶段由 Job Object 内核回收 |
| 运行**日志清单**留在 `lifecycle: "running"` | 启动对账：`main.rs:184–206` 的 `setup()` 调 `initialize_with_project_check`，`release_package_log.rs:887–894` 把 `running` 改写为 `incomplete` | 不改。B 阶段的验收不覆盖这一半 |
| `action_dispatches` 行留在 `status='running'`（`external_run_id` 已写，`dispatches.rs:381–387`） | action center 的启动恢复：`main.rs:339` 调 `recover_interrupted_dispatches` → `dispatches.rs:513–524`，**无 action_type 过滤**，把 `status IN ('pending_confirmation','running')` 一律改写为 `failed` / `result_code='interrupted'` / `error='应用重启，动作执行已中断'`；`dispatches.rs:1101–1147` 有覆盖 `release_package.run` 的回归测试 | **不改（已核实覆盖，无需新增）** |

**已核实的边界**：`ACTIVE_RUN` 槽位完全不落盘（进程内 `static`，`run_id` 每次新建 uuid），因此不存在"重启后槽位被占"的问题。`incomplete` 目前**没有任何消费方**（写入点 `log.rs:888` 与 `runtime.rs:559` 的 Drop 兜底，全仓无读取方；前端也没有历史运行列表 UI），本设计不新增消费方。

**派发记录恢复已知的两处不完整（既有行为，不在本设计范围，记入经验文档）**：① 该恢复是**无差别的一律失败**——若打包实际已成功、仅终态回写未落地，用户会看到「失败 / 应用重启，动作执行已中断」（归因偏保守）；② 恢复只在**重启时**发生，**同一进程内没有兜底**——见 §5 的 panic 行。注意 §8.3-1 的强杀验收会与 ② 相邻，不要混为一谈。

---

## 5. 失败释放路径

| 失败场景 | 现状 | A/B 后 |
| --- | --- | --- |
| 用户点击中止 | `request_cancel` 置两个标志、`terminate_all()` 杀进程树、关闭 SSH | `request_cancel` 改为置两个令牌（`cancel()`）+ 保留 `ssh_sockets.shutdown_all()`；**不再直接杀进程树**，改由持有 processkit 组的管线线程拆除。SSH 关闭仍留在 `request_cancel` 内，因为打断上传靠的就是它 |
| 单个上传目标失败 | 置上传停止闸门，中断兄弟目标 | 不变（见 §3.2） |
| 应用主动退出 | `on_app_exit` 中止活动运行，`wait_for_release_with(5s)`（:3108），然后清理静态存储 | 不变；进程树拆除改由 processkit 组负责 |
| **应用崩溃/被强杀** | **`taskkill` 不执行，进程树成为孤儿** | **由 Job Object 内核回收（B 阶段的核心收益）** |
| 工作线程 panic | 三重后果：① `ActiveRunGuard::drop`（:319–327）只清槽位、不终止进程树 → **进程树继续跑**；② `action_dispatches` 行停在 `running`，任务详情显示「打包中」、按钮禁用，并与部分唯一索引 `mod.rs:74–76` 一起挡住新派发（`deploy.rs:995` 的 `catch_unwind` 只覆盖上传工作线程，运行线程没有）；③ 该会话内无任何收尾，用户只能重启应用 | ① 由 B 阶段覆盖（组随拥有者 drop 而拆除）；②③ 是既有缺口、不在本设计范围，写入经验文档 |
| PowerShell 启动失败 | `CommandError::Spawn`（:163–167） | 映射 processkit 的 spawn 错误，保留可诊断信息，不伪造成功 |
| 管道读取线程异常退出 | `CommandError::Output`（`join_reader:131–139`） | 保持语义；不得把读取失败当作 EOF |
| 进程树拆除未获确认 | 现由 `taskkill` 的宽容分支（"实例不存在即成功"，:251–262）吸收 | 组拆除无此分支：**已退出的进程不构成失败**；OS 未确认的拆除由 `ErrorReason::Teardown` 携带 OS 错误，映射到 `CONTEXT.md:225`「中止清理异常」 |
| 中止清理不完整 | `cancel_and_cleanup`（`deploy.rs:594–600`）配 `cleanup_temps`（:545–578）：后者用 `Err(_) =>` **丢弃底层错误**，产出的 `recovery_paths` **只有路径、没有错误上下文** | 保持"保留中止事实"不变；`ErrorReason::Teardown` 正好承载缺失的错误上下文。**若 B 阶段顺带补齐错误上下文，属于行为变更，必须列入 §7.2 并单独验收** |

**显式拒绝的降级**：不得因为 processkit 的包装而把 spawn 失败降级为"未运行"或被吞掉。错误必须显式返回并保留上下文。

---

## 6. 依赖决策

| 依赖 | 状态 | 退出条件 |
| --- | --- | --- |
| `tokio-util` | 已在依赖（0.7.18），不改 Cargo.toml | 无新增风险 |
| `processkit` | **新增**，`3.3.x`，MIT | 若其 SemVer 承诺被打破（minor 版本出现破坏性变更），或 Windows Job Object 机制在实测中不生效 → 回退到 B 之前的 `taskkill` 实现（A 阶段成果不受影响） |
| `tokio-stream` | 新增传递依赖（随 processkit） | 随 processkit |
| `mutants` | 新增传递依赖（随 processkit，非 optional） | 随 processkit |

**B0 spike（B 阶段的准入条件，实施 B 之前必须完成）**：在真机上确认四件事，全部通过才进 B1。

1. `host_containment()` 报告 `Mechanism::JobObject`，且 `ParentDeathCleanup` 为 `WholeTree`。
2. `create_no_window()` 生效：构建过程中不出现控制台窗口。
3. `events()` 的 `ProcessEvent` 携带 `OutputStream`，足以把行分回 stdout/stderr。
4. PowerShell 输出的解码行为与现状一致（含非 UTF-8 输出的处理），不出现乱码或丢行。

**维护边界**：processkit 只用于**进程创建与回收**。不得把重试、监督、流水线编排交给它——重试作业的生命周期属于本子系统（`RETRY_JOBS` / `COMMAND_RETRIES` / `COMMAND_RETRY_TOKENS`，进程级 `OnceLock<Mutex<HashMap>>`，跨运行存在，`on_app_exit:3124–3138` 整体清空），与 processkit 的 `retry`/`Supervisor` 语义不重合。

---

## 7. 实施阶段

### 7.1 A 阶段：取消令牌迁移（行为保持）

| 步骤 | 范围 | 可独立回退 |
| --- | --- | --- |
| A1 | `release_package_runtime.rs`（116 处出现 / 17 处签名，含 `ActiveRun` 与三个入口） | 是 |
| A2 | `release_package_archive.rs` + `release_package_transfer.rs`（67 处出现 / 14 处签名，纯函数为主） | 是 |
| A3 | `release_package_remote.rs` + `release_package_deploy.rs`（85 处出现 / 26 处签名，测试最密），并完成 §3.2 的名称统一与 §3.3 的断言改写 | 是 |

A 阶段的每一步都**不得**改变：`emit_status` 调用顺序、`is_terminal_status` 判定、`claim_pipeline_result` 的锁内判定、上传停止闸门的置位时机。

A 阶段**不引入** processkit，可独立交付与回退。

### 7.2 B 阶段：进程树回收（含显式行为变更）

| 步骤 | 范围 |
| --- | --- |
| B0 | 执行 §6 的四项 spike，作为 B 的准入条件 |
| B1 | 引入 processkit，建立 `run_powershell` 的 processkit 实现（与原实现并存对照） |
| B2 | 切换调用点；删除 `terminate_process_tree`；处置 `ProcessSlots` / `pid_slot` / `terminate_all`（§3.4） |
| B3 | 补"强杀后无残留"冒烟验证与经验文档 |

**B 阶段行为变更清单（本清单即验收范围，逐条单独验收）**：

| # | 变更 | 说明 |
| --- | --- | --- |
| 1 | 同一 lane 内 stdout/stderr 的交错顺序 | 从"两读取线程到达序"变为"单一有序序列"；确定性改善，旧顺序不可作为逐行基线（§8.3） |
| 2 | 进程创建方式 | 无 shell 的 `processkit::Command` 取代 `std::process::Command`；`create_no_window()` 取代 `CREATE_NO_WINDOW` |
| 3 | 中止时的拆除时序 | `request_cancel` 不再同步杀树；拆除在管线线程内完成，**终态在中止拆除确认后推送**（§4.2 不变量 7） |
| 4 | 进程树拆除的失败分类 | `taskkill` 的宽容分支消失，改为 `ErrorReason::{Cancelled, Teardown}` → 已中止 / 中止清理异常 |
| 5 | 退出码为 `None` 时的呈现 | `ProcessResult::code()` 在超时/信号终止时为 `None`（现状是 `status.code().unwrap_or(-1)`，:226）；需给出显示映射，不得显示为 `-1` 或通用错误 |
| 6 | 工作线程 panic 时的进程树 | 由组随 drop 拆除，不再泄漏（§5） |
| 7 | 管线内新增局部 tokio runtime | 仅存在于管线线程内；`release_package*` 内首次出现 runtime |

**不在 B 阶段变更范围**：日志的分 lane 落盘模型与截断策略（§3.5）、前端任何代码、IPC action 名与状态字符串。

### 7.3 与第②层的接缝

A1–A3 完成后，`RunRegistry` 可以直接持有令牌而不必再动这 269 处出现 / 57 处签名。这是 A 必须早于第②层的原因。

---

## 8. 验证口径

### 8.1 每阶段最低验证

```
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml release_package
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml
```

A 阶段为纯 Rust 侧改动，不涉及渲染层，因此不需要 `pnpm typecheck` / `build:web`（IPC 契约是字符串 action，前端无生成物）。

**但 A 阶段改的就是中止路径，测试与构建不足以支撑"行为保持"这一声明**。A 阶段结束前需要一次真实中止冒烟：启动一次打包 → 中止 → 确认进程树清空、界面进入「已终止」、日志三个 lane 均有收尾。启动产品 UI 需先获得用户许可，未做时必须在交付说明中标注"行为保持仅由单元测试支撑，未做运行时验收"。

### 8.2 测试耦合的实际情况

原稿称 `release_package_runtime.rs:3182–3219` 的两个测试"用 `include_str!` 比对字节偏移，A1 改动这些函数的文本必然失败"——**不成立**，且这个错误前提会误导 A1 的排期。

实际情况：两个测试（`:3183–3198` `exit_blocks_new_retry_state_before_clearing_all_command_tokens` 与 `:3201–3219` `action_dispatch_is_bound_before_worker_spawn_and_finished_before_status_emit`）都是 `include_str!` + `source.find(needle)` 的**子串相对位置**断言，对函数位置与内部改写不敏感，只有下面这些 needle 敏感：

- 测试一（作用域为 `pub fn on_app_exit()` 到 `#[cfg(all(test, windows))]`）：`SHUTTING_DOWN.store(true`、`clear_temporary_stores()`、`COMMAND_RETRIES.get()`、`COMMAND_RETRY_TOKENS.get()`。
- 测试二（作用域为 `pub fn start(` 起）：`associate_release_package_run`、`thread::spawn`、`finish_release_package_run`、`sink.status`。

**处理方式**：A1 不需要预先改写这两个测试，只需不破坏上述 needle 的拼写与相对顺序。真正的风险有两处：①把 `start` 里的 `thread::spawn` 顺手改成 `thread::Builder::new()`（`command_retry` 已是这种形态，见 `:3170` 的断言）会让 needle 消失、`unwrap()` panic；②在 `on_app_exit` 中移除 `clear_temporary_stores()` 或改变它与 `SHUTTING_DOWN.store` 的顺序。**建议**在 A1 顺带把这两个测试改写为行为断言（退出时先阻断新运行、再清理令牌存储），让不变量不再依赖源码文本，但这属于加固，不是阻塞项。

**同一文件 `release_package.rs:4643–4660`** 另有一处同类断言（`:4645` 的 `include_str!("release_package.rs")`，`:4651` 断言 `validate_start_confirmation(` 的出现顺序）。注意：它在 **`release_package.rs`**，不在 `release_package_runtime.rs`。属于第②层范围，本阶段不动。

### 8.3 B 阶段专项验证

每条都必须可证伪；"预期时间""看起来正常"不算通过。

1. **异常退出回收**：启动一次真实打包，在构建进行中执行 `taskkill /F /PID <LazyCat pid>`（`TerminateProcess`，**跳过 `Drop`**，因此走 Job Object 路径）。判定：5 秒内无残留 `powershell.exe` / `java.exe` / `mvn` 进程。
2. **正常退出对照**：托盘正常退出（走 `Drop` 路径）。判定：5 秒内同样无残留。**两条路径的结果不得互相替代**——只有第 1 条能证明 Job Object 的收益，第 2 条证明没有把 Drop 路径改坏。
3. **中止回收**：点击中止。判定：`cancel` IPC 返回后 10 秒内进程树清空，且界面在拆除确认后进入「已终止」（不得先进入终态再拆除）。
4. **输出一致性**：对比 B 之前的基线，**按 stream 分别**比对行数与各自内部顺序（不比对两流的全局交错——旧顺序本身不确定）。判定：每个 lane 的 stdout 行数、stderr 行数完全一致，各自顺序一致。
5. **退出码保真**：构建失败时前端显示真实退出码；超时/信号终止（`code() == None`）时显示 §7.2 变更 5 定义的映射，不被包装成通用错误。
6. **无 TTY 一致性**：确认 `create_no_window()` 生效，构建全程无控制台窗口弹出。

未做运行时验证的部分必须明确标注，不得宣称已验证。

---

## 9. 经验文档与 ADR

- **B 阶段完成时必须更新** `docs/experience/release-package.md`：新增一节说明进程回收改用 processkit 的 `ProcessGroup`、Job Object 机制生效范围，以及 kill-on-drop 依赖 `Drop` 的边界（崩溃场景靠 Job 句柄关闭兜底）。同时记录 A 阶段发现的既有缺口：`ActiveRunGuard::drop` 只清槽位不终止进程树；以及 panic 场景下派发行无兜底收尾（§4.4）。
- **不新增 ADR**。理由：本设计的契约已经存在于 `CONTEXT.md`——中止请求与「已中止」状态的分离（:220）、中止清理异常（:225）、构建进程树中止（:244）——本设计只是换机制，不改变任何一条决定；`ADR-0004`（全局中止与提交边界）与 `ADR-0007`（运行日志使用独立文件）的决定同样不变。**唯一需要在实施中守住的红线**：若把进程树拆除未获确认（`ErrorReason::Teardown`）折叠成普通的 `Cancelled`，就是改写了 `ADR-0004` 中"清理失败仍保留中止终态，但必须暴露错误上下文和人工检查路径"这一分支——出现这种情况必须回头评审，不得在实现里默认处理。
- **第②层的输入**：§3.2 的名称统一已在 A 阶段完成；第②层可直接沿用「中止请求」/「上传停止闸门」两个词汇，不需要再做收敛。

---

## 10. 未决问题

1. **上传停止闸门是否需要独立的令牌类型**：本设计按"独立 `CancellationToken`"处理以保持行为（`cancel()` 对 `store(true)` 是纯机械映射）。第②层可评估它是否根本不需要是令牌类型，而是一个内部失败闩锁——**但改名已在本阶段完成**，第②层无论怎么决定都不会再碰到这批调用点。
2. **processkit 与现有 `EventSink` 的分工**：本设计保留 `EventSink` 作为事件出口，processkit 只负责进程。若 B1 实测发现 `ProcessEvent` 流可以更自然地承载逐行日志，需要重新评估是否让 `EventSink` 退化为适配器。这属于 B 阶段实施中的设计确认点——但**不得改变 lane 分区模型**（§3.4 日志模型澄清）。
3. **`tokio-stream` 与 `mutants` 引入后的 lock 变更范围**：实施时确认是否只影响 `apps/desktop/src-tauri/Cargo.lock`。
4. ~~`action_dispatches` 残留是否被 action center 的启动恢复覆盖~~ —— **已核实（§4.4）：覆盖**，无需进一步动作。剩下两条既有不完整（一律失败、应用内无兜底）记入经验文档即可。
