# 原生跳转列表能否承载身份列表

Type: research
Status: resolved
Blocked by: 无

## Question

在 Windows 上，右键任务栏图标弹出的原生菜单里有「任务」区（跳转列表 / Jump List），Edge 和 Chrome 就是用它放「新建窗口」「最近关闭」这类条目。如果 LazyCat 把每个浏览器身份注册成一个任务条目，那么用户只需要 pin 一个 LazyCat 图标：左键照旧开主窗口，右键就得到身份候选列表。

需要确认这条路在 Tauri 2 + LazyCat 现状下是否成立，以及边界在哪（完整问题清单见下方 Answer 前的原始范围）。

## Answer

**结论：可行，且不需要自绘窗口。** 但「零成本」不成立，代价集中在三处：菜单样式不可控、条目是快照、点条目要起进程。

详细证据见 [../research/jump-list-feasibility.md](../research/jump-list-feasibility.md)（每条断言标注了【官方文档】/【社区经验】/【推测】）。要点：

1. **最小实现**：`SetAppID(可选) → BeginList → AddUserTasks → CommitList`。每条任务是一个 `IShellLink`，必须给路径 + `SetArguments` + `SetIconLocation`，标题走 `PKEY_Title`。Tasks 不可被用户 pin 或删除，所以不需要实现 `GetRemovedDestinations`；若改用 `AppendCategory` 自定义分类则必须实现，否则调用直接失败。
2. **AUMID 可以不设**：`SetAppID` 是可选参数，不设置时由 shell 按 exe 推导身份。LazyCat 全仓目前零 AUMID，绿色包也不生成任何 `.lnk`，用户只能 pin 裸 exe——**不设 AUMID 正好让「pin 裸 exe」这条路径成立**。代价是绿色包移动到新目录后需要重新 pin。
3. **最大风险**：显式 AUMID 与用户 pin 的 `.lnk` 里记录的 AUMID 不一致时，会出现「pin 图标 + 运行中图标」双图标，或跳转列表不生效。规避方式是彻底不设 AUMID；若将来必须设，只能在 NSIS 的 `NSIS_HOOK_POSTINSTALL` 里用 COM `IPropertyStore` 写进快捷方式（`lnk` crate 帮不上，保存时会丢弃 ExtraData）。
4. **条目上限**：官方默认 destinations 槽位是 10，Tasks 受屏幕空间约束、从底部截断。实现上应主动截到 8 条。
5. **生命周期**：进程退出后跳转列表仍保留（shell 缓存 last known good）——**应用没在跑时菜单里是旧快照**。这是这条路最实质的体验代价。
6. **点击代价**：点条目等于启动一次 `lazycat.exe --参数`，再由 `single-instance` 接管。应用常驻托盘时只是多起一个进程；应用没跑时要付一次冷启动。
7. **图标**：支持每条任务独立用 ico。但 Chrome 的 `avatar_icon` 是 `chrome://theme/IDR_PROFILE_AVATAR_N` 资源串，不是文件；能拿到真图的只有 `<profile>/Avatars/*.png` 与 `Google Profile Picture.png`，Edge 侧未验证。建议三层降级：真图 →「别名首字 + 稳定色」字标 ico（`image` crate 可编码 ico）→ 浏览器 exe 图标。
8. **Rust 侧**：`windows 0.61` 的 `ICustomDestinationList` / `IShellLinkW` 已在 `Win32_UI_Shell` 下可直用，只需补 `Win32_UI_Shell_Common`（`IObjectArray` / `IObjectCollection`）。**必须在独立 STA 线程里 `CoInitializeEx` 调用，不能放主线程**（`tray.rs` 的 `run_on_main_thread` 模式不适用）。
9. **入口改造**：`main.rs` 的单实例回调现在丢弃 args 并无条件 `reveal_main_window`，必须先解析身份参数再决定行为。
10. **备选对比**：托盘右键菜单零依赖可沿用，但位置在右下角；缩略图工具栏最多 7 个、无文字、只在运行时可用；`SHAddToRecentDocs` 图标不可控且需要文件类型注册。三者都不如跳转列表「就在鼠标该在的地方」。

**据此改变的方案形状**：不再需要自绘选择器窗口（原 01/03 的形态讨论作废），入口语义从「点击即选择器」变成「左键照旧、右键走任务区」，也不需要为带参数快捷方式做引导（原 05 改写）。新出现的硬问题变成：快照陈旧、刷新时机、以及必须在目标机实测的双图标/AUMID 风险。
