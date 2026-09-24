# Windows 构建与发布经验

适用范围：本地打包、portable、NSIS、WebView2、版本、tag、哈希和 GitHub Release。

关键词：`package:win`、`release:win`、`release:all:win`、`WebView2`、`SkipBuild`

## 命令决策

- 用户只说“打包”或“本地打包”：`pnpm package:win`，生成 lite portable zip 与 SHA256，不上传。
- 正式默认 Release：`pnpm release:win -- -Tag vX.Y.Z`，发布 lite portable。
- 完整发布（lite/full 安装包 + lite 便携包）：`pnpm release:all:win -- -Tag vX.Y.Z`。
- 明确要求 NSIS 安装包：`pnpm build:win`。

`build:portable` 是历史命名，当前底层仍走 NSIS；不要把它当作默认 zip 入口。桌面交付必须通过 Tauri build 嵌入前端资源，不用裸 `cargo build --release` 作为可运行产物。

## 正式发版前置条件

统一根 `package.json`、桌面 `package.json`、`Cargo.toml`、`tauri.conf.json` 四处版本；tag 固定为 `v<version>`。先查本地和远端 tag，再从 `main` 干净工作区执行。版本变更与脚本修复先提交并推送 `origin/main`。

## 默认 lite 与完整发布包

`release-all-win.ps1` 默认 `tauri build --no-bundle` 并只处理 lite portable；`-AllPackages` 才构建 lite/full 安装包和 lite 便携包。产物集合驱动缺失检查、SHA256 与上传，不能扫描目录把历史文件误传。

## 中断恢复

构建已成功但哈希/上传中断时使用原命令追加 `-SkipBuild`；只本地出包追加 `-SkipUpload`。恢复模式仍校验当前模式需要的产物与版本一致性。

## Windows 特有问题

- Git `usr/bin/link.exe` 可能遮蔽 MSVC linker；在 PowerShell 层清理 PATH，不依赖 cmd 字符串替换。
- 自定义 manifest 通过 `tauri_build::WindowsAttributes::app_manifest` 注入，不额外用 `embed-resource` 生成第二份 MANIFEST。
- 运行中的 `.exe` 持有文件锁，重建前先结束进程。
- PowerShell 缺少 `Get-FileHash` 时使用 .NET SHA256 fallback。
- 便携包 DLL 同时兼容 `target/release/` 与 `target/release/deps/` 产物位置。

## LNK4099 与 `LINK=/ignore:4099`

vendored OpenSSL（`openssl-src`，MSVC 路径）用 OpenSSL 自带的 `/Zi /Fdossl_static.pdb` 编译，obj 里只记录 PDB 文件名；这些 obj 被打包进 `libopenssl_sys-*.rlib` 后，link.exe 既找不到 PDB 也不在 `target\<profile>\deps\ossl_static.pdb`，于是对每个被引用的 obj 报一次 `LNK4099: PDB 'ossl_static.pdb' was not found … linking object as if no debug info`。该告警无害，只缺少 OpenSSL C 侧调试信息，Rust 侧调试不受影响。

`build-tauri-win.ps1` 与 `release-all-win.ps1` 统一在 VsDevCmd 之后 `set LINK=/ignore:4099` 静音。两个要点：

- rustc 直接调用 `link.exe`，只有 `LINK` 环境变量会被读取；MSVC 的 `CL` 变量仅 cl.exe 读取，设它无效。
- 该抑制是外科式的，不影响其它链接器诊断（实测 `LNK4098` 等仍会输出）。

已排除的更彻底方案：给 vendored OpenSSL 注入 `CFLAGS=/Z7`（cl 会 `D9025` 用 `/Z7` 覆盖 `/Zi`，链接期 LNK4099 归零），但 `/Z7` 不再产出 `ossl_static.pdb`，而 `openssl-src` 在 MSVC 下固定执行 `nmake install_dev`，OpenSSL makefile 会无条件 `copy.pl ossl_static.pdb`，文件缺失即 `die`（exit 2）导致构建失败 `U1077`。要根治必须 vendor 并修补 `openssl-src`，成本约 32 MB 上游源码与长期跟进，当前不采用。

**使用次数**：0
