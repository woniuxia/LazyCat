# pin 引导与 AUMID 一致性

Type: grilling
Status: resolved
Blocked by: 无

## Question

不设显式 AUMID 时，用户 pin 裸 `lazycat.exe` 就能挂上跳转列表——这消掉了「生成带参数快捷方式」的复杂度，但留下两件事：

1. **用户怎么知道要 pin 哪个图标**：绿色包（`pnpm package:win`）当前不生成任何 `.lnk`，用户是自己把 exe 拖到任务栏或右键「固定到任务栏」。这条路径是否需要引导、引导放在哪（浏览器身份面板顶部、首次启动提示、文档）。
2. **AUMID 一致性**：调研的结论是「不设 AUMID 最稳，代价是绿色包移动目录后需重新 pin」。要确认：
   - 是否接受这个代价，还是让安装包（NSIS）在 `NSIS_HOOK_POSTINSTALL` 里用 COM `IPropertyStore` 给开始菜单快捷方式写入 AUMID（`lnk` crate 做不到，会丢 ExtraData）。
   - 绿色包与安装包是否走同一套身份策略，还是允许分叉。
   - 移动目录 / 重命名 exe 后，如何检测「当前进程身份与 pin 的快捷方式不一致」并提示用户重 pin（能否低成本读到任务栏 pin 目录里的 `.lnk`）。

## 交付要求

给出身份策略结论（设或不设 AUMID、安装包与绿色包是否一致）、引导出现的位置与时机，以及一段给用户看的真实引导文字（不是占位符）。

## Answer

### 身份策略：全链路都不设显式 AUMID

| 位置 | 做法 |
| --- | --- |
| 运行时进程 | 不调 `SetCurrentProcessExplicitAppUserModelID`，`ICustomDestinationList::SetAppID` 不传显式值 |
| NSIS 安装包 | 不往任何快捷方式写入 `System.AppUserModel.ID` |
| 绿色包 | 不生成 `.lnk`，用户自己把 exe 固定到任务栏 |
| 文档/引导 | 不提供任何“改 AUMID”的指引 |

理由：写 AUMID 而不设运行时 AUMID 比两边都不写更糟——身份不一致会直接变成用户看得见的双图标。而「全部设上」方案（运行时 + NSIS 用 COM `IPropertyStore` 写入 + 绿色包起草带 AUMID 的 lnk）不但引入 `lnk` crate 做不到的 COM 属性写入，还会让绿色包与安装包分叉成两套身份策略；它换来的只是「移动目录不用重新 pin」，不值。

**接受的代价**：把 LazyCat 目录整个挪走或重命名 exe 之后，原 pin 失效，用户需要重新固定任务栏图标。

### 引导位置：面板顶部可关闭提示条

位置：浏览器身份面板列表上方，与现有顶部状态区同区，不遮挡启动按钮。

文案（可直接用）：

> **不用再给每个浏览器身份占一个任务栏位置**
> 把 LazyCat 固定到任务栏，右键那个图标就能直接打开任意身份。（移动 LazyCat 目录后需要重新固定一次。）
> 　[知道了]

- 点「知道了」后写入 `user_settings` 的一个布尔键（如 `browser_profiles_pin_hint_dismissed`），不再出现。
- 不用弹窗、不用一次性引导流程：会来配别名的人一定看得到这条。

### 自救：不主动检测

不读取 `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar` 里的 `.lnk`，不做路径比对，不做不一致提示。目录移动本来不常见，要检测就得解析 lnk 参数，投入与收益不成比例；文案里那半句已经足够。
