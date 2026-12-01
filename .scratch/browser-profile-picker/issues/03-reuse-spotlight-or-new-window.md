# 复用 Spotlight 窗口还是新建 picker 窗口

Type: grilling
Status: resolved
Blocked by: 无

## Question

形态定了之后，实现放在哪：复用 `spotlight.html` 的「浏览器身份模式」，还是新建 `picker.html` + 独立窗口 label。

## Answer

**不再适用。** [原生跳转列表能否承载身份列表](06-jump-list-feasibility.md) 的结论是身份列表由 Explorer 在任务栏图标的右键菜单里渲染，LazyCat 侧不画界面，因此既不需要复用 Spotlight 窗口，也不需要新建 picker 窗口；键盘导航、失焦关闭、多屏定位、`force_foreground` 这套本来要重做的逻辑全部消失。

作为一个明确的取舍记录下来（将来若因「快照陈旧 / 冷启动」重开自绘面板，从这里接手）：复用 Spotlight 能省掉全部窗口逻辑但要改 `EVENT_SPOTLIGHT_RESET` 的语义并让「模式」不污染常规搜索；新建窗口形态自由但要多养一个 webview。

跳转列表方案自身的替代代价已记在 map 的 Out of scope 与 Not yet specified 里。
