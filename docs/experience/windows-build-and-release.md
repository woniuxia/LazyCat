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

## 2026-09-29：PS1 脚本必须带 UTF-8 BOM，否则中文注释会吞掉代码

**场景**：用户要求打 lite 包，`pnpm package:win` 约半分钟"成功"完成且无编译输出，产物 zip 里的 exe 停留在 8 天前。

**问题**：`release-all-win.ps1` / `build-tauri-win.ps1` 是 UTF-8 无 BOM。Windows PowerShell 5.1 对无 BOM 的 ps1 按系统 ANSI 代码页（GBK）解码：`LINK=/ignore:4099` 中文注释的行尾字符（末字节 ≥0x81）被当作 GBK 双字节字符的 lead byte，连同换行符一起吞掉，后续行粘进注释行。`$cmd = ...` 恰好紧跟该注释块，被整行吞进注释，赋值从未执行；`cmd /c ""` 静默退出 0，`tauri build --no-bundle` 从未运行。8a9715d 引入该注释后，lite 打包与 `build:win` NSIS 构建都静默跳过 Rust 编译并打包旧 exe。

**解决**：给含中文的 ps1 前置 UTF-8 BOM（PS 5.1 见 BOM 才按 UTF-8 解码）。用 `[System.Management.Automation.Language.Parser]::ParseFile` 导出实际解析到的函数体，确认 `$cmd` 赋值重新成为独立语句。

**关键点**：
- 失败模式是"退出码 0 + 零输出 + 旧产物"，不是报错；打包验收必须核对 exe 的 mtime/体积或二进制内新增特征串，不能只看脚本成功。
- PowerShell 5.1 下"无 BOM + 中文注释 + 紧跟代码行"就是行吞没风险；中文注释块与代码之间留空行只能降低概率，加 BOM 才是根治。
- 诊断切入点：cargo 输出走 stderr，后台日志要 `2>&1`；`cmd /c` 零输出且退出 0 ⇒ 传入的命令串是空的。
- `ParseFile` 能不执行脚本就拿到 PS 实际解析到的代码，比肉眼读文件可靠（编辑器/工具按 UTF-8 渲染会掩盖编码问题）。

**涉及文件**：

- `scripts/release-all-win.ps1`
- `scripts/build-tauri-win.ps1`

**验证**：`pnpm package:win` 重跑出现 VsDevCmd 横幅、`Compiling lazycat-desktop`、`Finished in 1m27s`；exe/zip mtime 更新；exe 与 zip 内 exe 均含新增 `hosts-toggle-last`/`hosts-open-tool` 特征串（`hosts-open-tool` 已由 ADR-0017 移除，改用 `--hosts-toggle-last` 与 `--browser-profile` 作特征串）；SHA256SUMS 与 zip 实算一致。

**使用次数**：0
