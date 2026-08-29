use std::{cell::RefCell, rc::Rc};

use anyhow::{Context, Result};
use slint::{ComponentFactory, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{
    Base64Direction, Base64Result, Base64Tool, Base64Variant, CronTool, EnvironmentTool,
    FormTool, HeaderFormTool, HistoryTool, ListTool, MainWindow, MarkdownTool, PageSlot,
    PageState, SnippetListTool, TabInfo, TaskListTool, TextDiffTool, TextTool, ToolInfo,
};

struct ToolView {
    #[cfg_attr(not(test), allow(dead_code))]
    identity: Rc<()>,
    factory: ComponentFactory,
    focus_probe: Box<dyn Fn()>,
    set_probe: Box<dyn Fn()>,
    probe_matches: Box<dyn Fn() -> bool>,
}

macro_rules! tool_builder {
    ($function:ident, $component:ty, $draft:literal) => {
        tool_builder!($function, $component, $draft, |_| {});
    };
    // 第 4 参为页面创建后的逐实例 setup 钩子（B 试点新增）：真实工具页需要在
    // factory 创建组件时附加 compute/copy 等回调；Slint 的 global 是每组件实例
    // 一份，MainWindow 级别的回调实现覆盖不到 ComponentContainer 内的页面。
    ($function:ident, $component:ty, $draft:literal, $setup:expr) => {
        fn $function() -> Result<ToolView> {
            let current = Rc::new(RefCell::new(None));
            let factory_current = current.clone();
            let focus_current = current.clone();
            let probe_current = current.clone();
            let verify_current = current.clone();
            Ok(ToolView {
                identity: Rc::new(()),
                factory: ComponentFactory::new(move |_| {
                    let view = <$component>::new().ok()?;
                    ($setup)(&view);
                    *factory_current.borrow_mut() = Some(view.as_weak());
                    Some(view)
                }),
                focus_probe: Box::new(move || {
                    if let Some(view) = focus_current
                        .borrow()
                        .as_ref()
                        .and_then(slint::Weak::upgrade)
                    {
                        let page = view.global::<PageState>();
                        page.set_focus_request(page.get_focus_request() + 1);
                    }
                }),
                set_probe: Box::new(move || {
                    if let Some(view) = probe_current
                        .borrow()
                        .as_ref()
                        .and_then(slint::Weak::upgrade)
                    {
                        let page = view.global::<PageState>();
                        page.set_draft("probe draft".into());
                        page.set_selection_index(2);
                        page.set_outer_scroll_y(120.0);
                        page.set_inner_scroll_y(60.0);
                    }
                }),
                probe_matches: Box::new(move || {
                    let Some(view) = verify_current
                        .borrow()
                        .as_ref()
                        .and_then(slint::Weak::upgrade)
                    else {
                        return false;
                    };
                    let page = view.global::<PageState>();
                    page.get_draft() == "probe draft"
                        && page.get_selection_index() == 2
                        && page.get_outer_scroll_y() == 120.0
                        && page.get_inner_scroll_y() == 60.0
                }),
            })
        }
    };
}

tool_builder!(
    build_json,
    TextTool,
    "Edit this long text, select a range, and scroll both regions."
);
tool_builder!(build_request, FormTool, "localhost");
tool_builder!(build_logs, ListTool, "Filter rows");
tool_builder!(build_diff, TextDiffTool, "Left and right text draft");
tool_builder!(build_cron, CronTool, "0 0 * * *");
tool_builder!(build_tasks, TaskListTool, "Filter tasks");
// B 试点：真实 Base64 页面。compute 把 UI 回调映射到 crate::base64 纯函数，
// copy 用 arboard 写系统剪贴板；两者都必须逐实例附加（见宏说明）。
// UI 回调 → 纯函数的协议映射。单独成函数以便单元测试钉住 enum 协议语义。
fn base64_compute(
    input: SharedString,
    direction: Base64Direction,
    url_safe: bool,
    manual_choice: Base64Variant,
) -> Base64Result {
    let direction = if direction == Base64Direction::Decode {
        crate::base64::Direction::Decode
    } else {
        crate::base64::Direction::Encode
    };
    let manual_choice = match manual_choice {
        Base64Variant::Standard => Some(crate::base64::ResolvedKind::Standard),
        Base64Variant::UrlSafe => Some(crate::base64::ResolvedKind::UrlSafe),
        Base64Variant::None => None,
    };
    let outcome = crate::base64::run(&input, direction, url_safe, manual_choice);
    Base64Result {
        output: outcome.output.into(),
        error: outcome.error.unwrap_or_default().into(),
        resolved_kind: match outcome.resolved_kind {
            Some(crate::base64::ResolvedKind::Standard) => Base64Variant::Standard,
            Some(crate::base64::ResolvedKind::UrlSafe) => Base64Variant::UrlSafe,
            None => Base64Variant::None,
        },
    }
}

tool_builder!(
    build_base64,
    Base64Tool,
    "SGVsbG8gTGF6eUNhdA==",
    |view: &Base64Tool| {
        view.on_compute(base64_compute);
        view.on_copy_output(|text| match copy_text_to_clipboard(&text) {
            Ok(()) => "已复制到剪贴板".into(),
            Err(error) => format!("复制失败: {error}").into(),
        });
    }
);
tool_builder!(build_headers, HeaderFormTool, "Accept: application/json");
tool_builder!(build_snippets, SnippetListTool, "Filter snippets");
tool_builder!(build_markdown, MarkdownTool, "# Prototype note");
tool_builder!(build_environment, EnvironmentTool, "development");
tool_builder!(build_history, HistoryTool, "Filter history");

struct ToolDefinition {
    title: &'static str,
    kind: &'static str,
    build: fn() -> Result<ToolView>,
}

const TOOL_DEFINITIONS: [ToolDefinition; 12] = [
    ToolDefinition {
        title: "JSON workbench",
        kind: "text",
        build: build_json,
    },
    ToolDefinition {
        title: "Request form",
        kind: "form",
        build: build_request,
    },
    ToolDefinition {
        title: "Log viewer",
        kind: "list",
        build: build_logs,
    },
    ToolDefinition {
        title: "Text diff",
        kind: "text",
        build: build_diff,
    },
    ToolDefinition {
        title: "Cron builder",
        kind: "form",
        build: build_cron,
    },
    ToolDefinition {
        title: "Task list",
        kind: "list",
        build: build_tasks,
    },
    ToolDefinition {
        title: "Base64 tool",
        kind: "base64",
        build: build_base64,
    },
    ToolDefinition {
        title: "HTTP headers",
        kind: "form",
        build: build_headers,
    },
    ToolDefinition {
        title: "Snippet browser",
        kind: "list",
        build: build_snippets,
    },
    ToolDefinition {
        title: "Markdown notes",
        kind: "text",
        build: build_markdown,
    },
    ToolDefinition {
        title: "Environment form",
        kind: "form",
        build: build_environment,
    },
    ToolDefinition {
        title: "History list",
        kind: "list",
        build: build_history,
    },
];

const TAB_SLOTS: usize = TOOL_DEFINITIONS.len();

const INITIAL_OPEN_TOOLS: usize = 3;

fn empty_page_slot() -> PageSlot {
    PageSlot {
        factory: ComponentFactory::default(),
    }
}

enum SlotChange {
    Assign { slot: usize, factory: ComponentFactory },
    Clear { slot: usize },
}

struct ToolSession {
    tool_index: usize,
    title: SharedString,
    slot: usize,
    view: ToolView,
}

struct WorkspaceState {
    sessions: Vec<ToolSession>,
    active: Option<usize>,
}

impl WorkspaceState {
    fn new() -> Self {
        Self {
            sessions: Vec::new(),
            active: None,
        }
    }

    fn free_slot(&self) -> Option<usize> {
        (0..TAB_SLOTS).find(|slot| self.sessions.iter().all(|session| session.slot != *slot))
    }

    fn open(&mut self, tool_index: usize) -> Result<Option<SlotChange>> {
        if let Some(index) = self
            .sessions
            .iter()
            .position(|session| session.tool_index == tool_index)
        {
            if self.active != Some(index) {
                self.active = Some(index);
            }
            return Ok(None);
        }

        let slot = self
            .free_slot()
            .context("prototype tab pool exhausted")?;
        let definition = TOOL_DEFINITIONS
            .get(tool_index)
            .context("tool index outside prototype catalog")?;
        let view = (definition.build)()?;
        let factory = view.factory.clone();
        self.sessions.push(ToolSession {
            tool_index,
            title: definition.title.into(),
            slot,
            view,
        });
        self.active = Some(self.sessions.len() - 1);
        Ok(Some(SlotChange::Assign { slot, factory }))
    }

    fn select(&mut self, index: usize) {
        if index < self.sessions.len() && self.active != Some(index) {
            self.active = Some(index);
        }
    }

    fn close(&mut self, index: usize) -> Option<SlotChange> {
        if index >= self.sessions.len() {
            return None;
        }

        let old_active = self.active;
        let removed = self.sessions.remove(index);
        self.active = match self.sessions.len() {
            0 => None,
            len if old_active == Some(index) => Some(index.min(len - 1)),
            _ if old_active.is_some_and(|active| active > index) => {
                old_active.map(|active| active - 1)
            }
            _ => old_active,
        };
        Some(SlotChange::Clear {
            slot: removed.slot,
        })
    }
}

pub struct Workspace;

impl Workspace {
    pub fn attach(window: &MainWindow) -> Result<()> {
        let state = Rc::new(RefCell::new(WorkspaceState::new()));
        let slots = Rc::new(VecModel::from(
            (0..TAB_SLOTS).map(|_| empty_page_slot()).collect::<Vec<_>>(),
        ));
        window.set_slots(ModelRc::from(slots.clone()));
        set_tool_catalog(window);

        {
            let state = state.clone();
            let slots = slots.clone();
            let window = window.as_weak();
            window
                .upgrade()
                .context("main window disappeared before callback setup")?
                .on_open_tool(move |index| {
                    let Some(window) = window.upgrade() else {
                        return;
                    };
                    window.invoke_blur_active();
                    let change = match state.borrow_mut().open(index.max(0) as usize) {
                        Err(error) => {
                            window.set_status(format!("Open failed: {error:#}").into());
                            return;
                        }
                        Ok(change) => change,
                    };
                    if let Some(change) = change {
                        apply_slot_change(&slots, change);
                    }
                    sync_window(&window, &state.borrow());
                });
        }

        {
            let state = state.clone();
            window.on_focus_active_probe(move || {
                let state = state.borrow();
                if let Some(active) = state.active {
                    (state.sessions[active].view.focus_probe)();
                }
            });
        }

        {
            let state = state.clone();
            window.on_set_active_probe(move || {
                let state = state.borrow();
                if let Some(active) = state.active {
                    (state.sessions[active].view.set_probe)();
                }
            });
        }

        {
            let state = state.clone();
            window.on_active_probe_matches(move || {
                let state = state.borrow();
                state
                    .active
                    .is_some_and(|active| (state.sessions[active].view.probe_matches)())
            });
        }

        {
            let state = state.clone();
            let window = window.as_weak();
            window
                .upgrade()
                .context("main window disappeared before callback setup")?
                .on_select_tab(move |index| {
                    let Some(window) = window.upgrade() else {
                        return;
                    };
                    window.invoke_blur_active();
                    state.borrow_mut().select(index.max(0) as usize);
                    sync_window(&window, &state.borrow());
                });
        }

        {
            let state = state.clone();
            let slots = slots.clone();
            let window = window.as_weak();
            window
                .upgrade()
                .context("main window disappeared before callback setup")?
                .on_close_tab(move |index| {
                    let Some(window) = window.upgrade() else {
                        return;
                    };
                    window.invoke_blur_active();
                    let change = state.borrow_mut().close(index.max(0) as usize);
                    if let Some(change) = change {
                        apply_slot_change(&slots, change);
                    }
                    sync_window(&window, &state.borrow());
                });
        }

        for tool_index in 0..INITIAL_OPEN_TOOLS {
            let change = state.borrow_mut().open(tool_index)?;
            if let Some(change) = change {
                apply_slot_change(&slots, change);
            }
        }
        sync_window(window, &state.borrow());
        Ok(())
    }
}

fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text.to_owned()))
        .map_err(|error| error.to_string())
}

fn apply_slot_change(slots: &VecModel<PageSlot>, change: SlotChange) {
    match change {
        SlotChange::Assign { slot, factory } => slots.set_row_data(slot, PageSlot { factory }),
        SlotChange::Clear { slot } => slots.set_row_data(slot, empty_page_slot()),
    }
}

fn set_tool_catalog(window: &MainWindow) {
    let tools = TOOL_DEFINITIONS
        .iter()
        .enumerate()
        .map(|(index, definition)| ToolInfo {
            index: index as i32,
            title: definition.title.into(),
            kind: definition.kind.into(),
        })
        .collect::<Vec<_>>();
    window.set_tools(ModelRc::new(VecModel::from(tools)));
}

fn sync_window(window: &MainWindow, state: &WorkspaceState) {
    let tabs = state
        .sessions
        .iter()
        .enumerate()
        .map(|(index, session)| TabInfo {
            index: index as i32,
            title: session.title.clone(),
            active: state.active == Some(index),
        })
        .collect::<Vec<_>>();
    window.set_tabs(ModelRc::new(VecModel::from(tabs)));
    window.set_active_slot(
        state
            .active
            .map_or(-1, |index| state.sessions[index].slot as i32),
    );
    if state.active.is_some() {
        window.set_status(
            "Switch tabs to verify draft, selection, both scroll positions, and local context."
                .into(),
        );
    } else {
        window.set_status("Open a tool from the left sidebar.".into());
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{TOOL_DEFINITIONS, WorkspaceState, base64_compute, sync_window};
    use crate::{Base64Direction, Base64Variant, MainWindow};

    #[test]
    fn base64_compute_maps_ui_protocol_to_outcome() {
        // 编码：变体是参数，不同步开关。
        let result = base64_compute(
            "hello".into(),
            Base64Direction::Encode,
            false,
            Base64Variant::UrlSafe,
        );
        assert_eq!(result.output, "aGVsbG8=");
        assert_eq!(result.resolved_kind, Base64Variant::None);

        // 解码：判型 Standard 优先于当前开关，并要求同步。
        let result = base64_compute(
            "Zg==".into(),
            Base64Direction::Decode,
            true,
            Base64Variant::UrlSafe,
        );
        assert_eq!(result.output, "f");
        assert_eq!(result.resolved_kind, Base64Variant::Standard);

        // 解码非法输入：错误文案与主仓后端同构，输出清空。
        let result = base64_compute(
            "hello".into(),
            Base64Direction::Decode,
            false,
            Base64Variant::None,
        );
        assert_eq!(result.output, "");
        assert!(result.error.starts_with("base64 decode failed: "));
    }

    #[test]
    fn workspace_keeps_pages_alive_until_close() {
        let window = MainWindow::new().unwrap();
        let mut state = WorkspaceState::new();
        for index in 0..TOOL_DEFINITIONS.len() {
            state.open(index).unwrap();
            sync_window(&window, &state);
        }
        assert_eq!(state.sessions.len(), TOOL_DEFINITIONS.len());

        let mut slots = state
            .sessions
            .iter()
            .map(|session| session.slot)
            .collect::<Vec<_>>();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), TOOL_DEFINITIONS.len());

        let first_identity = state.sessions[0].view.identity.clone();
        state.select(1);
        sync_window(&window, &state);
        state.select(0);
        sync_window(&window, &state);
        assert!(Rc::ptr_eq(&first_identity, &state.sessions[0].view.identity));

        state.open(0).unwrap();
        assert_eq!(state.sessions.len(), TOOL_DEFINITIONS.len());
        assert_eq!(state.active, Some(0));
        assert!(Rc::ptr_eq(&first_identity, &state.sessions[0].view.identity));

        let _ = state.close(0);
        assert_eq!(state.sessions.len(), TOOL_DEFINITIONS.len() - 1);
        assert_eq!(state.active, Some(0));

        state.open(0).unwrap();
        assert_eq!(state.sessions.len(), TOOL_DEFINITIONS.len());
        let reopened = state
            .sessions
            .iter()
            .find(|session| session.tool_index == 0)
            .unwrap();
        assert!(!Rc::ptr_eq(
            &first_identity,
            &reopened.view.identity
        ));
        assert_eq!(reopened.slot, 0);
    }
}
