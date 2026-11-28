# 资源经验

适用范围：静态资源、浏览器预览和合成壁纸资源。

关键词：`resources`、`offline`、`local preview`、`wallpaper`

## 运行时资源必须离线可用

字体、Monaco 等静态资源不得依赖公网 CDN。构建前确认资源进入应用包，并在断网环境做最小冒烟。资源从打包产物中消失时，同步检查 `tauri.conf.json` / `tauri.conf.webview2.json` 的资源映射与 `scripts/release-all-win.ps1` 的 `$required` 闸门，后者缺失会直接 `throw`。

## 本地视觉预览

设计/布局问题优先复用 `scripts/start-server.ps1` / `stop-server.ps1` 展示独立原型或说明页，不自动启动产品 dev server。预览脚本是沟通工具，不应成为产品运行时依赖。

## 合成壁纸

壁纸合成涉及采集预览、资源路径与 Windows 桌面应用生命周期；实现时保持预览资源临时性，最终产物路径显式，不把采集临时文件当作长期数据。

**使用次数**：0
