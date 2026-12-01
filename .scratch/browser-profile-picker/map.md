# 浏览器身份选择器（任务栏单图标）

## Destination

任务栏上只留一个 LazyCat 图标：左键照旧开主窗口，**右键弹出该图标的任务区（跳转列表），列出全部浏览器身份，选中一个就直接启动对应浏览器的 profile**。达成后，用户不再需要为每个 profile 保留一个任务栏 pin，任务栏占用从 N 个槽降到 1 个。

**状态：路线已走通，没有待决问题。** 下一步是实现。

## Notes

- 领域：LazyCat 桌面端（Tauri 2 + Vue 3），复用已有「浏览器身份」工具（`apps/desktop/src-tauri/src/tools/browser_profiles.rs`、`apps/desktop/src/components/BrowserProfilesPanel.vue`、`apps/desktop/src/spotlight/providers/browser-profiles.ts`）。
- 已具备能力，不必重新设计：Edge/Chrome profile 发现、别名、隐藏、`launchCount` / `lastLaunchedAt`、`tool:browser-profiles:launch`（内部用 `--profile-directory` 启动）、Spotlight provider（含使用频次加权）。
- **主线索**：Windows 原生跳转列表（Jump List），调研见 [research/jump-list-feasibility.md](research/jump-list-feasibility.md)（两轮，每条断言标注【官方文档】/【社区经验】/【推测】）。
- 要照抄的既有样板：`main.rs` 的 `single-instance` 回调与 `--minimized` 参数解析、`tray.rs` 的动态菜单重建、`browser_profiles.rs` 的 `launch_profile_inner`（已含 `ensure_browser_profile_exists` 与 `usage::record`）、`tauri_plugin_notification`。
- **实现第一步必须先验 7 条**（目标机实测已跳过，见 [目标机实测](issues/07-target-machine-verification.md)）：无 AUMID 时能否挂上 pin 裸 exe、运行中是否双图标、条目图标是否生效、标题截断与主题可读性、实际能显示几条、参数能否完整到达 `single-instance`、绿色包移目录后是否失效。其中「能否挂上」与「双图标」不成立时整条路线需重评。
- 用语：`CONTEXT.md` 的 `_Avoid_` 列了 `profile`，面向用户的文案统一用「浏览器身份」。
- 讨论与实现统一用中文；UI 默认浅色主题，视觉方向变更需先确认。

## Decisions so far

- [任务区条目的内容、排序与图标](issues/01-menu-item-content-and-ordering.md)：用 `AddUserTasks`（无分类标题、零删除逻辑）；标题恒为 `Edge — 管理员`；图标用浏览器 exe 图标；按 `launchCount → lastLaunchedAt → browser → profileDir` 排序取前 8，不放管理入口；隐藏身份完全不出现。
- [入口分工与参数链路](issues/02-entry-and-arg-pipeline.md)：参数用 `--browser-profile=edge --profile-dir="Profile 1"` 两个独立开关；冷启动不显示主窗口、完事即退；已在运行时成功静默、失败给 Windows 通知；任务区是唯一新入口，不加托盘子菜单也不加热键。
- [复用 Spotlight 窗口还是新建 picker 窗口](issues/03-reuse-spotlight-or-new-window.md)：被跳转列表方案取代，不再需要自绘选择器窗口。
- [刷新时机与陈旧快照](issues/04-refresh-and-stale-snapshot.md)：启动（含自启）+ 四个配置 action + 每次成功启动身份 + 点陈旧条目失败 + `list` 发现成员变化时重建；`BeginList` 失败延迟重试 3 次后挂 pending；重建串行化并跑在独立 STA 线程；0 身份时提交空列表清除残留。
- [pin 引导与 AUMID 一致性](issues/05-pin-guidance-and-aumid.md)：全链路都不设 AUMID（运行时 / NSIS / 绿色包 / 文档四者一致）；引导做成面板顶部一条可关闭提示条 + 一个 `user_settings` 布尔键；不检测 pin 目录，移到新目录后用户自行重新固定。
- [原生跳转列表能否承载身份列表](issues/06-jump-list-feasibility.md)：可行。用「任务」区承载身份，条目自带路径+参数+图标；不设显式 AUMID 才能让「pin 裸 exe」成立；进程退出后列表保留为旧快照；条目主动截到 8 条；Rust 侧需补 `Win32_UI_Shell_Common` 并在独立 STA 线程调用。
- [自定义分类的条目身份与删除记忆](issues/08-custom-category-identity-and-removals.md)：自定义分类条目没有可写 ID，身份等价于 (path, args)，删除靠 `PKEY_Link_Arguments` 反解；**不消费删除记录会导致 `AppendCategory` 永久失败、整个分类消失**；「永久尊重删除」约 160–200 行 + 一个 `user_settings` 键 + 只能人工验收——这是最终改用 `AddUserTasks` 的原因。
- [目标机实测](issues/07-target-machine-verification.md)：**已跳过、未执行**。7 条假设降为「实现第一步必须先验」。

## Not yet specified

（无。到达目的地前的决策已全部定下。）

## Out of scope

- 自绘的身份选择器窗口（无边框 flyout、复用 Spotlight 的 profiles 模式）：形态由 Explorer 的跳转列表承担，本目的地内不再新建窗口。
- 程序化 pin / unpin 任务栏：Windows 不提供受支持的接口，只能引导用户手动固定。
- 自动合并或管理浏览器自身的任务栏图标：每个 profile 的图标由 Chrome/Edge 与 Windows shell 决定。
- 识别「某个已运行窗口属于哪个 profile」并据此做跳转定位。
- 取消 pin 后为窗口补充身份线索（角标、主题色、标题前缀）。
- 改变「已有窗口时新开还是切到前台」的语义：保持现有 `launch` 行为（新开窗口）。
- 跳转列表不可用时的降级路径（COM 调用失败、系统过旧）：本目的地不做兜底设计，作为已知风险接受。
- 全链路设置显式 AUMID、安装包往快捷方式写 AUMID：与「pin 裸 exe 就能用」互斥，已明确否决。
