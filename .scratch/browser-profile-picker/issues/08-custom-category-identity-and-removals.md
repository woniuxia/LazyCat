# 自定义分类的条目身份与删除记忆

Type: research
Status: resolved
Blocked by: 无

## Question

01 已决定用 `AppendCategory` 建「浏览器身份」自定义分类，并尊重用户单独删除的条目。需要查清：条目身份怎么给、`GetRemovedDestinations` 的语义、删除状态归谁管、`AppendCategory` 的约束、是否倒逼显式 AUMID、以及代价过高时的折中。

## Answer

证据追加在 [../research/jump-list-feasibility.md](../research/jump-list-feasibility.md) 的「第二轮：自定义分类的身份与删除」一节。结论：

1. **没有条目 ID 可写**：官方只规定 target / args / icon / `PKEY_Title`，自定义分类条目的实际身份等价于 `(SetPath, SetArguments)`。把 `System.AppUserModel.ID` 写到条目 lnk 上是误用（官方 sample、Electron、PowerShell 实现都只写 `PKEY_Title`）。
2. **反解删除靠 `PKEY_Link_Arguments`**（`{436F2667-…,100}`），Electron 的 `ConvertRemovedJumpListItems` 就是这套；标题不能当键。
3. **`GetRemovedDestinations` 返回 `IObjectArray`（IShellItem / IShellLink）**，与 `BeginList` 出参同源，不必紧跟 `BeginList`，且调用本身不清空删除记录。
4. **不处理删除会导致永久自锁**（此前低估）：`AppendCategory` 失败 → 整个分类不显示；失败会话不清空 removed 列表 → 下次继续失败。删除状态 shell 只记一次，干净提交后清空，**因此「下次重建自动恢复」的前提是应用真的读过并消费了删除记录**。
5. **`AppendCategory` 的约束**：分类数、标题长度无文档上限，分类名须唯一；条目受 `pcMinSlots`（10）合计限制；每条支持独立图标；Tasks 恒在底部；自定义分类不能放分隔符；隐私策略可能返回 `E_ACCESSDENIED`；`IShellItem` 需要文件类型注册（否则 `0x80040F03`）。
6. **`SetAppID` 非强制**，但「无显式 AUMID + 自定义分类」既无一手文档也无现实实现佐证——**必须真机验证**。若不成立，只能退回设 AUMID（触发 pin 裸 exe 的双图标风险）或退回 `AddUserTasks`。
7. **成本量化**：会话内过滤 ≈40–60 行（删除只撑一个重建周期，`launch` 后重建会立刻吃掉）；完整「永久尊重删除」≈160–200 行 Rust + 1 个 `user_settings` 键 + 5–7 个测试，且只能人工验收、无法自动化回归。
8. **结论性建议**：若不愿付 (7) 的代价，回到 `AddUserTasks`（条目官方明示不可 pin、不可删除，删除逻辑 0 行），代价只是没有分类标题。

**必须先真机验证的 4 条假设**（并入 07）：无 AUMID 时分类能否挂在 pin 裸 exe 上、removed 是否回传带 args 的 `IShellLink`、删除粒度是否只影响单条、绿色包是否触发 `0x80040F03`。
