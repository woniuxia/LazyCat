# 原生跳转列表承载浏览器身份列表：可行性调研

调研日期：2026-06（仓库基线：`apps/desktop/src-tauri` 当前工作区）
问题来源：[../issues/06-jump-list-feasibility.md](../issues/06-jump-list-feasibility.md)

标注约定：**【官方】** = learn.microsoft.com 或 Chromium 源码等一手来源；**【社区】** = StackOverflow / 项目文档 / 可观察行为；**【推测】** = 无直接依据的工程推断。

---

## 可行性结论

技术上可行，但**不能按任务书里「零成本」的假设成立**：跳转列表的 `ICustomDestinationList::AddUserTasks` 确实能在任务栏右键里放 N 条「动作」，每条可带独立图标与命令行参数，也支持应用不运行时仍展示【官方】，LazyCat 现有链路（`browser_profiles::launch` + 单实例回调转发参数 + `image` crate 写 ico）足以支撑最小实现；真正的风险不在 API，而在**身份一致性**——只有「进程 AUMID == 用户 pin 的快捷方式 AUMID」时跳转列表才会挂到那个图标上，否则就是双图标或列表不生效【官方】。LazyCat 当前既没有设置任何 AUMID（全仓 `SetCurrentProcessExplicitAppUserModelID` / `AppUserModelId` 检索为零），主要交付物又是绿色 zip（`scripts/package-lite-win.ps1` 不生成任何 `.lnk`），所以**默认应该走「不设显式 AUMID」路线**——让 shell 自行推导身份，用户 pin 裸 exe 也能匹配；一旦显式设 AUMID 就同时要改安装包、绿色包引导脚本和已 pin 用户，收益不足以抵成本。另外跳转列表本质是**被动的静态注册表**（术语即 registry：应用启动时 `CommitList` 一次，shell 缓存最后一份好副本），做不出「按 spotlight 频次实时排序」的体验，且激活路径必然要重新拉起 `lazycat.exe`（首次约 1s WebView 冷启动）；因此建议把它定位为**次入口 / 兜底入口**，主交互仍交给 map.md 里规划的独立选择器窗口。

---

## 关键机制与最小实现步骤

### API 序列（【官方】，`ICustomDestinationList` 文档原文序列）

```
SetAppID(仅当有显式 AUMID 时必须，必须在 BeginList 之前)
BeginList(&pcMinSlots, IID_IObjectArray, &removed)
AddUserTasks(IObjectArray<IShellLink>)          // 或 AppendCategory 自定义分类
CommitList()
```

- `AddUserTasks` 只接受 `IShellLink` 集合，且每个 `IShellLink` **必须**提供：PIDL 或目标路径、`SetArguments`、`SetIconLocation`；显示文字必须通过属性存储的 `System.Title`(PKEY_Title) 写入，`SetDescription` 可选做 tooltip。分隔符是「空白 IShellLink + `System.AppUserModel.IsDestListSeparator=TRUE`」，不占条目数【官方】。
- `Tasks` 与 `Destinations` 的语义差别很关键：**Tasks 不能被用户 fix/移除**（"Tasks cannot be pinned or removed"），因此不需要实现 `GetRemovedDestinations` 的「尊重用户删除」义务；而 `AppendCategory` 自定义分类必须处理删除列表，否则 `AppendCategory` 会失败【官方】。
- 列表「不会原地更新」，永远是整份替换（"the old list is replaced with a new list"）【官方】。

### 最小实现步骤（对 LazyCat 而言）

1. 新增 `src/jump_list.rs`（`#[cfg(windows)]`），不设 AUMID，只建 Tasks：
   - 一个独立线程做 `CoInitializeEx(COINIT_APARTMENTTHREADED)`，线程内完成整个 `BeginList → AddUserTasks → CommitList`，然后 `CoUninitialize` 退出【社区：在 UI 消息泵线程上同步调 shell 接口容易卡住/重入】。
   - 取数直接复用现成的 `tools::browser_profiles` 的 list 逻辑（`hidden=false` 的条目，按现有 `sort_profiles` 顺序截断前 N 条）。
   - 每条 `IShellLink`：`SetPath(当前 exe)`、`SetArguments("--browser-profile \"edge|Profile 1\"")`、`SetIconLocation(<数据目录>/jump-icons/xxx.ico)`、属性存储写 `PKEY_Title`= 别名或 `edge_display_name`。
2. 参数入口：`main()` 里新增 `--browser-profile <browser>|<dir>` 解析；单实例回调（`main.rs::tauri_plugin_single_instance::init` 目前忽略 `_args`）改为先扫参数，命中则走 `tools::browser_profiles::execute("launch", …)` 并且**不**显示主窗口、不 emit `EVENT_MAIN_WINDOW_TOGGLE`；冷启动场景在 `setup` 里同样在 `tray::init_tray` 之后处理一次。
3. 刷新时机：`setup` 末尾建一次；`browser_profiles` 的 `save_alias` / `set_hidden` / `launch`（launchCount 变化会影响顺序）成功后各触发一次重建；用「条目签名（title+icon+args 的 hash）」去抖，签名不变直接 return，避免每次启动都写 shell 存储。
4. 失败处理：`BeginList`/`CommitList` 失败只 `eprintln!` 记录 HRESULT 并放弃本次，30s 内不重试（**不要**在失败时阻塞启动或弹错）；沿用 `tray.rs` 的「重建失败只记录」惯例。

### 条目上限与刷新语义（问题清单第 3 条）

- `pcMinSlots`（BeginList 出参）= 用户「跳转列表中最近项目的数量」设置，默认 10；它**只管 destinations**，"does not affect tasks or pinned items, the number of which that can be displayed is based on the space available"【官方】。即 Tasks 没有文档化的硬上限，实际是屏幕空间能放多少。
- 空间不足时"truncated from the bottom up"（从列表底部开始砍）【官方】——意味着 Tasks 区在空间紧张时最先被砍，身份候选要靠后排序就得接受被截断。
- 经验值：1080p 下 Tasks 区大约能放 10 条左右，超过就被砍【社区/推测】，所以实现里应主动截断到 8 条并保证「最近使用/别名」优先。
- 进程退出后列表**保留**（shell 缓存，"Tasks: common application commands, present even when the application is not running"；且"if the application unexpectedly shuts down, the taskbar will use its last known good version of the task list"）【官方】。
- 反向代价：应用不运行时列表是**旧的**。绿色包用户不常驻托盘时，新增身份不会出现在右键里，直到下次启动 LazyCat。
- 关于「菜单正打开时 `BeginList` 返回什么 / 如何重试」：官方文档没有给出专门错误码，只有"CommitList 声明列表完成并可供显示"的说明【官方】；实践共识是把失败当可丢弃事件、下次变更再提交【社区/推测】，实现里不要写「重试 N 次直到成功」的循环。

---

## 风险清单 + 规避方案

### R1（最大）显式 AUMID 与用户手工 pin 的快捷方式不一致 → 双图标 / 跳转列表不生效

- 机制：任务栏用 AUMID 把「运行中的窗口」归到「哪个按钮」；官方要求"若应用使用显式 AppUserModelID，必须把同一个 ID 应用到所有窗口/进程、快捷方式和文件关联"，且快捷方式的 `System.AppUserModel.ID` 是"taskbar 识别该 pin 的正确快捷方式"的依据【官方】。
- 现实：用户 pin 裸 `LazyCat.exe`（绿色包唯一方式，`package-lite-win.ps1` 不生成快捷方式）时，`.lnk` 里没有 `System.AppUserModel.ID`；一旦进程再显式设一个不同的 AUMID，pin 的图标和运行中的图标的 AUMID 就不一致 → 两个图标。SO 上有同构的实测记录：先 pin 未设 AUMID 的 exe、程序运行时设了 AUMID → 双图标；改为「先运行、再从运行中按钮 pin」才正常【社区】。
- 规避（推荐路线）：**完全不设显式 AUMID**。不调 `SetCurrentProcessExplicitAppUserModelID`，也不调 `ICustomDestinationList::SetAppID`——文档明确 `SetAppID` 是 optional，不设时身份在 `BeginList`/`GetRemovedDestinations` 时被推导（只是有性能损失）【官方】。这样 pin 裸 exe、pin 运行中按钮、NSIS 安装出来的快捷方式三种来源都用同一套推导规则，单图标概率最高。
- 若要显式 AUMID（例如以后要 Toast 通知统一身份）：必须同时做 ①NSIS 安装包在创建快捷方式后写 `System.AppUserModel.ID`；Tauri 的 NSIS 配置里没有 AUMID 选项，只能用 `bundle.windows.nsis.installerHooks` 的 `NSIS_HOOK_POSTINSTALL`（官方说明该 hook 在"创建完快捷方式之后"执行）【官方】，在 hook 里用 COM `IPropertyStore` 写属性（NSIS 原生不支持，需要 PowerShell + `Add-Type` 内联 C#，或随包一个 helper exe；`WinShell` 插件的 `SetLnkAUMI` 需要往 NSIS 插件目录塞 dll，不可复现，排除）；②绿色包给用户一个「创建带 AUMID 的快捷方式并引导 pin」的脚本。仓库里已有的 `lnk = "0.5"` crate **不能**写这个属性——它保存时会丢弃 ExtraData（`PropertyStoreDataBlock`），签名注释写着"doesn't save any ExtraData entries"【官方(crate 源码)】。
- 附带事实：**程序化 pin 被系统禁止**（"programmatic pinning by an application is not permitted"）【官方】，所以只能引导用户手动 pin（map.md 的 Out of scope 已经把这点写对了）。

### R2 绿色包移动目录后身份漂移

无显式 AUMID 时身份与 exe 路径/快捷方式绑定【推测，基于 AUMID 推导规则】。用户把 zip 换盘/换目录后，旧的 pin 指向失效路径 → 需要重新 pin。规避：文档里写清「绿色包移动位置后重新 pin 一次」；同时因为跳转列表本身也是按 AUMID 存的，移动后旧列表不会串到新身份上（这算好事）。

### R3 列表陈旧（应用未运行期间新增/改名/隐藏身份）

官方机制决定【官方】。规避：把「身份变更」统一放到已有写库路径上触发重建（见实现步骤 3），并在 UI 里不要承诺「右键立刻反映」；托盘常驻（`autostart` 已支持 `--minimized`）能覆盖大多数情况。

### R4 冷启动延迟与「右键选身份」的体验错位

从跳转列表条目启动 = 拉起 `lazycat.exe` + Tauri/WebView 初始化 + 建托盘 + 再 spawn 浏览器，实测通常 1s 量级【推测】；用户点「用 Edge 工作号开」后屏幕 1s 无反馈。规避：先 spawn 浏览器再继续 init？不行——参数解析发生在 init 之后才有 `tools::helpers` 的 DB 依赖（`launch_profile_inner` 要写 usage 统计）。可行缓解：把参数处理放到 `setup` 里尽可能早（`tray::init_tray` 之前），并让主窗口保持隐藏；或干脆接受，把它定位成兜底入口。

### R5 单实例回调当前丢弃参数

`main.rs` 的 `tauri_plugin_single_instance::init(|app, _args, _cwd| …)` 现在无条件 `reveal_main_window` + emit toggle。改造要点：先判 `--browser-profile`，命中则只启动、不动窗口；否则保持旧行为。改动面小但**必须改**，否则从跳转列表点条目会把主窗口弹出来抢焦点。

### R6 文字长度与主题

条目文字由 shell 渲染并跟随系统浅色/深色主题【推测：shell 自绘，应用不参与】。长度没有文档化上限，实践中按宽度截断并加省略号【推测】。规避：标题控制在一行、≤ 20 字符（`别名` 优先，回退 `edge_display_name`，再回退 `Profile N`），把浏览器名放 `SetDescription`(tooltip) 而不是标题。

### R7 Windows 11

Win11 仍支持——任务栏右键里 Edge/Chrome 的「新建窗口 / 新建 InPrivate 窗口」就是这套 `Tasks`【社区/可观察行为】，API 文档也处于现行维护状态（BeginList/CommitList 页面 2024 年更新）【官方】。未发现 Win11 移除自定义 Tasks 的一手声明【推测】。风险低，但**必须在目标机实测**（尤其 Win11 24H2+ 新任务栏）。

---

## 每个条目的图标能否用 profile 头像

结论：**接口支持每条独立图标，但「用真实头像」只能拿到一部分，主路线建议生成字标图标。**

- 接口层：`IShellLink::SetIconLocation(path, index)` 可以给每条任务指定图标文件（"file containing the icon" + index）【官方】。文档只提 icon file，未声明支持 png；实践中 `.ico` 最稳，`.png` 未验证【推测】。仓库已具备生成能力：`image = "0.25"`（默认 features 含 `ico` 编码器）。
- 数据层（Chrome，Chromium 源码为准）：`Local State` → `profile.info_cache.<profile_dir>.avatar_icon` 的值是 **资源 URL 形式的字符串**，形如 `chrome://theme/IDR_PROFILE_AVATAR_<N>`（`kDefaultUrlPrefix = "chrome://theme/IDR_PROFILE_AVATAR_"`），不是文件路径【官方(Chromium 源码)】。想把 IDR 还原成位图需要 Chromium 的资源包表，不现实。
- 能拿到的真实位图：
  - 默认头像的高分辨率图缓存在 `<User Data>/<Profile N>/Avatars/*.png`（`kHighResAvatarFolderName = "Avatars"`）【官方(Chromium 源码)】。
  - Google 账号头像：`profile.info_cache.<profile_dir>.gaia_picture_file_name`（新写入时固定为 `Google Profile Picture.png`），文件就放在该 profile 目录下【官方(Chromium 源码)】。
- Edge：同为 Chromium，字段结构大概率一致，但取值前缀是否 `edge://theme/...` 未验证【推测】；不要把它做成硬依赖。
- 推荐策略（三层降级，全部本地离线）：
  1. `<profile>/Avatars/*.png` 或 `<profile>/Google Profile Picture.png` 存在 → 转 32×32 `.ico`；
  2. 否则用「别名首字 + 由 profile_dir 派生的稳定色」画圆角方块字标（与 Chrome 默认头像的视觉语言一致）；
  3. 再否则回退到浏览器自身 exe 图标（`windows-icons` 已有）。
- 落盘位置：数据目录下 `jump-icons/<browser>-<sanitized-profile_dir>.ico`，名字要 sanitize（`Profile 1` 带空格）。注意 `SetIconLocation` 拿到的是路径，图标文件必须在应用运行期间保持存在——shell 在应用退出后仍会显示任务条目，删文件会导致条目变成白图标【推测】。

---

## Rust 侧实现路径

### 依赖现状（已核实本地 registry 源码）

- `windows-sys = "0.59"` 已开 `Win32_UI_Shell`；`windows = "0.61"` 已开 `Win32_UI_Shell`、`Win32_UI_Shell_PropertiesSystem`、`Win32_System_Com`、`Win32_System_Com_StructuredStorage`、`Win32_Foundation`。
- 高层的 `ICustomDestinationList`（含 `SetAppID/BeginList/AddUserTasks/CommitList/GetRemovedDestinations`）、`IShellLinkW`、`SetCurrentProcessExplicitAppUserModelID`、CLSID 常量 `DestinationList` / `EnumerableObjectCollection` / `ShellLink` **都在已开的 `Win32_UI_Shell` 下，无需新增 feature**【已核实 `windows-0.61.3` 源码】。
- 需要**新增 1 个 feature**：`Win32_UI_Shell_Common` —— `IObjectArray` / `IObjectCollection`（用来把 `IShellLink` 装进 `IObjectArray`）在这个 feature 下（`windows-0.61.3/src/Windows/Win32/UI/Shell/mod.rs:1` 是 `#[cfg(feature = "Win32_UI_Shell_Common")]`）。**这是唯一必需的 Cargo.toml 改动**。
- 可选新增：`Win32_System_Variant` + `Win32_System_Ole` —— 为了拿 `impl From<&str> for PROPVARIANT`（在 `src/extensions/Win32/System/StructuredStorage.rs`，gated on `Win32_System_Variant` + `Win32_System_Com` + `Win32_System_Ole`）。不想要这两个 feature 也行：手搓 `PROPVARIANT { vt: VT_LPWSTR, … }` + `CoTaskMemFree`，或用 `InitPropVariantFromString*` 系列；**但 `PKEY_Title` 需要自己构造 PROPERTYKEY**——它定义在 `Win32::Storage::EnhancedStorage`（feature 未开），直接 `PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 }` 即可，不必为此开 `Win32_Storage_EnhancedStorage`。
- 不需要新 crate；`lnk`/`windows-icons`/`image` 都能复用，`lnk` 帮不上写 AUMID（见 R1）。

### 调用时机

- 位置：`setup` 里 `tray::init_tray(app.handle())?` 之后触发首次构建（此时数据目录、DB、resource 目录都已就绪）；重建入口统一挂到 `tools::browser_profiles` 的配置变更点与 `launch` 成功后。
- 线程：新建一次性后台线程，`CoInitializeEx(COINIT_APARTMENTTHREADED)` → 构建 → `CoUninitialize`；**不要**放到 Tauri 主线程或 `run_on_main_thread` 里（`tray.rs` 的 `rebuild_hosts_menu` 模式是「调度到主线程」，但跳转列表相反，应该离开主线程）【社区/推测】。
- 仓库现状补充：全仓没有任何 `CoInitializeEx`/`CoCreateInstance` 调用，所以这里要自带 COM 生命周期，不要指望已有初始化。

---

## 备选机制对比

| 机制 | 单个图标 | 候选列表能力 | 图标可定制 | 现成度 | 主要代价 |
| --- | --- | --- | --- | --- | --- |
| **跳转列表 Tasks**（本方案） | ✅ | 8～10 条静态条目，应用不运行时仍显示（但同时是旧数据） | ✅ 每条 `.ico` | 需写 ~200 行 COM（1 个新 feature） | 刷新滞后、激活要走 `lazycat.exe` 冷启动、Win11 需实测、AUMID 一致性风险 |
| **托盘右键菜单**（`tray.rs` 已有动态子菜单） | ✅（托盘图标，不影响任务栏 pin） | 动态、任意条数、可带勾选/禁用、无上限烦恼 | ⚠️ Tauri 菜单项图标在 Windows 上支持有限（`MenuItem` 带 icon 在 Windows 走 HMENU，实践中常不显示）【推测】 | **0 新增依赖**，`build_hosts_submenu` 可照抄 | 用户得去右下角找托盘，而不是右键任务栏图标；托盘默认折叠在「^」里 |
| **任务栏缩略图工具栏**（`ITaskbarList3::ThumbBarAddButtons`） | ✅ | **最多 7 个按钮**，只有图标+tooltip、无文字 | ✅ 每条 ico | 需 `RegisterWindowMessage("TaskbarButtonCreated")` + 消息钩子 | 只能在**悬停/运行中**出现，应用不运行时失效；无文字标签，身份多了认不出【官方】 |
| **`SHAddToRecentDocs` 自动 Recent/Frequent 分类** | ✅ | 系统自动算，应用不控制内容与顺序 | ❌ 无法指定图标 | 一行调用 | 需要文件类型注册（"必须是为该类型的注册处理器"）且条目是"文件/URL"语义；身份不是文件，硬塞会污染「最近使用」【官方】 |

补充说明：

- 跳转列表还能用 `AppendCategory("浏览器身份", …)` 拿到一个**带标题的自定义分类**（比 Tasks 的默认分组更显眼），但代价是要实现 `GetRemovedDestinations` 的「尊重用户删除」逻辑，否则 `AppendCategory` 直接失败【官方】。身份候选是「动作」不是「文件」，语义上 Tasks 更对，建议先用 Tasks。
- 托盘菜单与跳转列表可以**并存**且互补：托盘=常驻、实时、可带管理项；跳转列表=任务栏右键的零额外窗口入口。两者共用同一个「构建条目清单」的纯函数最划算。
- 若要「零启动延迟」，仍只有 map.md 规划的独立选择器窗口那条路（已 pin 单图标 + 左键开窗口）；跳转列表无法替代它，因为它的激活终点永远是命令行参数。

---

## 参考资料

官方文档（learn.microsoft.com，全部 2026-06 拉取）：

1. Taskbar Extensions — Jump Lists / Tasks / 截断规则 / 禁止程序化 pin：https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions
2. `ICustomDestinationList` 接口总览（调用序列、Tasks 不可 pin/remove、整份替换）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-icustomdestinationlist
3. `ICustomDestinationList::BeginList`（pcMinSlots 默认 10、不约束 tasks、removed destinations）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-beginlist
4. `ICustomDestinationList::AddUserTasks`（IShellLink 必须项、PKEY_Title、分隔符、"last known good version"）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-addusertasks
5. `ICustomDestinationList::CommitList`：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-commitlist
6. `ICustomDestinationList::SetAppID`（optional，未设时身份在 BeginList 时推导）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-setappid
7. `SetCurrentProcessExplicitAppUserModelID`（必须在任何 UI / 跳转列表操作 / SHAddToRecentDocs 之前调用）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-setcurrentprocessexplicitappusermodelid
8. Application User Model IDs (AppUserModelIDs)（显式 AUMID 必须同步到窗口/进程/快捷方式；快捷方式 `System.AppUserModel.ID`；Programmatic pinning 不允许）：https://learn.microsoft.com/en-us/windows/win32/shell/appids
9. `IShellLink::SetIconLocation`：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-seticonlocation
10. Tauri v2 配置参考（`bundle.windows.nsis.installerHooks`，`NSIS_HOOK_POSTINSTALL` 在创建快捷方式之后执行）：https://v2.tauri.app/reference/config/

Chromium 源码（一手，用于 avatar 字段形态）：

11. `chrome/browser/profiles/profile_attributes_entry.cc`（`avatar_icon` / `gaia_picture_file_name` / `use_gaia_picture` 键名与写入逻辑）：https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/profiles/profile_attributes_entry.cc
12. `chrome/browser/profiles/profile_avatar_icon_util.cc`（`chrome://theme/IDR_PROFILE_AVATAR_`、`Google Profile Picture.png`、`Avatars` 目录名）：https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/profiles/profile_avatar_icon_util.cc
13. `chrome/common/pref_names.h`（`profile.info_cache`、`profile.avatar_index`）：https://chromium.googlesource.com/chromium/src/+/main/chrome/common/pref_names.h

社区经验：

14. SO: How do I set AppUserModelID on shortcut?（用 `IShellLink` → `IPropertyStore.SetValue(PKEY_AppUserModel_ID)` 写快捷方式；NSIS/WiX 支持）：https://stackoverflow.com/questions/2820983/how-do-i-set-appusermodelid-on-shortcut
15. SO: How to set AppUserModelId of application pinned to Taskbar?（先 pin 后设 AUMID → 双图标；「先运行再从运行中按钮 pin」可解）：https://stackoverflow.com/questions/61806380/how-to-set-appusermodelid-of-application-pinned-to-taskbar
16. Tauri 上游 feature request（跳转列表无内置支持，仍 open，说明只能自己写 COM）：https://github.com/tauri-apps/tauri/issues/14699

仓库内证据（本次实读）：

- `apps/desktop/src-tauri/src/main.rs`：`--minimized` 在 `setup` 里扫描 `std::env::args()`；单实例回调当前丢弃 `_args` 并无条件 `reveal_main_window`。
- `apps/desktop/src-tauri/src/tray.rs`：`build_menu` / `rebuild_hosts_menu` 提供了「配置变化后整体重建菜单 + 失败只记录」的可照抄模式。
- `apps/desktop/src-tauri/src/tools/browser_profiles.rs`：`list_profiles_with_conn` 的排序（hidden → launchCount → lastLaunchedAt → 名称 → 目录）可直接作为跳转列表截断依据；`scan_chromium_profiles` 目前只从 `Local State` 读 `name`，读 avatar 是纯增量。
- `apps/desktop/src-tauri/tauri.conf.json`：`bundle.targets = "all"`、无 NSIS 段、无 AUMID 相关配置。
- `scripts/package-lite-win.ps1`：绿色包流程不生成任何 `.lnk`；`scripts/release-all-win.ps1` 会把 Tauri 生成的 `installer.nsi` 读出来改写（`New-LiteNsisFromFull`），所以「安装包注入 AUMID」有现成的后处理挂点，但那是 R1 路线 B 才需要。


---

## 第二轮：自定义分类的身份与删除

调研日期：2026-06（承接 [../issues/08-custom-category-identity-and-removals.md](../issues/08-custom-category-identity-and-removals.md)）
本轮新增标注：**【官方文档】** = learn.microsoft.com / Microsoft 官方 sample / Electron 官方文档；**【社区经验】** = 真实项目源码或可复现的第三方行为；**【推测】** = 无直接依据的工程推断。

### 0. 结论摘要

| 问题 | 结论 |
| --- | --- |
| 条目身份怎么给 | 跳转列表**没有**「条目 ID」属性可写。官方规定的最小属性集是 (目标路径 / 参数 / 图标 / `System.Title`)，条目身份等价于 **(SetPath, SetArguments) 这一对**；`System.AppUserModel.ID` 是「应用身份」，写到条目 lnk 上不是这个用途【官方文档】+【推测：比较键的确切算法未公开】 |
| `GetRemovedDestinations` | 返回 `IObjectArray`（元素是 `IShellItem` 或 `IShellLink`）；`IShellLink` 分支可用 `PKEY_Link_Arguments` + `GetPath` 反解回业务身份；**不必**紧接 BeginList——`BeginList` 的出参返回的是同一份数据；不处理它的后果是 `AppendCategory` 反复失败、分类**永久不显示**且自锁【官方文档】 |
| 删除状态归谁 | shell 只在**一次干净 commit 之前**记住删除；commit 成功后清空，被删条目下次再加回就正常显示。所以**要永久尊重删除必须应用自己存**【官方文档】 |
| `AppendCategory` 约束 | 分类数、标题长度**均无文档化上限**；条目数受 `pcMinSlots`（默认 10，跨分类合计）与屏幕空间限制；每条独立图标 ✅；分类按 append 顺序排列、Tasks 恒在底部；自定义分类**不能放分隔符**；隐私策略下 `E_ACCESSDENIED`；分类名必须唯一【官方文档】+【社区经验】 |
| 是否倒逼 `SetAppID` | 文档层面**不强制**（`SetAppID` 是 optional）；但 `AppendCategory` 与「文件类型注册 / AUMID」耦合更紧（`0x80040F03`），且现实参考实现（Electron）始终设 AUMID，**无显式 AUMID + 自定义分类**这个组合没有一手文档背书，必须真机实测【官方文档】+【推测】 |
| 尊重删除的真实代价 | 不是「多写 20 行过滤」，而是**约 160–200 行 Rust + 1 个持久化设置项 + 无法自动化的人工验收**；最要命的是**不做持久化就等于删除只生效一个重建周期**，而第一轮计划里的「launch 后重建」会立刻把删除吃掉 |

### 1. 条目身份：没有条目 ID 属性，身份就是 (目标, 参数)

#### 1.1 官方只规定这些属性

`AppendCategory` 与 `AddUserTasks` 对每条 `IShellLink` 的要求完全一致，且是**穷举式**的【官方文档】：

1. `SetIDList`（PIDL）或 `SetPath` / `SetRelativePath`
2. `SetArguments`（自定义分类里**必须有参数**——"Adding an IShellLink object with no arguments to a custom category is not supported"）
3. `SetIconLocation`
4. 显示文字必须写进 `System.Title`（`PKEY_Title`），可选 `SetDescription` 做 tooltip

文档通篇没有出现「item ID」「identity」这类要求。三条合起来就是「哪个目标 + 哪个参数」，这也是 shell 唯一能用来区分「多个条目都指向 `lazycat.exe`」的信息。

#### 1.2 反证：不是 `PKEY_AppUserModel_ID`

- `System.AppUserModel.ID` 的官方定义是「把 processes / files / windows 关联到某个**应用**」的身份；写在快捷方式上的作用是「让任务栏知道该 pin 哪个快捷方式」【官方文档】。
- 三个一手 / 现实参考实现都**只**在条目 lnk 上写 `PKEY_Title`（分隔符再写 `PKEY_AppUserModel_IsDestListSeparator`），从不写 AUMID：
  - Microsoft `CustomJumpListSample.cpp` 的 `_CreateShellLink`【官方 sample】
  - Electron `shell/browser/ui/win/jump_list.cc` 的 `AppendTask`【社区经验：Electron 源码】
  - PowerShell `TaskbarJumpList.cs` 的 `CreateElevatedEntry`【社区经验：PowerShell 源码】
- 若给不同条目写不同 AUMID，等于告诉 shell「这是不同的应用」，会把条目与任务栏按钮/跳转列表的归属搅乱【推测，基于 AUMID 文档语义】。

**结论**：不要写 `PKEY_AppUserModel_ID`；把 `--browser-profile=<browser>|<dir>` 这个参数字符串当作稳定业务键，并保证它跨重建**逐字节不变**（不要塞时间戳、递增序号或路径分隔符变体）。

#### 1.3 具体 API 调用顺序（含 Rust `windows` crate 对应）

```
CoCreateInstance(CLSID_DestinationList) → ICustomDestinationList
  SetAppID(aumid)                                        // 仅当使用显式 AUMID，见 §5
  BeginList(&pcMinSlots, IID_IObjectArray, &removed)     // removed 即「用户删掉的条目」
    CoCreateInstance(CLSID_EnumerableObjectCollection) → IObjectCollection
      for each profile:
        CoCreateInstance(CLSID_ShellLink) → IShellLinkW
        SetPath(<lazycat.exe>)
        SetArguments("--browser-profile=<browser>|<profile_dir>")    // 身份键
        SetIconLocation(<data>/jump-icons/<browser>-<dir>.ico, 0)
        QI(IPropertyStore) → SetValue(PKEY_Title, 标题) → Commit()
        IObjectCollection::AddObject(link)
    AppendCategory(L"浏览器身份", collection as IObjectArray)   // 必须先滤掉 removed 里的条目
    AddUserTasks(...)                                            // 可选
  CommitList()
```

要点【官方 sample + 社区源码】：

- `SetValue(PKEY_Title)` 之后必须 `pso->Commit()`，且应在 `AddObject` 之前完成（官方 sample 即如此）。
- `PKEY_Title` = `PROPERTYKEY{ F29F85E0-4FF9-1068-AB91-08002B27B3D9, 2 }`；`PKEY_Link_Arguments` = `{ 436F2667-14E2-4FEB-B30A-146C53B5B674, 100 }`（反解删除条目时要用）【官方文档】。
- `SetDescription` 超过 260 字符会**静默失败**（返回 S_OK 但条目不进列表）——Electron 实测结论；官方只写了 `INFOTIPSIZE`(1024)【社区经验】。
- PowerShell 的实现用后台 STA 线程构建、不设 `SetAppID`、忽略 `BeginList` 的 removed 出参，并注释说明「跳转列表只要 exe 路径不变就会持久存在」【社区经验】——对「是否每次启动都要重建」有参考价值。

### 2. `GetRemovedDestinations` 语义

#### 2.1 返回什么

- 签名 `HRESULT GetRemovedDestinations(REFIID riid, void **ppv)`；`riid` 通常是 `IID_IObjectArray`，集合元素是 **`IShellItem` 或 `IShellLink`**（"typically an IObjectArray, which represents a collection of IShellItem or IShellLink objects"）【官方文档】。
- 我们这种「同 exe + 不同参数」的自定义分类条目，删除后回来的是 **`IShellLink`**，可读【官方文档（类型）+ 社区经验（Electron 源码按此实现）】：
  - `IShellLink::GetPath()` → `lazycat.exe`
  - `IPropertyStore::GetValue(PKEY_Link_Arguments)` → 我们写进去的 `--browser-profile=...`（**唯一可靠的反解键**）
  - `GetValue(PKEY_Title)` → 标题（会随别名变化，不适合做键）
  - `GetIconLocation` / `GetWorkingDirectory` / `GetDescription`
- Electron 的 `ConvertRemovedJumpListItems` 就是两种元素都分支处理：`IShellItem` → `SIGDN_FILESYSPATH`；`IShellLink` → `PKEY_Link_Arguments` + `PKEY_Title`【社区经验】。
- 兜底注意：官方 sample 对 `IShellItem` 用的是 `IShellItem::Compare(SICHINT_CANONICAL)`；若实测发现删掉一条后回传的是没有参数的裸 `IShellItem`，只能退化到按标题匹配并接受不稳定【推测 / 待实测】。

#### 2.2 调用时机

- **不必**紧接 `BeginList`：`BeginList` 的第三个出参返回的就是**同一份** removed 列表（"The IObjectArray interface retrieved in the ppv parameter represents the same list of removed destinations that is retrieved through GetRemovedDestinations"）【官方文档】。
- 它存在的意义是**另一种时机**：「应用启动、且不打算通过 BeginList 重新生成列表时」读一次（例如只做统计清理、不重建 UI）【官方文档】。文档还建议：即使发现某个被删条目很快会被重新使用，也应**先写不含它的列表**，等用户再次访问后再加回【官方文档】。
- 前置条件：若使用显式 AUMID，必须先 `SetAppID`【官方文档】。
- 它**不清空**删除记忆（"A call to GetRemovedDestinations does not clear the removed destinations data"）；清空只发生在一次全成功的 `BeginList → AppendCategory* → CommitList` 之后【官方文档】。
- 实践建议【推测】：我们的重建流程统一从 `BeginList` 出参取 removed，**不要**在同一个会话里再调 `GetRemovedDestinations`（语义重复，且会话内调用的行为没有文档说明）。

#### 2.3 不实现的后果（比想象的严重）

- `AppendCategory` 会因为「试图加回 removed 列表里的条目」直接失败【官方文档】。
- 失败后 `CommitList` 仍会成功，但 **removed 列表不会被清空**（"For the removed items list to be cleared, all calls to AppendCategory in a session must return successfully"）【官方文档】。于是**下一次重建还会失败**，形成自锁。
- 用户视角：对删除不设防的应用，**整个「浏览器身份」分类会整块消失**（Electron 文档措辞更直接："Windows will not display any custom category that contains any of the removed items"）【官方文档 + 社区经验】。
- 补充：`E_ACCESSDENIED`（隐私策略 / 组策略）时官方要求「继续更新 tasks 并 `CommitList`」，不要整体放弃【官方文档】。

### 3. 删除状态归谁管：shell 只记一次，永久记忆必须自存

#### 3.1 官方时序（这就是全部真相）

1. 用户右键条目 → "Remove from this list"（只对自定义分类条目可用）【官方文档（WinRT 等价描述）】。
2. 下一次 `BeginList` 的 removed 出参里出现该条目【官方文档】。
3. 本次列表**必须不含**它，否则 `AppendCategory` 失败。
4. 一旦本次所有 `AppendCategory` 成功 + `CommitList` 成功 → **removed 列表被清空**（"After that time, a previously removed item can return to the destinations list if the user continues to use the item"）【官方文档：`BeginList` 备注】。

#### 3.2 三种行为的实际结果

| 应用行为 | shell 行为 | 用户观感 |
| --- | --- | --- |
| **同一次会话**里又把它加回去 | `AppendCategory` 失败 → 整个分类不显示；removed 记录保留 → 下次继续失败 | 分类整块消失，且不会自愈 |
| 本次过滤掉、**下次重建**又加回来（不持久化） | 本次分类正常显示且 removed 被清空；下一次重建时它**正常回到列表** | 删了又回来，像没记住 |
| 自己存「已删除」，永不自动加回 | shell 再也不报它（记录已清），列表里也不出现 | 符合「尊重删除」 |

- 因此：**shell 不提供持久删除记忆**，`GetRemovedDestinations` 只能拿到「自上次干净 commit 以来」的删除。想永久尊重删除，必须把身份写进我们自己的存储【官方文档 + 由此推出的必然结论】。
- 官方还额外要求：发现条目被删时应**清理该条目的使用追踪数据**（"It is strongly recommended that an application clear any destination tracking data when the user elects to remove that destination"）——对本项目意味着 `launchCount` / `lastLaunchedAt` 也应一并归零或标记隐藏【官方文档】。
- 用户 pin 的条目不会回到 removed 列表（"The list of pinned destinations is not available to the application"），重复由 shell UI 去重，应用无需处理【官方文档】。

#### 3.3 建议的唯一事实源与数据模型

- 唯一事实源放在现有 `user_settings(key, value, updated_at)` 表（`tools/launcher.rs` 的分组就这么存），键形如 `jump_list.dismissed_profiles`，值为 JSON 字符串数组：`["edge|Default", "chrome|Profile 1"]`【仓库内证据 + 推测】。
- 稳定键 = `browser_id + "|" + profile_dir`（与 `--browser-profile` 参数同源、同序列化，避免两套编码漂移）。
- 解除条件（官方建议「用户再次访问后再加回」）：用户在 LazyCat 里**从 UI 启动 / 打开该身份**时，把该键从 dismissed 移除再重建【官方文档（re-add only after the user has again accessed it）+ 推测】。
- 写失败处理：持久化失败时**本次仍然过滤**（fail-safe），只记日志；否则会因「写不进去 → 加回去 → 分类整块消失」而更糟【推测】。

### 4. `AppendCategory` 的其它约束（逐条核对问题清单第 4 条）

| 约束 | 结论 | 依据 |
| --- | --- | --- |
| 能建几个自定义分类 | **无文档化上限**；同一会话可多次 `AppendCategory`，但要求各分类内容**互斥**（同一场景别重复放同一条目） | 【官方文档】 |
| 分类标题长度 | **无文档化上限**（支持 `@shell32.dll,-1324` 这类间接字符串做本地化）；过长由 shell 自行截断 | 【官方文档】+【推测】 |
| 分类名唯一性 | 必须唯一，重名会导致 "presentation issues" | 【官方文档】 |
| 条目数量上限 | `pcMinSlots`（默认 10）是所有分类 destinations 的**合计展示上限**；超出仍可添加但不显示；前 4 个 separator / header 不占名额 | 【官方文档】 |
| 每条独立图标 | 支持，`SetIconLocation(path, index)`；图标文件必须在应用退出后仍存在 | 【官方文档】 |
| 与 Tasks / Recent 的先后 | 分类按 append 顺序出现、条目按 `IObjectArray` 内顺序；空间不足从**底部**开始截断；Tasks 恒在底部（WinRT 文档明写，Win32 同构） | 【官方文档】+【推测：Win32 具体顺序】 |
| 分隔符 | 自定义分类里**不能**放分隔符，只允许在标准 Tasks 分类 | 【社区经验：Electron 源码 + 文档】 |
| 隐私设置 | 可能返回 `E_ACCESSDENIED`，此时应继续写 tasks 并 commit | 【官方文档】 |
| 文件类型注册 | 放 `IShellItem`（文件）而不是带参数的 `IShellLink` 时，应用必须是该文件类型的注册处理器，否则 `0x80040F03`；官方也把它与「用了显式 AUMID 却没在注册里带上 AUMID」联系起来 | 【官方文档】 |
| 空分类 | 未文档化；Electron 在 items 为空时直接跳过 `AppendCategory` 并返回成功——建议照抄（全部条目被删光的场景） | 【社区经验】+【推测】 |
| 列表整体替换 | 没有「原地更新」，每次都是整份替换 | 【官方文档】 |

### 5. `AppendCategory` 是否倒逼 `SetAppID`

- 文档层面：`SetAppID` **optional**，不设时 shell 在 `BeginList` / `GetRemovedDestinations` 时推导身份（只是有性能代价）【官方文档】；`AppendCategory` 页面也没有「必须先 SetAppID」的要求【官方文档】。
- 但两条硬耦合值得注意：
  1. 一旦设了显式 AUMID，`AppendCategory` 的 `0x80040F03` 就可能来自「文件类型 / PROGID 注册里没带同一个 AUMID」【官方文档】。
  2. 没有显式 AUMID 的应用必须在**应用进程内**调用 `ICustomDestinationList`（我们计划的后台线程符合），否则 "those calls will have no effect"【官方文档】。
- 现实参考：PowerShell 的 Tasks 跳转列表在**不设 AUMID** 的裸 `pwsh.exe` 上可用（但它用 `AddUserTasks`，条目不可删）【社区经验】；Electron 则**始终** `SetAppID(Browser::Get()->GetAppUserModelID())`，其 AUMID 由安装器写进快捷方式属性【社区经验】。
- **结论**：`AppendCategory` 本身不强制 `SetAppID`，第一轮 R1「不设显式 AUMID、避免 pin 裸 exe 双图标」的结论仍然成立；但「**无显式 AUMID + 自定义分类**」这个具体组合**没有任何一手文档或现实实现佐证**，属于必须真机验证的假设。若实测在 pin 裸 exe 场景下分类不出现，只剩两条路：设显式 AUMID（回到 R1 的双图标代价）或退回 `AddUserTasks`（无分类标题、条目不可删）。

### 6. 折中方案与代价

| 方案 | 做法 | 代价 | 用户观感 |
| --- | --- | --- | --- |
| **A. 会话内过滤（最小合规）** | 每次重建从 `BeginList` 出参取 removed，过滤后再 `AppendCategory`，**不持久化** | ~40–60 行 + 1 个单测；不新增设置项 | 删除只撑到下一次重建；第一轮计划里「launch 后重建」会让删除几乎立刻失效 |
| **B. 持久化 dismissed（完整尊重）** | A + `user_settings` 存稳定键 + 用户再次启动该身份时解除 | 约 **160–200 行 Rust**、1 个设置键、5–7 个测试、**人工验收**（无法自动化） | 与原生应用一致 |
| **C. 用 `AddUserTasks`，不给删除机会** | 回到第一轮推荐方案；Tasks 条目 "cannot be pinned or removed" | **0 行删除逻辑** | 没有「浏览器身份」分类标题，条目混在 LazyCat 的命令区；用户根本删不掉，也就没有「尊重删除」问题 |
| **D. 分类只放少量固定入口** | 只把 3 个最高频身份放进自定义分类，其余靠选择器窗口 | 介于 A / B 之间 | 删除机会少，但一旦删掉仍需 A 才不整块消失 |
| **E. 用 `DeleteList` 当逃生门** | 分类因历史 removed 记录反复失败时，`DeleteList` 整份清掉再重建（会连带清空用户 pin 的 jump list 条目） | ~15 行 | 粗暴，不建议默认启用 |

推荐顺序：**A 是任何 `AppendCategory` 方案的下限**（不做 A 会出现「分类整块消失、永不自愈」的线上事故）；是否升级到 B 取决于能否接受「用户点删除后条目会在下次重建时回来」；如果两者都不要，**直接选 C**，这也是第一轮已给出的建议。

容易被低估的附加成本：

- **验收无法自动化**：触发删除只能靠人手右键任务栏图标 → "Remove from this list"，程序无法模拟；每次回归都要手工操作，并需用 `DeleteList` 或删掉 `%APPDATA%\Microsoft\Windows\Recent\CustomDestinations\*.customDestinations-ms` 重置状态（本机实测确认这些缓存文件存在）【推测 + 本机观察】。
- **身份键一旦变化，删除记忆就失效**：改 `--browser-profile` 的参数格式、改分隔符、profile 目录改名，都会让旧 dismissed 键变孤儿（表现为「删掉的条目又回来了」），数据结构里要额外考虑版本 / 清理【推测】。
- **卸载 / 迁移残留**：dismissed 存在 SQLite 里，重装或换机后删除记忆丢失；不过那时 jump list 本身也随 AUMID / exe 路径重建，可接受【推测】。

### 7. 仍需在目标机实测的假设（实现前必须先验）

1. **无显式 AUMID 时，`AppendCategory` 是否成功并把分类挂到「pin 裸 exe」的任务栏按钮上**（决定 §5 的路线）。
2. **删除一条条目后，removed 数组里回传的是否真的是带 `PKEY_Link_Arguments` 的 `IShellLink`**（决定反解键）。
3. **身份粒度**：删掉 `edge|Profile 1` 是否只影响这一条，而不是把同 exe 的整块分类判为「contains removed item」（文档未说明比较算法；若粒度是「目标路径」，本方案会退化成「删一条 = 全没」的不可用状态，必须立刻退回方案 C）。
4. **`AppendCategory` 在没有文件类型注册的绿色包环境是否返回 `0x80040F03`**（我们放的是带参数的 `IShellLink`，理论上不需要注册，但没有一手证据）。

### 参考资料（第二轮新增）

官方文档：

17. `ICustomDestinationList::AppendCategory`（必须项、分类唯一名、append 顺序与截断、`0x80040F03`、`E_ACCESSDENIED`、"all calls must succeed to clear removed list"）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-appendcategory
18. `ICustomDestinationList::GetRemovedDestinations`（返回 `IShellItem`/`IShellLink`、与 BeginList 同源、不清空、`SetAppID` 前置、建议清追踪数据）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-getremoveddestinations
19. `ICustomDestinationList::BeginList`（removed 出参语义、commit 后清空、`pcMinSlots` 合计口径、前 4 个 header 免费）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-beginlist
20. `ICustomDestinationList` 接口总览（`SetAppID` optional、调用序列、文件类型必须是注册处理器、"If the user removes an item from the list, that removal must be honored"）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-icustomdestinationlist
21. `CommitList` / `AbortList` / `DeleteList`（提交语义与逃生门）：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-commitlist 、 https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-abortlist 、 https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-deletelist
22. `System.AppUserModel.ID` 属性定义（应用身份、窗口用 `SHGetPropertyStoreForWindow`、`formatID 9F4C2855-...` / `propID 5`）：https://learn.microsoft.com/en-us/windows/win32/properties/props-system-appusermodel-id
23. `System.Link.Arguments`（`PKEY_Link_Arguments` = `436F2667-14E2-4FEB-B30A-146C53B5B674`, propID 100，反解删除条目参数用）：https://learn.microsoft.com/en-us/windows/win32/properties/props-system-link-arguments
24. Application User Model IDs（无显式 AUMID 必须**在进程内**调 `ICustomDestinationList`；`AppendCategory` 的 `IShellItem` 依赖 PROGID 注册）：https://learn.microsoft.com/en-us/windows/win32/shell/appids
25. WinRT `JumpListItem.RemovedByUser`（系统标记「被用户删除」，要求应用自己同步内部状态、不得在条件重新满足前加回；自定义分组条目可右键 "Remove from this list"）：https://learn.microsoft.com/en-us/uwp/api/windows.ui.startscreen.jumplistitem
26. WinRT `JumpList`（system-managed groups 永远在最上、Tasks 永远在最下；该 API **需要 package identity**，非打包应用不可用 → LazyCat 只能走 COM）：https://learn.microsoft.com/en-us/uwp/api/windows.ui.startscreen.jumplist 、 https://learn.microsoft.com/en-us/windows/apps/develop/windows-integration/jump-list

Microsoft 官方 sample：

27. `CustomJumpListSample.cpp`（`_CreateShellLink` 只写 `PKEY_Title` 并 `Commit`；`_IsItemInArray` 用 `IShellItem::Compare(SICHINT_CANONICAL)` 匹配删除项；`CreateJumpList` 注释说明必须尊重删除、应清理追踪数据、用户再次使用时才可加回）：https://github.com/microsoft/Windows-classic-samples/blob/main/Samples/Win7Samples/winui/shell/appshellintegration/CustomJumpList/CustomJumpListSample.cpp

社区 / 实现源码：

28. Electron `shell/browser/ui/win/jump_list.cc`（`AppendTask` 只写 `PKEY_Title`；`ConvertRemovedJumpListItems` 用 `PKEY_Link_Arguments` + `PKEY_Title` 反解删除条目；`Begin` 里先 `SetAppID`；`0x80040F03` → file type registration 错误码解析）：https://github.com/electron/electron/blob/main/shell/browser/ui/win/jump_list.cc
29. Electron `shell/browser/api/electron_api_app.cc`（`getJumpListSettings` = `BeginList` 读 removed 后 `AbortList`；`setJumpList` 全流程）：https://github.com/electron/electron/blob/main/shell/browser/api/electron_api_app.cc
30. Electron 文档 `app.getJumpListSettings` / `app.setJumpList`（"removed items ... must not be re-added ... Windows will not display any custom category that contains any of the removed items"、description 上限 260 字符、分隔符仅允许出现在 Tasks）：https://www.electronjs.org/docs/latest/api/app
31. PowerShell `TaskbarJumpList.cs`（后台 STA 线程建 Tasks 跳转列表、不设 `SetAppID`、`PKEY_Title` + `Commit`、`IShellLinkDataList` 改 flags、失败只忽略）：https://github.com/PowerShell/PowerShell/blob/master/src/Microsoft.PowerShell.ConsoleHost/WindowsTaskbarJumpList/TaskbarJumpList.cs

仓库内证据（本轮实读 / 实查）：

- `apps/desktop/src-tauri/src/tools/helpers.rs:152` 建 `user_settings(key, value, updated_at)`；`tools/launcher.rs:557+` 已把 JSON 存进 `user_settings`（`jump_list.dismissed_profiles` 可照此实现，无需新表 / 迁移）。
- 本机 `%APPDATA%\Microsoft\Windows\Recent\CustomDestinations\*.customDestinations-ms` 存在多份第三方应用（Edge / Vivaldi）跳转列表缓存，每条 lnk 内含 title / 目标 / 参数，可用于手工重置与排查；用户删除历史同样落在这些文件里，程序无法直接读写。
