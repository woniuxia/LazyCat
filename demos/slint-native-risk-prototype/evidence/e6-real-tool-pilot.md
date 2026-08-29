# E6 result: real-tool pilot — Base64 ported onto the persistent-container route

Status: passed on 2026-08-29. 目录第 7 项从合成页替换为真实 Base64 工具后，
五条冒烟零退出，24 个单元测试通过，交互实例上完成编解码/错误反馈/复制的
实际操作验证。未发现需要破坏槽位池或小接口模式的集成点；`tool_builder!`
新增了一个可选 setup 钩子，是本次唯一的接口扩展。

## Environment

同 E4/E5：Windows 10 Pro build 26200，Rust 1.93.1，Slint / slint-build 锁定
`=1.17.1` 未动，独立原型（无 LazyCat 进程、数据库或用户数据）。本次新增两个
crates.io 依赖，网络拉取成功：

- `base64 = "0.22"`：对齐主仓 `apps/desktop/src-tauri/src/tools/encode.rs` 的
  引擎口径（`STANDARD` 带 padding / `URL_SAFE_NO_PAD`），错误文案沿用主仓的
  `base64 decode failed: {e}` / `base64url decode failed: {e}`；
- `arboard = { version = "3", default-features = false }`（3.6.1，纯文本模式）：
  系统剪贴板。原型因此首次接触 Slint 之外的 OS 服务。

## 功能面（以主仓为行为基准）

主仓事实源：`apps/desktop/src/utils/base64.ts`（判型 + 解码类型决策）、
`base64.test.ts`（判型用例口径）、`EncodePanel.vue` base64 分支（交互形态）、
`src-tauri/src/tools/encode.rs`（编解码引擎与错误文案）。

原型页面（`Base64Tool`，目录第 7 项，改名 "Base64 tool"）：

- 输入区实时编解码：方向切换（编码/解码，持久状态，primary 高亮）；
- Standard / URL-safe 变体切换；
- 解码方向按 `detectBase64Kind` 移植的判型逻辑自动选字母表，歧义输入按
  manual-choice（用户最近一次显式变体选择，输入清空时复位）决策，
  与主仓 `resolveBase64DecodeKind` 一致；判型明确的输入会把变体开关
  自动同步到判型结果（镜像主仓 `setBase64DisplayKind`）；
- 非法输入在解码方向显示红色错误文案（内容与主仓后端同构），输出清空；
- 复制输出到系统剪贴板（arboard），带行内成功/失败反馈；输出为空时禁用路径。

## 与主仓交互形态的有意适配（按钮触发 → 实时）

主仓 EncodePanel 是按钮触发（编码/解码/互换/清空），试点确认范围是实时转换，
由此做了三个明确适配：

1. 编码方向不自动同步变体开关（变体是编码参数，用户显式选择）；仅解码方向
   按判型结果同步——主仓的 watch 同步在实时模式下会对编码输入产生开关跳动；
2. 解码出错时清空输出（主仓保留旧输出 + toast），实时模式下旧结果伴随错误
   展示会误导；
3. 方向是持久开关而非一次性按钮，实时跟随输入重算。

## 集成摩擦（试点的核心观测）

1. **Slint global 按组件实例隔离 → 回调必须逐实例附加**。MainWindow 级别的
   `global::<G>().on_xxx(...)` 覆盖不到 `ComponentContainer` 内的页面实例，
   `compute`/`copy-output` 必须在 factory 创建组件时挂上。为此给
   `tool_builder!` 宏加了第 4 个可选参数（页面创建后的 setup 钩子），11 个
   合成页调用点经默认参数保持不变。这是 A 阶段"小接口"（factory +
   focus/set/probe）之外的新增扩展点，也是真实工具接入的最小代价。
   跨边界数据（方向、变体、判型结果）全部用 Slint 导出 enum 承载
   （`Base64Direction` / `Base64Variant`），避免 Rust↔Slint 两侧的 magic
   字符串互映射（评审后由字符串协议收紧为 enum）。
2. **函数体局部变量用 `let`，不是 `var`**。`let` 于 1.13.0 引入；照抄最新
   文档示例写 `var` 直接 parse error。函数体内 `if` 语句可用。
3. **UIA 自动化面受限**：Slint 1.17.1 的 UIA 后端对 TextEdit 不支持
   SetValue（`ax_error: action_unsupported`），文本输入自动化只能走真实
   键盘路径；a11y 树可读出两个文本域的值与按钮（本次验证即依赖此路径）。
   另外 a11y 树包含隐藏页的元素（2000 行列表页刷出 400 个元素），
   大页面上树体积可观。
4. **剪贴板集成成本低**：arboard 每次点击 `Clipboard::new()` + `set_text`，
   无可见延迟；`default-features = false` 避开图片支持的重依赖。全量重构建
   增加 31s（debug，一次性）。
5. **回调往返**：每击键一次 UI→Rust→UI 往返（`changed input-text` → Rust
   纯函数 → 属性写回），未做防抖，原型输入规模下无可感知延迟。
6. **状态所有权**：真实页的输入/方向/变体由页面自持，不再绑定
   `PageState.draft`；仅 `focus-request` 保留两线绑定——既保住聚焦探针语义
   （`changed focus-request => input.focus()`），也保证该页实例化时 PageState
   global 存在，`set_probe`/`probe_matches` 的读写在任何活动页上都成立。

## 成本对比（合成页 vs 真实页）

| 项 | 合成页（inherits TextTool） | 真实 Base64 页 |
| --- | --- | --- |
| .slint | 2 行（改名） | ~120 行（含 enum/struct/布局/状态机） |
| Rust | 1 行宏调用 | 纯函数 ~230 行（含 23 个测试）+ 接线 ~45 行 |
| 依赖 | 0 | 2（base64、arboard） |
| 共享接口改动 | 0 | 宏 setup 钩子 ~10 行 |

真实页的全部增量都在"页面自身 + 逐实例 setup"，没有触碰槽位池、可见性切换、
销毁路径或快照禁区（快照机制仍不存在）。

## 验证证据

- `cargo test`：25 passed（23 个新 base64 测试对齐 `base64.test.ts` 全部
  用例 + 编解码往返/错误文案用例；另有 workspace 协议映射回归测试钉住
  Rust↔Slint enum 协议；含既有 workspace 测试）。
- 五条冒烟在评审收紧后的最终构建上零退出：`--startup-smoke`、
  `--focus-smoke`、`--state-smoke`、`--cycle-smoke`、`--loop-smoke`
  （100 次关闭/重开循环 310.2s debug，与 e5 的 250-275s 同量级；首轮
  470.8s 系与并行负载叠加所致，两轮 stderr 均无崩溃签名）。
- 交互实例实际操作验证（computer-use，a11y + 截图，跑在评审收紧前的等价
  构建上；enum 协议收紧属协议内部重构，其行为语义由上述协议映射单测与
  最终构建五条冒烟覆盖，本会话的计算机控制配额未能重启，未在最终构建上
  重做键盘级交互验证）：

| 场景 | 输入 | 结果 |
| --- | --- | --- |
| 实时编码（用户先手试） | `345345` | 输出 `MzQ1MzQ1` |
| 实时编码 URL-safe（无 padding） | `hello` | 输出 `aGVsbG8` |
| 解码非法输入 | `hello` | 输出清空，红色 `base64url decode failed: Invalid input length: 5` |
| 解码判型 Standard（padding） | `Zg==` | 输出 `f`，变体开关 URL-safe → Standard 自动同步 |
| 解码判型 URL-safe（无 padding） | `Zg` | 输出 `f` |
| 复制输出 | 点击复制结果 | 剪贴板读到 `f`，页面显示"已复制到剪贴板" |

## 边界与未验证项（如实记录）

- 视觉验收基于截图与 a11y 树：正常态、错误态、按钮高亮切换、复制反馈均已
  确认。未做：窄窗口/缩放布局、中文 IME 在新页面的真实输入（E5 的 IME 手测
  覆盖的是合成页）、深色主题（原型只有浅色）。
- `--loop-smoke` 首轮 470.8s vs e5 的 250-275s，评审后空闲复跑 310.2s 归位，
  确认首轮为并行负载噪声；两轮均无崩溃签名。
- 未移植（范围外，非遗漏）：EncodePanel 其余编解码器、互换/清空按钮、字符
  计数、剪贴板建议 composable（`useClipboardSuggestion`）、任何持久化。

## Decision

B 试点通过：持久容器槽位路线 + "factory/focus/set/probe + setup 钩子"的小
接口足以承载真实交互工具；回调逐实例附加是唯一必需的接口扩展，未出现
"不断增长的中央注册表"或"factory 模式承载不了真实交互"的信号。真实工具
接入的单位成本可控（见成本对比），该结论可作为是否恢复原生 Slint 方向的
产品决策输入。
