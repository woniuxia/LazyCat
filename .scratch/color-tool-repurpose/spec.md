Type: task
Labels: ready-for-agent

# 取色与配色工具重排（颜色转换优化）

## Problem Statement

颜色工具目前把 6 种格式输入（HEX/RGB/HSL/HSV/HWB/CMYK）、9 组配色推荐、9 套预设调色板和 WCAG 对比度检查全部平铺在一页里。用户打开后不知道从哪下手：主任务"挑一个颜色、生成配色方案"被转换器形态的输入行淹没；手上已有一个颜色值（如 `rgb(24, 144, 255)` 或 `#1890FF`）时也不知道该贴到哪一格；HSV/HWB/CMYK 等低频格式长期占据视觉主位，只会增加噪音。用户反馈是"乱"和"迷惑"，本质是工具的核心身份与界面形态不匹配：它实际是取色与配色工具，格式查看与复制只是副产品。

## Solution

按"配色优先、转换为辅"重排信息架构：顶部保留大色板预览 + 取色器，并新增唯一的智能粘贴输入框，支持粘贴 `#RGB`/`#RRGGBB`、`rgb()`/`rgba()`、`hsl()`/`hsla()` 和纯数字元组自动识别为当前颜色，解析失败给出明确错误提示。配色推荐（主任务本体）上移到格式输入之前；格式输入默认只显示 HEX/RGB/HSL 三行，HSV/HWB/CMYK 收入"更多格式"折叠区。配色推荐保留全部 9 组，色块 hover 显示 HEX 并支持复制单个色值。预设调色板与对比度检查置底保留，不删减任何功能。工具目录中的名称与描述同步改为"取色与配色"方向，与工具的实际身份一致。

## User Stories

1. As a developer, I want the color tool to present picking a color and generating color schemes as its primary flow, so that the page matches what I actually came to do.
2. As a developer, I want a single prominent input box where I can paste any common color text, so that I do not have to figure out which of the many fields accepts my value.
3. As a developer, I want pasted `#RGB` and `#RRGGBB` hex values to be recognized as the current color, so that values copied from CSS or design tools work immediately.
4. As a developer, I want pasted `rgb()` and `rgba()` function strings to be recognized, so that I can bring in values from stylesheets and code.
5. As a developer, I want pasted `hsl()` and `hsla()` function strings to be recognized, so that design-token values convert without manual field-by-field entry.
6. As a developer, I want pasted plain number tuples (e.g. `24, 144, 255`) to be recognized, so that values from logs or team chat convert without cleanup.
7. As a developer, I want an unrecognized paste to show a clear error message instead of being silently ignored, so that I know my input was not accepted and why.
8. As a developer, I want the color swatch preview and picker to stay at the top of the page, so that the current color remains the visual anchor while I work.
9. As a developer, I want the color harmony schemes to appear before the format inputs, so that the primary task is not buried below converter UI.
10. As a developer, I want all nine harmony scheme rows retained (互补/类似/三角色/分裂互补/矩形/正方/单色系/暖色渐变/饱和度梯度), so that existing scheme variety is not reduced.
11. As a developer, I want hovering a harmony swatch to show its hex value, so that I can read the exact color without clicking.
12. As a developer, I want to copy a single swatch's hex value directly, so that I can take one color from a scheme without copying the whole row.
13. As a developer, I want clicking a swatch to keep applying that color as the current color, so that picking from schemes stays a one-click flow.
14. As a developer, I want only HEX, RGB and HSL format inputs visible by default, so that the common formats are readable without scrolling past rare ones.
15. As a developer, I want HSV, HWB and CMYK inputs collapsed under a "更多格式" disclosure, so that they remain available without occupying the default view.
16. As a developer, I want the disclosure state to persist while the tab stays open, so that repeated edits do not force me to re-expand it.
17. As a developer, I want editing any visible format field to keep syncing every other format, so that existing all-format sync behavior is preserved.
18. As a developer, I want the preset palette section moved below the primary flow, so that browsing reference palettes is an optional secondary activity.
19. As a developer, I want all palette tabs retained, so that no preset collection is lost in the redesign.
20. As a developer, I want the WCAG contrast check retained at the bottom, so that accessibility checking stays part of the tool without competing with the primary flow.
21. As a developer, I want the tool catalog entry renamed to reflect 取色与配色 as the tool's identity, so that the entry matches what the page actually offers.
22. As a developer, I want the catalog description updated accordingly, so that I can find the tool by the task it solves.
23. As a developer, I want the paste parser to explicitly reject function-style `hsv()`/`hwb()`/`cmyk()` inputs with a clear message, so that the tool's promise about supported formats matches its real maintenance boundary.
24. As a developer, I want all changes to work offline with no runtime dependency on public CDNs, so that the tool keeps satisfying LazyCat's offline core path.
25. As a developer, I want the panel to stay usable in narrow windows after reordering, so that the new layout does not introduce overflow or cramped rows.
26. As a developer, I want the visual style to remain consistent with the existing clean light/dark theming, so that the redesign does not drift from the rest of the app.

## Implementation Decisions

- 工具定位遵循 CONTEXT.md 已确立的术语：取色与配色工具（配色优先、转换为辅）、智能粘贴、更多格式。
- 智能粘贴解析器作为纯函数实现，支持 `#RGB`、`#RRGGBB`、`rgb()`/`rgba()`、`hsl()`/`hsla()` 和 3 或 4 个数字的纯数字元组（按 RGB 解释）；明确不支持 `hsv()`/`hwb()`/`cmyk()` 函数式写法，无法识别时返回明确的失败结果，由组件呈现错误提示，不做静默兜底。
- 现有内嵌在颜色组件中的各格式转换函数（hex/rgb/hsl/hsv/hwb/cmyk 互转、相对亮度与对比度计算）迁移到同一纯函数模块，组件只保留状态编排与 UI 绑定；转换算法与四舍五入行为保持不变。
- 布局主次重排：取色器 + 色板 + 智能粘贴输入为顶部主入口；配色推荐第二区；格式输入默认三行（HEX/RGB/HSL），"更多格式"折叠区收纳 HSV/HWB/CMYK；调色板与对比度检查置底。
- 配色推荐交互增强仅限：hover 显示色块 HEX、点击复制单个色值；不新增配色方案、不改变方案算法。
- 折叠状态为组件内会话状态，跟随现有统一标签页缓存契约；不引入持久化。
- 工具目录条目的名称与描述更新为"取色与配色"方向；工具 id 与注册方式不变，不影响现有打开路径。
- 不修改任何 IPC、bridge、Rust 侧代码；纯渲染层改动。
- 现有功能（调色板 9 套、对比度检查、格式同步、点击应用）全部保留，只做位置与展示层次调整，符合"停止扩展"边界——本次不新增格式类型或检查能力。

## Testing Decisions

- 好的测试只覆盖外部可观察行为：给定输入文本 → 解析得到的颜色值或明确的失败；给定 RGB → 各格式的输出值。不测组件内部状态或渲染细节。
- 新接缝只有一个：颜色纯函数模块。智能粘贴解析器与迁移后的转换函数在同目录 `*.test.ts` 中做单元测试，重点覆盖：每种支持的输入形态的成功解析、简写 hex、大小写与空白容忍、非法输入与不支持的函数式写法的失败路径、往返转换一致性。
- 测试先例：同目录纯函数测试模式（如 base64、textWorkbench 的既有测试文件）。
- UI 层不加组件测试（代码库无先例）：以 `pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 和人工验收覆盖，验收路径包括粘贴各格式、折叠区展开/收起、hover 复制、窄窗口与双主题检查；运行时视觉验收需用户启动应用后确认。

## Out of Scope

- 不新增颜色格式（如 Lab、OKLCH）或新的配色方案算法。
- 不支持 `hsv()`/`hwb()`/`cmyk()` 函数式写法的粘贴识别。
- 不删除或合并任何现有功能区块；调色板集合与配色方案集合保持不变。
- 不做折叠状态或其他工具偏好的持久化存储。
- 不引入取色快捷键、屏幕取色器等系统级能力。
- 不改动工具 id、路由、IPC 或标签页生命周期契约。

## Further Notes

- 本 spec 源自一次 grilling 会话，用户已确认：主任务是挑色/配色（非格式转换），"用户不太会使用"的具体表现为信息过载与输入入口不明确，优化边界为信息架构重组 + 智能粘贴，不精简功能。
- 领域术语已记录在 CONTEXT.md 的"颜色工具"一节：取色与配色工具、智能粘贴、更多格式。
- 原诊断：乱的根因是工具核心身份（取色与配色）与界面形态（转换器）不匹配，重排主次关系是修复方向，而非增加说明文案。
