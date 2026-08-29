# Slint 调试原型（动态标签页 demo）

2026-08-29 从归档
[`docs/archive/native-rust-gui/slint-2026-08-28`](../../docs/archive/native-rust-gui/slint-2026-08-28/README.md)
恢复到 `demos/`，作为功能试验的起点。它是独立 cargo 项目，不读写 LazyCat 用户数据，
也不接入 Tauri 应用。

## 已知风险（恢复自当时的硬门槛失败记录）

Slint 1.17.1 的动态标签页在两条实现路线上都命中过崩溃，扩展功能前先读
[`evidence/e3-stage-1-dynamic-tabs.md`](evidence/e3-stage-1-dynamic-tabs.md)：

- 复用预创建的组件句柄：保留状态，但切换标签页时出现陈旧焦点 ID 和
  `properties.rs: Recursion detected` 递归属性 panic（20 次崩 9 次）；
- 在 `ComponentFactory` 内重建句柄：焦点稳定，但离开快照拿不到活动组件状态，
  反复重建触发 FemtoVG `Unable to create Texture object` panic；
- `ComponentContainer` 内使用 `ListView` 会独立触发启动期递归布局，
  当时用非虚拟化 `ScrollView` 规避。

当前代码走的是 factory 重建路线（`--state-smoke` 因此有意以非零退出）。

## Run

```powershell
cd demos/slint-native-risk-prototype
cargo run
```

不需要 LazyCat 进程或数据库。

自动冒烟（会短暂显示窗口后自动退出）：

```powershell
cargo run -- --startup-smoke   # 启动 + 连续打开 12 个标签页
cargo run -- --focus-smoke     # 开页/聚焦探针交替序列
cargo run -- --state-smoke     # 状态恢复验证，当前预期失败（非零退出）
```
