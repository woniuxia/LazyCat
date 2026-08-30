use std::{
    cell::RefCell,
    collections::HashSet,
    rc::Rc,
    time::Duration,
};

use anyhow::{Context, Result};
use slint::{ComponentFactory, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{
    Base64Direction, Base64Result, Base64Tool, Base64Variant, CronTool, EnvironmentTool, EventParts,
    FormTool, HeaderFormTool, HistoryTool, ListTool, MainWindow, MarkdownTool, PageSlot, PageState,
    SnippetListTool, TabInfo, TextDiffTool, TextTool, TodoItemData, TodoPriority as UiPriority,
    TodoStatus as UiStatus, TodoTool, ToolInfo,
};
use crate::todo_model::{
    due_presets, is_overdue, now_local, now_local_text, parse_event_text, presets_from_flags,
    presets_summary, recent_week_start_text, group_todo_items, NewItem, ReminderPreset,
    TodoPriority as ModelPriority, TodoStatus as ModelStatus, TodoItem, UpdateDraft,
};
use crate::todo_store::{todo_db_path, TodoStore};

struct ToolView {
    #[cfg_attr(not(test), allow(dead_code))]
    identity: Rc<()>,
    factory: ComponentFactory,
    focus_probe: Box<dyn Fn()>,
    set_probe: Box<dyn Fn()>,
    probe_matches: Box<dyn Fn() -> bool>,
    // 冒烟专用桥：create 走页面真实 UI 回调路径写数据，matches 扫描页面三个
    // 分段模型。默认 no-op，仅 TodoTool 提供实现（见宏第 5 参）。
    smoke_create: Box<dyn Fn(&str) -> String>,
    smoke_matches: Box<dyn Fn(&str) -> bool>,
}

macro_rules! tool_builder {
    ($function:ident, $component:ty, $draft:literal) => {
        tool_builder!($function, $component, $draft, |_| {});
    };
    // 第 4 参为页面创建后的逐实例 setup 钩子（B 试点新增）：真实工具页需要在
    // factory 创建组件时附加 compute/copy 等回调；Slint 的 global 是每组件实例
    // 一份，MainWindow 级别的回调实现覆盖不到 ComponentContainer 内的页面。
    ($function:ident, $component:ty, $draft:literal, $setup:expr) => {
        tool_builder!($function, $component, $draft, $setup, |_: &std::rc::Rc<
            std::cell::RefCell<Option<slint::Weak<$component>>>,
        >| {
            (
                Box::new(|_: &str| String::new()) as Box<dyn Fn(&str) -> String>,
                Box::new(|_: &str| false) as Box<dyn Fn(&str) -> bool>,
            )
        });
    };
    // 第 5 参为冒烟钩子工厂（C 试点新增）：给定页面 Weak 的共享槽，产出
    // (create 文本回调, 标题匹配探针)。工厂在每次页面创建时求值一次，
    // Weak 槽由 factory 填充，供 MainWindow 冒烟回调驱动活动页面。
    ($function:ident, $component:ty, $draft:literal, $setup:expr, $smoke:expr $(,)?) => {
        fn $function() -> Result<ToolView> {
            let current = Rc::new(RefCell::new(None));
            let factory_current = current.clone();
            let focus_current = current.clone();
            let probe_current = current.clone();
            let verify_current = current.clone();
            let smoke_cell: Rc<RefCell<Option<slint::Weak<$component>>>> =
                Rc::new(RefCell::new(None));
            let smoke_cell_for_factory = smoke_cell.clone();
            let (smoke_create, smoke_matches) = ($smoke)(&smoke_cell);
            Ok(ToolView {
                identity: Rc::new(()),
                factory: ComponentFactory::new(move |_| {
                    let view = <$component>::new().ok()?;
                    ($setup)(&view);
                    *smoke_cell_for_factory.borrow_mut() = Some(view.as_weak());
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
                smoke_create,
                smoke_matches,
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
// 第 6 项由 C 试点替换为真实 Todo 页面（原合成 build_tasks/TaskListTool 已移除；
// ListTool 基类保留给 Log viewer / Snippet browser / History list）。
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

// C 试点：真实 Todo 页面。数据事实源是原型私有 SQLite（状态不在组件实例，
// 关标签销毁组件不丢数据），CRUD 回调经 setup 钩子逐实例附加；页面挂
// single_shot 重排式扫描（页面销毁后 upgrade 失败、扫描链自然终止），
// 到期提醒写入页面横幅属性，会话内以 (item_id, preset) 去重。
fn todo_setup(view: &TodoTool) {
    let store: Rc<RefCell<Option<TodoStore>>> = Rc::new(RefCell::new(None));
    let db_error = Rc::new(match TodoStore::open(&todo_db_path()) {
        Ok(opened) => {
            *store.borrow_mut() = Some(opened);
            String::new()
        }
        Err(error) => error,
    });
    view.set_load_error(if db_error.is_empty() {
        "".into()
    } else {
        format!("数据库不可用: {db_error}").into()
    });

    // 会话内提醒去重表：key 含 event_at，修改事件时间或预设后新 key 自动
    // 重新可触发（对齐主仓"修改时清理旧的已通知状态"），保存路径无需反向
    // 清理；页面销毁随扫描链一并丢弃。
    let notified: Rc<RefCell<HashSet<(i64, ReminderPreset, String)>>> =
        Rc::new(RefCell::new(HashSet::new()));

    {
        let store = store.clone();
        let db_error = db_error.clone();
        let page = view.as_weak();
        view.on_create_item(
            move |title, priority_index, event_text, on_time, five_m, ten_m, thirty_m, one_h, one_d, two_d| -> SharedString {
                let title = title.trim();
                if title.is_empty() {
                    return "标题不能为空".into();
                }
                let event_at = match parse_event_text(&event_text) {
                    Ok(value) => value,
                    Err(error) => return error.into(),
                };
                let reminder_presets = presets_from_flags(
                    on_time, five_m, ten_m, thirty_m, one_h, one_d, two_d,
                );
                let store_guard = store.borrow();
                let Some(store) = store_guard.as_ref() else {
                    return db_error.as_str().into();
                };
                let outcome = store.insert(NewItem {
                    title: title.to_owned(),
                    priority: priority_from_index(priority_index),
                    event_at,
                    reminder_presets,
                });
                let error = match outcome {
                    Ok(_) => String::new(),
                    Err(error) => format!("保存失败: {error}"),
                };
                if error.is_empty() {
                    refresh_todo_page_or_flag(&page, store);
                }
                error.into()
            },
        );
    }

    {
        let store = store.clone();
        let db_error = db_error.clone();
        let page = view.as_weak();
        view.on_save_item(
            move |id, status_index, priority_index, title, event_text, on_time, five_m, ten_m, thirty_m, one_h, one_d, two_d| -> SharedString {
                let title = title.trim();
                if title.is_empty() {
                    return "标题不能为空".into();
                }
                let event_at = match parse_event_text(&event_text) {
                    Ok(value) => value,
                    Err(error) => return error.into(),
                };
                let reminder_presets = presets_from_flags(
                    on_time, five_m, ten_m, thirty_m, one_h, one_d, two_d,
                );
                let store_guard = store.borrow();
                let Some(store) = store_guard.as_ref() else {
                    return db_error.as_str().into();
                };
                let error = match store.update(UpdateDraft {
                    id: id as i64,
                    title: title.to_owned(),
                    status: status_from_index(status_index),
                    priority: priority_from_index(priority_index),
                    event_at,
                    reminder_presets,
                }) {
                    Ok(_) => String::new(),
                    Err(error) => error,
                };
                if error.is_empty() {
                    refresh_todo_page_or_flag(&page, store);
                }
                error.into()
            },
        );
    }

    {
        let store = store.clone();
        let db_error = db_error.clone();
        let page = view.as_weak();
        view.on_delete_item(move |id| -> SharedString {
            let store_guard = store.borrow();
            let Some(store) = store_guard.as_ref() else {
                return db_error.as_str().into();
            };
            match store.delete(id as i64) {
                Ok(true) => {
                    refresh_todo_page_or_flag(&page, store);
                    "".into()
                }
                Ok(false) => "事项已不存在".into(),
                Err(error) => error.into(),
            }
        });
    }

    {
        let store = store.clone();
        let db_error = db_error.clone();
        let page = view.as_weak();
        view.on_complete_item(move |id| -> SharedString {
            let store_guard = store.borrow();
            let Some(store) = store_guard.as_ref() else {
                return db_error.as_str().into();
            };
            match store.set_status(id as i64, ModelStatus::Completed) {
                Ok(_) => {
                    refresh_todo_page_or_flag(&page, store);
                    "".into()
                }
                Err(error) => error.into(),
            }
        });
    }

    // D 阶段（UI 优化）：时间选择面板支撑回调。now-text 供面板回退初始值与
    // “今天/明天/+1h”快捷预设；event-parts 把表单现有文本解析为面板初始选择；
    // validate-event 复用同一解析纯函数做输入即校验（错误文案为空 = 合法）。
    view.on_now_text(|| now_local_text().into());
    view.on_validate_event(|text| {
        crate::todo_model::parse_event_text(&text)
            .err()
            .unwrap_or_default()
            .into()
    });
    view.on_event_parts(|text| match crate::todo_model::event_parts(&text) {
        Some((year, month, day, hour, minute)) => EventParts {
            ok: true,
            year,
            month: month as i32,
            day: day as i32,
            hour: hour as i32,
            minute: minute as i32,
        },
        None => EventParts {
            ok: false,
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
        },
    });

    {
        let store_guard = store.borrow();
        if let Some(store) = store_guard.as_ref() {
            refresh_todo_page_or_flag(&view.as_weak(), store);
        }
    }

    schedule_todo_scan(view.as_weak(), store, notified);
}

/// 列表刷新失败时降级为页面可见的 load-error（写库已成功，成功语义不变，
/// 但陈旧列表必须留下可见诊断，不允许只写 stderr）。
fn refresh_todo_page_or_flag(page: &slint::Weak<TodoTool>, store: &TodoStore) {
    if let Err(error) = refresh_todo_page(page, store) {
        eprintln!("todo: 刷新列表失败: {error}");
        if let Some(page) = page.upgrade() {
            page.set_load_error(format!("列表刷新失败: {error}").into());
        }
    }
}

/// 每次变更后从 DB 重建页面三个分段模型（唯一事实源是 DB，不是组件状态）。
fn refresh_todo_page(page: &slint::Weak<TodoTool>, store: &TodoStore) -> Result<(), String> {
    let items = store.list_all()?;
    let today = chrono::Local::now().date_naive();
    let recent_week_start = recent_week_start_text(today);
    let buckets = group_todo_items(items, &recent_week_start);
    let now_text = now_local_text();
    let Some(page) = page.upgrade() else {
        return Err("todo 页面已销毁".to_string());
    };
    page.set_active_items(ModelRc::new(VecModel::from(
        buckets
            .active
            .into_iter()
            .map(|item| ui_item(item, &now_text))
            .collect::<Vec<_>>(),
    )));
    page.set_recent_done_items(ModelRc::new(VecModel::from(
        buckets
            .recent_week
            .into_iter()
            .map(|item| ui_item(item, &now_text))
            .collect::<Vec<_>>(),
    )));
    page.set_older_done_items(ModelRc::new(VecModel::from(
        buckets
            .older_done
            .into_iter()
            .map(|item| ui_item(item, &now_text))
            .collect::<Vec<_>>(),
    )));
    Ok(())
}

fn ui_item(item: TodoItem, now_text: &str) -> TodoItemData {
    let overdue = is_overdue(item.status, item.event_at.as_deref(), now_text);
    let has = |preset: ReminderPreset| item.reminder_presets.contains(&preset);
    TodoItemData {
        id: item.id as i32,
        title: item.title.into(),
        status: match item.status {
            ModelStatus::Pending => UiStatus::Pending,
            ModelStatus::InProgress => UiStatus::InProgress,
            ModelStatus::Completed => UiStatus::Completed,
        },
        priority: match item.priority {
            ModelPriority::P0 => UiPriority::P0,
            ModelPriority::P1 => UiPriority::P1,
            ModelPriority::P2 => UiPriority::P2,
            ModelPriority::P3 => UiPriority::P3,
        },
        event_at: item.event_at.unwrap_or_default().into(),
        is_overdue: overdue,
        completed_at: item.completed_at.unwrap_or_default().into(),
        reminders: presets_summary(&item.reminder_presets).into(),
        rem_on_time: has(ReminderPreset::OnTime),
        rem_five: has(ReminderPreset::FiveMinutes),
        rem_ten: has(ReminderPreset::TenMinutes),
        rem_thirty: has(ReminderPreset::ThirtyMinutes),
        rem_one_h: has(ReminderPreset::OneHour),
        rem_one_d: has(ReminderPreset::OneDay),
        rem_two_d: has(ReminderPreset::TwoDays),
    }
}

fn status_from_index(index: i32) -> ModelStatus {
    match index {
        1 => ModelStatus::InProgress,
        2 => ModelStatus::Completed,
        _ => ModelStatus::Pending,
    }
}

fn priority_from_index(index: i32) -> ModelPriority {
    match index {
        0 => ModelPriority::P0,
        1 => ModelPriority::P1,
        3 => ModelPriority::P3,
        _ => ModelPriority::P2,
    }
}

fn schedule_todo_scan(
    page: slint::Weak<TodoTool>,
    store: Rc<RefCell<Option<TodoStore>>>,
    notified: Rc<RefCell<HashSet<(i64, ReminderPreset, String)>>>,
) {
    // 页面销毁后 upgrade 失败 → 不再重排，扫描链终止。
    slint::Timer::single_shot(Duration::from_secs(5), move || {
        let Some(page) = page.upgrade() else {
            return;
        };
        let store_guard = store.borrow();
        if let Some(store) = store_guard.as_ref() {
            collect_due_reminders(&page, store, &notified);
        }
        drop(store_guard);
        schedule_todo_scan(page.as_weak(), store, notified);
    });
}

fn collect_due_reminders(
    page: &TodoTool,
    store: &TodoStore,
    notified: &RefCell<HashSet<(i64, ReminderPreset, String)>>,
) {
    let items = match store.list_all() {
        Ok(items) => items,
        Err(error) => {
            eprintln!("todo: 提醒扫描读取失败: {error}");
            return;
        }
    };
    let now = now_local();
    let mut due_texts: Vec<String> = Vec::new();
    let mut newly_notified: Vec<(i64, ReminderPreset, String)> = Vec::new();
    {
        let notified = notified.borrow();
        for item in &items {
            if item.status == ModelStatus::Completed {
                continue;
            }
            let Some(event_at) = item.event_at.as_deref() else {
                continue;
            };
            for preset in due_presets(
                item.event_at.as_deref(),
                &item.reminder_presets,
                &notified,
                item.id,
                now,
            ) {
                newly_notified.push((item.id, preset, event_at.to_string()));
                due_texts.push(format!("「{}」{}", item.title, preset.label()));
            }
        }
    }
    if due_texts.is_empty() {
        return;
    }
    notified.borrow_mut().extend(newly_notified);
    let existing = page.get_reminder_banner().to_string();
    let combined = if existing.is_empty() {
        due_texts.join("；")
    } else {
        format!("{existing}；{}", due_texts.join("；"))
    };
    page.set_reminder_banner(combined.into());
}

/// 冒烟钩子工厂：create 走页面真实 create-item 回调（P1、无日程、无提醒），
/// matches 扫描页面三个分段模型按标题精确匹配。
fn todo_smoke_hooks(
    cell: &Rc<RefCell<Option<slint::Weak<TodoTool>>>>,
) -> (Box<dyn Fn(&str) -> String>, Box<dyn Fn(&str) -> bool>) {
    let create_cell = cell.clone();
    let matches_cell = cell.clone();
    let create = Box::new(move |title: &str| {
        let handle = create_cell.borrow().as_ref().and_then(slint::Weak::upgrade);
        let Some(page) = handle else {
            if create_cell.borrow().is_none() {
                return "smoke: todo 页面槽位未填充（factory 未运行或组件创建失败）".to_string();
            }
            return "smoke: todo 页面已销毁".to_string();
        };
        page.invoke_create_item(
            title.into(),
            1,
            "".into(),
            false, false, false, false, false, false, false,
        )
        .to_string()
    });
    let matches = Box::new(move |title: &str| {
        let Some(page) = matches_cell.borrow().as_ref().and_then(slint::Weak::upgrade) else {
            return false;
        };
        [
            page.get_active_items(),
            page.get_recent_done_items(),
            page.get_older_done_items(),
        ]
        .iter()
        .any(|model| {
            (0..model.row_count())
                .any(|index| model.row_data(index).is_some_and(|row| row.title.as_str() == title))
        })
    });
    (create, matches)
}

tool_builder!(
    build_todo,
    TodoTool,
    "todo draft",
    todo_setup,
    |cell: &std::rc::Rc<std::cell::RefCell<Option<slint::Weak<TodoTool>>>>| todo_smoke_hooks(cell),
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
        title: "Todo 清单",
        kind: "todo",
        build: build_todo,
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
            window.on_active_page_smoke_create(move |title: SharedString| {
                let state = state.borrow();
                state
                    .active
                    .map(|active| (state.sessions[active].view.smoke_create)(&title))
                    .unwrap_or_else(|| "没有活动页面".to_string())
                    .into()
            });
        }

        {
            let state = state.clone();
            window.on_active_page_smoke_matches(move |title: SharedString| {
                let state = state.borrow();
                state
                    .active
                    .is_some_and(|active| (state.sessions[active].view.smoke_matches)(&title))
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
    use std::sync::mpsc;
    use std::sync::OnceLock;

    // winit 事件循环只能在单个线程上初始化一次：所有创建 MainWindow/组件的
    // 测试统一投递到这条常驻 GUI 线程串行执行。
    static GUI_JOB_SENDER: OnceLock<mpsc::Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();

    fn run_on_gui_thread(job: impl FnOnce() + Send + 'static) {
        let sender = GUI_JOB_SENDER.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
            std::thread::spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
            tx
        });
        let (done_tx, done_rx) = mpsc::channel::<()>();
        sender
            .send(Box::new(move || {
                job();
                let _ = done_tx.send(());
            }))
            .expect("GUI test thread alive");
        done_rx.recv().expect("GUI test job completed");
    }

    use super::{
        collect_due_reminders, priority_from_index, status_from_index, sync_window, todo_db_path,
        todo_setup, ui_item, TodoStore, TOOL_DEFINITIONS, WorkspaceState, base64_compute,
    };
    use crate::todo_model::{ReminderPreset, TodoItem};
    use crate::{
        Base64Direction, Base64Variant, MainWindow, TodoPriority as UiPriority, TodoTool,
        TodoStatus as UiStatus,
    };
    use std::cell::RefCell;
    use std::collections::HashSet;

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
        run_on_gui_thread(move || workspace_keeps_pages_alive_body());
    }

    fn workspace_keeps_pages_alive_body() {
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

    // C 试点：UI 下拉框索引 → 模型枚举的协议钉子。调整 .slint 里
    // ComboBox 选项顺序时必须同步（.slint 侧 TodoFormat.status-index /
    // priority-index 负责行数据 → 索引，此处负责索引 → 模型）。
    #[test]
    fn todo_index_mappings_pin_ui_protocol() {
        use crate::todo_model::TodoStatus as ModelStatus;
        use crate::todo_model::TodoPriority as ModelPriority;

        assert_eq!(status_from_index(0), ModelStatus::Pending);
        assert_eq!(status_from_index(1), ModelStatus::InProgress);
        assert_eq!(status_from_index(2), ModelStatus::Completed);
        assert_eq!(status_from_index(9), ModelStatus::Pending, "越界回退待办");

        assert_eq!(priority_from_index(0), ModelPriority::P0);
        assert_eq!(priority_from_index(1), ModelPriority::P1);
        assert_eq!(priority_from_index(2), ModelPriority::P2);
        assert_eq!(priority_from_index(3), ModelPriority::P3);
        assert_eq!(priority_from_index(9), ModelPriority::P2, "越界回退 P2");
    }

    #[test]
    fn ui_item_maps_model_fields_to_page_protocol() {
        let item = TodoItem {
            id: 3,
            title: "任务".to_string(),
            status: crate::todo_model::TodoStatus::Pending,
            priority: crate::todo_model::TodoPriority::P1,
            event_at: Some("2026-03-08 09:00".to_string()),
            completed_at: None,
            reminder_presets: vec![ReminderPreset::OnTime, ReminderPreset::FiveMinutes],
            created_at: "2026-03-07 09:00".to_string(),
            updated_at: "2026-03-07 09:00".to_string(),
        };
        let data = ui_item(item, "2026-03-08 10:00");
        assert_eq!(data.id, 3);
        assert_eq!(data.status, UiStatus::Pending);
        assert_eq!(data.priority, UiPriority::P1);
        assert_eq!(data.event_at.as_str(), "2026-03-08 09:00");
        assert!(data.is_overdue);
        assert_eq!(data.completed_at.as_str(), "");
        assert_eq!(data.reminders.as_str(), "准点、5m");

        let done = TodoItem {
            id: 4,
            title: "已办".to_string(),
            status: crate::todo_model::TodoStatus::Completed,
            priority: crate::todo_model::TodoPriority::P2,
            event_at: Some("2026-03-01 09:00".to_string()),
            completed_at: Some("2026-03-02 18:00".to_string()),
            reminder_presets: vec![],
            created_at: "2026-03-01 09:00".to_string(),
            updated_at: "2026-03-02 18:00".to_string(),
        };
        let data = ui_item(done, "2026-03-08 10:00");
        assert_eq!(data.status, UiStatus::Completed);
        assert!(!data.is_overdue, "已办不标逾期");
        assert_eq!(data.completed_at.as_str(), "2026-03-02 18:00");
    }

    #[test]
    fn todo_catalog_entry_replaces_task_list_at_slot_six() {
        let definition = &TOOL_DEFINITIONS[5];
        assert_eq!(definition.title, "Todo 清单");
        assert_eq!(definition.kind, "todo");
    }

    // T2 交互矩阵的进程内验证：真实 TodoTool 实例 + todo_setup 附加的真实
    // 回调（与 setup 钩子在真实运行中挂的是同一套闭包），临时 DB 隔离。
    // 环境限制（VDI 无截屏、UIA 坐标不可靠）使行级像素点击无法自动化，
    // .slint 侧声明式胶水（行点击→编辑器属性拷贝、错误文本/横幅绑定）
    // 由编译期检查 + 交互会话中的 UIA 观测（创建/错误反馈/关标签重开）
    // 覆盖，见 evidence/e7。
    #[test]
    fn todo_page_interaction_flow() {
        use crate::todo_model::EVENT_TIME_FORMAT;
        use slint::Model;

        run_on_gui_thread(move || todo_page_interaction_body());
    }

    fn todo_page_interaction_body() {
        use crate::todo_model::EVENT_TIME_FORMAT;
        use slint::Model;

        let db_path = std::env::temp_dir().join(format!(
            "slint-todo-flow-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&db_path);
        // edition 2024：set_var 为 unsafe；测试进程内先于其他用例的页面创建执行
        unsafe { std::env::set_var("SLINT_TODO_DB", &db_path) };

        let page = TodoTool::new().expect("create TodoTool");
        todo_setup(&page);
        assert_eq!(page.get_load_error(), "", "临时库应正常打开");

        // 创建合法事项：标题 + 事件时间 + 准点/5m 提醒
        let error = page.invoke_create_item(
            "写周报".into(),
            1,
            "2026-08-31 09:00".into(),
            true, true, false, false, false, false, false,
        );
        assert_eq!(error, "");
        let active = page.get_active_items();
        assert_eq!(active.row_count(), 1);
        let row = active.row_data(0).unwrap();
        assert_eq!(row.title.as_str(), "写周报");
        assert_eq!(row.priority, UiPriority::P1);
        assert_eq!(row.event_at.as_str(), "2026-08-31 09:00");
        assert!(!row.is_overdue);
        assert_eq!(row.reminders.as_str(), "准点、5m");
        let item_a_id = row.id;
        assert!(row.rem_on_time && row.rem_five && !row.rem_ten, "预设逐位可读");

        // 空标题 → 错误反馈文案（页面 create-error 属性绑定的返回值）
        let error = page.invoke_create_item(
            "   ".into(), 2, "".into(),
            false, false, false, false, false, false, false,
        );
        assert_eq!(error, "标题不能为空");

        // 坏日期 → 错误反馈文案
        let error = page.invoke_create_item(
            "坏日期".into(), 2, "2026-02-30 10:00".into(),
            false, false, false, false, false, false, false,
        );
        assert_eq!(error, "时间格式不正确，应为 YYYY-MM-DD HH:mm");
        assert_eq!(page.get_active_items().row_count(), 1, "失败创建不落库");

        // 创建无日程事项 B（排序：优先级先于事件时间，P0 在 P1 之前）
        let error = page.invoke_create_item(
            "修复登录bug".into(), 0, "".into(),
            false, false, false, false, false, false, false,
        );
        assert_eq!(error, "");
        let active = page.get_active_items();
        assert_eq!(active.row_count(), 2);
        assert_eq!(active.row_data(0).unwrap().title.as_str(), "修复登录bug");
        assert_eq!(active.row_data(1).unwrap().title.as_str(), "写周报");
        let item_b_id = active.row_data(0).unwrap().id;

        // 编辑：save-item 改标题 + 清空事件时间；提醒预设原样保留
        // （编辑表单必须回显预设，否则保存会静默清空——回归钉子）
        let error = page.invoke_save_item(
            item_a_id, 0, 1, "写周报（改）".into(), "".into(),
            true, true, false, false, false, false, false,
        );
        assert_eq!(error, "");
        let active = page.get_active_items();
        assert_eq!(active.row_count(), 2);
        let row = active.row_data(1).unwrap();
        assert_eq!(row.title.as_str(), "写周报（改）");
        assert_eq!(row.event_at.as_str(), "");
        assert_eq!(row.reminders.as_str(), "准点、5m");
        assert!(row.rem_on_time && row.rem_five);

        // 逾期标红语义：把 A 的事件时间改成过去 → is_overdue = true
        let error = page.invoke_save_item(
            item_a_id, 0, 1, "写周报（改）".into(), "2026-08-01 09:00".into(),
            true, true, false, false, false, false, false,
        );
        assert_eq!(error, "");
        let row = page.get_active_items().row_data(1).unwrap();
        assert!(row.is_overdue, "过期事件时间应标记逾期");

        // 状态流转 pending → in_progress（编辑表单保存）
        let error = page.invoke_save_item(
            item_a_id, 1, 1, "写周报（改）".into(), "2026-08-01 09:00".into(),
            true, true, false, false, false, false, false,
        );
        assert_eq!(error, "");
        let row = page.get_active_items().row_data(1).unwrap();
        assert_eq!(row.status, UiStatus::InProgress);
        assert!(row.is_overdue, "in_progress 仍参与逾期判断");

        // 完成（行内按钮路径）：完成 B → 最近一周已办，completed_at 非空
        let error = page.invoke_complete_item(item_b_id);
        assert_eq!(error, "");
        assert_eq!(page.get_active_items().row_count(), 1);
        let done = page.get_recent_done_items();
        assert_eq!(done.row_count(), 1);
        let done_row = done.row_data(0).unwrap();
        assert_eq!(done_row.title.as_str(), "修复登录bug");
        assert_eq!(done_row.status, UiStatus::Completed);
        assert!(!done_row.is_overdue, "已办不标逾期");
        assert!(!done_row.completed_at.is_empty());

        // 删除：删 A 后模型与 DB 均无
        let error = page.invoke_delete_item(item_a_id);
        assert_eq!(error, "");
        assert_eq!(page.get_active_items().row_count(), 0);

        // 提醒横幅：独立连接写入一条已到期事项（准点提醒），扫描一次出现，
        // 再扫描不重复（会话内去重）
        let store2 = TodoStore::open(&todo_db_path()).expect("second connection");
        let due_item = store2
            .insert(crate::todo_model::NewItem {
                title: "到期提醒验证".into(),
                priority: crate::todo_model::TodoPriority::P2,
                event_at: {
                    let past = chrono::Local::now().naive_local() - chrono::Duration::minutes(10);
                    Some(past.format(EVENT_TIME_FORMAT).to_string())
                },
                reminder_presets: vec![crate::todo_model::ReminderPreset::OnTime],
            })
            .expect("insert due item");
        let notified: Rc<RefCell<HashSet<(i64, ReminderPreset, String)>>> =
            Rc::new(RefCell::new(HashSet::new()));
        collect_due_reminders(&page, &store2, &notified);
        let banner = page.get_reminder_banner().to_string();
        assert!(banner.contains("到期提醒验证"), "横幅应包含标题: {banner}");
        assert!(banner.contains("准点"), "横幅应包含预设: {banner}");
        collect_due_reminders(&page, &store2, &notified);
        assert_eq!(
            page.get_reminder_banner().to_string(),
            banner,
            "同一 (id, preset) 不应重复触发"
        );

        // 去重 key 含 event_at：只改标题不重新触发（对齐主仓：标题修改
        // 不清理已通知状态）。
        let event_text = due_item.event_at.clone().unwrap_or_default();
        let error = page.invoke_save_item(
            due_item.id as i32, 0, 2, "到期提醒验证（改）".into(), event_text.into(),
            true, false, false, false, false, false, false,
        );
        assert_eq!(error, "");
        collect_due_reminders(&page, &store2, &notified);
        assert_eq!(
            page.get_reminder_banner().to_string(),
            banner,
            "仅改标题不应重新触发"
        );

        // 修改事件时间 → 新 key → 重新可触发（对齐主仓"修改事件时间时
        // 清理旧的已通知状态"）。
        let past2 = chrono::Local::now().naive_local() - chrono::Duration::minutes(5);
        let error = page.invoke_save_item(
            due_item.id as i32, 0, 2, "到期提醒验证（改）".into(),
            past2.format(EVENT_TIME_FORMAT).to_string().into(),
            true, false, false, false, false, false, false,
        );
        assert_eq!(error, "");
        collect_due_reminders(&page, &store2, &notified);
        let banner_after_edit = page.get_reminder_banner().to_string();
        assert!(
            banner_after_edit.contains("到期提醒验证（改）"),
            "改事件时间后应重新触发: {banner_after_edit}"
        );

        let _ = std::fs::remove_file(&db_path);
    }
}
