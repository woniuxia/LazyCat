//! Todo 纯函数层：C 试点从主仓移植（无 UI、无 IO）。
//! - 枚举与提醒预设常量：对齐主仓 `apps/desktop/src-tauri/src/tools/todo/`
//!   的 `types.rs`（REMINDER_PRESET_OFFSETS）与 `useTodoItem.ts` 的归一化口径。
//! - 分桶/排序/逾期：移植自 `apps/desktop/src/utils/todoBuckets.ts`，用例口径
//!   对齐 `todoBuckets.test.ts`。主仓排序列中的"置顶位"在 MVP 数据模型
//!   （spec 数据模型无 pinned 列）中不存在，未移植，记录于 evidence/e7。
//! - 日期解析：校验口径对齐 `todoSchedule.ts` 的 `combineDateTimeParts`
//!   （日期段严格 4-2-2 位、时间段 H:MM/HH:MM、本地时间构造、日历有效性）。
//!   存储与展示统一使用 "YYYY-MM-DD HH:mm" 本地分钟精度文本：排序即字典序，
//!   表单回显无需格式转换（与主仓 UTC ISO 串的有意适配，记录于 evidence/e7）。

use std::collections::HashSet;

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};

pub const EVENT_TIME_FORMAT: &str = "%Y-%m-%d %H:%M";
pub const EVENT_TIME_ERROR: &str = "时间格式不正确，应为 YYYY-MM-DD HH:mm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
}

impl TodoStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TodoStatus::Pending => "pending",
            TodoStatus::InProgress => "in_progress",
            TodoStatus::Completed => "completed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(TodoStatus::Pending),
            "in_progress" => Some(TodoStatus::InProgress),
            "completed" => Some(TodoStatus::Completed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoPriority {
    P0,
    P1,
    P2,
    P3,
}

impl TodoPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            TodoPriority::P0 => "P0",
            TodoPriority::P1 => "P1",
            TodoPriority::P2 => "P2",
            TodoPriority::P3 => "P3",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "P0" => Some(TodoPriority::P0),
            "P1" => Some(TodoPriority::P1),
            "P2" => Some(TodoPriority::P2),
            "P3" => Some(TodoPriority::P3),
            _ => None,
        }
    }

    fn rank(self) -> u8 {
        match self {
            TodoPriority::P0 => 0,
            TodoPriority::P1 => 1,
            TodoPriority::P2 => 2,
            TodoPriority::P3 => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReminderPreset {
    OnTime,
    FiveMinutes,
    TenMinutes,
    ThirtyMinutes,
    OneHour,
    OneDay,
    TwoDays,
}

impl ReminderPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            ReminderPreset::OnTime => "0m",
            ReminderPreset::FiveMinutes => "5m",
            ReminderPreset::TenMinutes => "10m",
            ReminderPreset::ThirtyMinutes => "30m",
            ReminderPreset::OneHour => "1h",
            ReminderPreset::OneDay => "1d",
            ReminderPreset::TwoDays => "2d",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "0m" => Some(ReminderPreset::OnTime),
            "5m" => Some(ReminderPreset::FiveMinutes),
            "10m" => Some(ReminderPreset::TenMinutes),
            "30m" => Some(ReminderPreset::ThirtyMinutes),
            "1h" => Some(ReminderPreset::OneHour),
            "1d" => Some(ReminderPreset::OneDay),
            "2d" => Some(ReminderPreset::TwoDays),
            _ => None,
        }
    }

    pub fn offset_minutes(self) -> i64 {
        match self {
            ReminderPreset::OnTime => 0,
            ReminderPreset::FiveMinutes => 5,
            ReminderPreset::TenMinutes => 10,
            ReminderPreset::ThirtyMinutes => 30,
            ReminderPreset::OneHour => 60,
            ReminderPreset::OneDay => 24 * 60,
            ReminderPreset::TwoDays => 2 * 24 * 60,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ReminderPreset::OnTime => "准点",
            ReminderPreset::FiveMinutes => "5m",
            ReminderPreset::TenMinutes => "10m",
            ReminderPreset::ThirtyMinutes => "30m",
            ReminderPreset::OneHour => "1h",
            ReminderPreset::OneDay => "1d",
            ReminderPreset::TwoDays => "2d",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TodoItem {
    pub id: i64,
    pub title: String,
    pub status: TodoStatus,
    pub priority: TodoPriority,
    pub event_at: Option<String>,
    pub completed_at: Option<String>,
    pub reminder_presets: Vec<ReminderPreset>,
    // 数据字典字段（spec 数据模型要求完整保留）；当前页面不展示，
    // 由存储层测试钉住。
    #[cfg_attr(not(test), allow(dead_code))]
    pub created_at: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub updated_at: String,
}

pub struct NewItem {
    pub title: String,
    pub priority: TodoPriority,
    pub event_at: Option<String>,
    pub reminder_presets: Vec<ReminderPreset>,
}

pub struct UpdateDraft {
    pub id: i64,
    pub title: String,
    pub status: TodoStatus,
    pub priority: TodoPriority,
    pub event_at: Option<String>,
    pub reminder_presets: Vec<ReminderPreset>,
}

/// 前端归一化口径（`useTodoItem.normalizeReminderPresets`）：去重、按提前量
/// 升序、丢弃 unknown 与 none（none = 无提醒，不占存储位）。
pub fn normalize_presets(values: &[String]) -> Vec<ReminderPreset> {
    let mut presets: Vec<ReminderPreset> = Vec::new();
    for value in values {
        if let Some(preset) = ReminderPreset::parse(value) {
            if !presets.contains(&preset) {
                presets.push(preset);
            }
        }
    }
    presets.sort_by_key(|preset| preset.offset_minutes());
    presets
}

/// 新建/编辑表单的 7 个提醒复选框 → 预设集合（顺序固定为提前量升序）。
pub fn presets_from_flags(
    on_time: bool,
    five_minutes: bool,
    ten_minutes: bool,
    thirty_minutes: bool,
    one_hour: bool,
    one_day: bool,
    two_days: bool,
) -> Vec<ReminderPreset> {
    let flags = [
        (on_time, ReminderPreset::OnTime),
        (five_minutes, ReminderPreset::FiveMinutes),
        (ten_minutes, ReminderPreset::TenMinutes),
        (thirty_minutes, ReminderPreset::ThirtyMinutes),
        (one_hour, ReminderPreset::OneHour),
        (one_day, ReminderPreset::OneDay),
        (two_days, ReminderPreset::TwoDays),
    ];
    flags
        .into_iter()
        .filter(|(checked, _)| *checked)
        .map(|(_, preset)| preset)
        .collect()
}

pub fn presets_summary(presets: &[ReminderPreset]) -> String {
    presets
        .iter()
        .map(|preset| preset.label())
        .collect::<Vec<_>>()
        .join("、")
}

/// 严格解析表单输入的 "YYYY-MM-DD HH:mm"（可空：空白输入即无日程）。
/// 校验对齐主仓 `combineDateTimeParts`：日期段 4-2-2 位数字、时间段
/// H:MM/HH:MM、真实日历日期（2026-02-30 之类直接判错），禁止宽松回退。
pub fn parse_event_text(text: &str) -> Result<Option<String>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let Some((date_text, time_text)) = trimmed.split_once(' ') else {
        return Err(EVENT_TIME_ERROR.to_string());
    };
    let date_text = date_text.trim();
    let time_text = time_text.trim();
    let date_parts: Vec<&str> = date_text.split('-').collect();
    let time_parts: Vec<&str> = time_text.split(':').collect();
    let valid_date_shape = date_parts.len() == 3
        && date_parts[0].len() == 4
        && date_parts[1].len() == 2
        && date_parts[2].len() == 2
        && date_parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    let valid_time_shape = time_parts.len() == 2
        && (time_parts[0].len() == 1 || time_parts[0].len() == 2)
        && time_parts[1].len() == 2
        && time_parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    if !valid_date_shape || !valid_time_shape {
        return Err(EVENT_TIME_ERROR.to_string());
    }
    let parsed = NaiveDateTime::parse_from_str(
        &format!("{date_text} {time_text}"),
        EVENT_TIME_FORMAT,
    )
    .map_err(|_| EVENT_TIME_ERROR.to_string())?;
    Ok(Some(parsed.format(EVENT_TIME_FORMAT).to_string()))
}

pub fn now_local_text() -> String {
    Local::now().format(EVENT_TIME_FORMAT).to_string()
}

/// 表单文本 → 日期时间部分 (年, 月, 日, 时, 分)，供时间选择面板回显初始
/// 选择；空白或非法输入返回 None（面板自行回退当前时间）。
pub fn event_parts(text: &str) -> Option<(i32, u32, u32, u32, u32)> {
    let normalized = parse_event_text(text).ok()??;
    let parsed = NaiveDateTime::parse_from_str(&normalized, EVENT_TIME_FORMAT).ok()?;
    Some((
        parsed.year(),
        parsed.month(),
        parsed.day(),
        parsed.hour(),
        parsed.minute(),
    ))
}

pub fn now_local() -> NaiveDateTime {
    Local::now().naive_local()
}

/// 「最近一周已办」起始日期：严格过去 7 天窗口（含今天），对齐主仓
/// `getRecentWeekStart`。固定 today 参数以便测试。
pub fn recent_week_start_text(today: NaiveDate) -> String {
    (today - Duration::days(6)).format("%Y-%m-%d").to_string()
}

/// 逾期只面向 pending/in_progress，按真实 event_at 判断（字典序即时间序）。
pub fn is_overdue(status: TodoStatus, event_at: Option<&str>, now_text: &str) -> bool {
    if !matches!(status, TodoStatus::Pending | TodoStatus::InProgress) {
        return false;
    }
    event_at.is_some_and(|event_at| event_at < now_text)
}

pub struct Buckets {
    pub active: Vec<TodoItem>,
    pub recent_week: Vec<TodoItem>,
    pub older_done: Vec<TodoItem>,
}

/// 移植 `groupTodoItemsByBucket`：已办按 completedAt 日期与最近一周起点分流，
/// 其余进进行中；三桶各自排序（进行中 event_at 升序空值靠后，已办
/// completed_at 降序空值靠后，平手 id 降序）。
pub fn group_todo_items(items: Vec<TodoItem>, recent_week_start: &str) -> Buckets {
    let mut active = Vec::new();
    let mut recent_week = Vec::new();
    let mut older_done = Vec::new();
    for item in items {
        if item.status == TodoStatus::Completed {
            let done_date = item.completed_at.as_deref().unwrap_or("").get(..10);
            match done_date {
                Some(date) if date >= recent_week_start => recent_week.push(item),
                _ => older_done.push(item),
            }
            continue;
        }
        active.push(item);
    }
    active.sort_by(compare_active_items);
    recent_week.sort_by(compare_done_items);
    older_done.sort_by(compare_done_items);
    Buckets {
        active,
        recent_week,
        older_done,
    }
}

fn item_sort_time(item: &TodoItem) -> &str {
    item.event_at.as_deref().unwrap_or("")
}

fn compare_active_items(left: &TodoItem, right: &TodoItem) -> std::cmp::Ordering {
    left.priority
        .rank()
        .cmp(&right.priority.rank())
        .then_with(|| {
            let left_time = item_sort_time(left);
            let right_time = item_sort_time(right);
            if left_time.is_empty() && right_time.is_empty() {
                right.id.cmp(&left.id)
            } else if left_time.is_empty() {
                std::cmp::Ordering::Greater
            } else if right_time.is_empty() {
                std::cmp::Ordering::Less
            } else {
                left_time.cmp(right_time).then_with(|| right.id.cmp(&left.id))
            }
        })
}

fn compare_done_items(left: &TodoItem, right: &TodoItem) -> std::cmp::Ordering {
    let left_time = left.completed_at.as_deref().unwrap_or("");
    let right_time = right.completed_at.as_deref().unwrap_or("");
    if left_time.is_empty() && right_time.is_empty() {
        return right.id.cmp(&left.id);
    }
    if left_time.is_empty() {
        return std::cmp::Ordering::Greater;
    }
    if right_time.is_empty() {
        return std::cmp::Ordering::Less;
    }
    right_time
        .cmp(left_time)
        .then_with(|| right.id.cmp(&left.id))
}

/// 单条提醒的调度时间 = event_at - 提前量（对齐主仓 `compute_remind_at`，
/// 本地分钟精度文本版）。
pub fn compute_remind_at(
    event_at: &str,
    preset: ReminderPreset,
) -> Result<NaiveDateTime, String> {
    let event = NaiveDateTime::parse_from_str(event_at, EVENT_TIME_FORMAT)
        .map_err(|_| "事件时间格式不正确".to_string())?;
    Ok(event - Duration::minutes(preset.offset_minutes()))
}

/// 到期扫描的纯函数核：remind_at <= now 且本会话未通知过
/// (item_id, preset, event_at)。event_at 进 key：修改事件时间或预设后
/// 自动重新可触发（对齐主仓"修改时清理旧的已通知状态"），保存路径无需
/// 反向清理。输出按提前量升序，与主仓 `reminder_configs_from_presets`
/// 的排序一致，不依赖入参顺序。
pub fn due_presets(
    event_at: Option<&str>,
    presets: &[ReminderPreset],
    notified: &HashSet<(i64, ReminderPreset, String)>,
    item_id: i64,
    now: NaiveDateTime,
) -> Vec<ReminderPreset> {
    let Some(event_at) = event_at else {
        return Vec::new();
    };
    let mut due: Vec<ReminderPreset> = presets
        .iter()
        .copied()
        .filter(|preset| {
            !notified.contains(&(item_id, *preset, event_at.to_string()))
                && compute_remind_at(event_at, *preset).is_ok_and(|at| at <= now)
        })
        .collect();
    due.sort_by_key(|preset| preset.offset_minutes());
    due
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, overrides: impl FnOnce(&mut TodoItem)) -> TodoItem {
        let mut item = TodoItem {
            id,
            title: "事项".to_string(),
            status: TodoStatus::Pending,
            priority: TodoPriority::P2,
            event_at: Some("2026-03-08 09:00".to_string()),
            completed_at: None,
            reminder_presets: Vec::new(),
            created_at: "2026-03-08 00:00".to_string(),
            updated_at: "2026-03-08 00:00".to_string(),
        };
        overrides(&mut item);
        item
    }

    // ---- recent_week_start_text：用例口径对齐 todoBuckets.test.ts ----

    #[test]
    fn computes_recent_week_start_as_six_days_before_today() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 12).unwrap();
        assert_eq!(recent_week_start_text(today), "2026-03-06");
    }

    // ---- group_todo_items：用例口径对齐 todoBuckets.test.ts ----

    #[test]
    fn keeps_actionable_items_in_active_bucket_and_sorts_by_time_ascending() {
        let later = item(11, |i| {
            i.status = TodoStatus::Pending;
            i.event_at = Some("2026-03-08 10:00".into());
        });
        let earlier = item(12, |i| {
            i.status = TodoStatus::InProgress;
            i.event_at = Some("2026-03-08 08:00".into());
        });
        let buckets = group_todo_items(vec![later, earlier], "2026-03-06");
        let ids: Vec<i64> = buckets.active.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![12, 11]);
        assert!(buckets.recent_week.is_empty());
        assert!(buckets.older_done.is_empty());
    }

    #[test]
    fn puts_items_without_event_at_at_the_end() {
        let display_only = item(13, |i| i.event_at = None);
        let dated = item(14, |i| {
            i.event_at = Some("2026-03-08 09:00".into());
        });
        let undated = item(15, |i| i.event_at = None);
        let buckets = group_todo_items(vec![undated, dated, display_only], "2026-03-06");
        let ids: Vec<i64> = buckets.active.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![14, 15, 13]);
    }

    #[test]
    fn sorts_active_items_by_priority_before_time() {
        let low_priority_earlier = item(16, |i| {
            i.priority = TodoPriority::P2;
            i.event_at = Some("2026-03-08 08:00".into());
        });
        let high_priority_later = item(17, |i| {
            i.priority = TodoPriority::P0;
            i.event_at = Some("2026-03-08 10:00".into());
        });
        let buckets = group_todo_items(vec![low_priority_earlier, high_priority_later], "2026-03-06");
        let ids: Vec<i64> = buckets.active.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![17, 16]);
    }

    #[test]
    fn ties_on_same_sort_time_fall_back_to_id_descending() {
        let first = item(18, |i| {
            i.event_at = Some("2026-03-08 09:00".into());
        });
        let second = item(19, |i| {
            i.event_at = Some("2026-03-08 09:00".into());
        });
        let buckets = group_todo_items(vec![first, second], "2026-03-06");
        let ids: Vec<i64> = buckets.active.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![19, 18]);
    }

    #[test]
    fn routes_done_items_into_recent_week_and_older_buckets_by_completed_at() {
        let in_recent_week = item(31, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-06 09:00".into());
        });
        let older_than_recent_week = item(32, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-05 23:59".into());
        });
        let buckets = group_todo_items(vec![older_than_recent_week, in_recent_week], "2026-03-06");
        let recent: Vec<i64> = buckets.recent_week.iter().map(|i| i.id).collect();
        let older: Vec<i64> = buckets.older_done.iter().map(|i| i.id).collect();
        assert_eq!(recent, vec![31]);
        assert_eq!(older, vec![32]);
    }

    #[test]
    fn sorts_done_items_by_completed_at_descending_within_each_bucket() {
        let recent_week_older = item(21, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-06 08:00".into());
        });
        let recent_week_newer = item(22, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-10 10:00".into());
        });
        let done_older = item(23, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-01 10:00".into());
        });
        let done_newer = item(24, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-05 10:00".into());
        });
        let buckets = group_todo_items(
            vec![done_older, recent_week_newer, recent_week_older, done_newer],
            "2026-03-06",
        );
        let recent: Vec<i64> = buckets.recent_week.iter().map(|i| i.id).collect();
        let older: Vec<i64> = buckets.older_done.iter().map(|i| i.id).collect();
        assert_eq!(recent, vec![22, 21]);
        assert_eq!(older, vec![24, 23]);
    }

    #[test]
    fn keeps_completed_bucketing_based_on_completed_at_even_if_updated_at_changes() {
        let edited = item(41, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = Some("2026-03-05 10:00".into());
            i.updated_at = "2026-03-12 10:00".into();
        });
        let buckets = group_todo_items(vec![edited], "2026-03-06");
        assert!(buckets.recent_week.is_empty());
        let older: Vec<i64> = buckets.older_done.iter().map(|i| i.id).collect();
        assert_eq!(older, vec![41]);
    }

    #[test]
    fn puts_completed_items_without_completed_at_into_older_done_bucket() {
        let legacy = item(42, |i| {
            i.status = TodoStatus::Completed;
            i.completed_at = None;
            i.updated_at = "2026-03-12 10:00".into();
        });
        let buckets = group_todo_items(vec![legacy], "2026-03-06");
        assert!(buckets.recent_week.is_empty());
        let older: Vec<i64> = buckets.older_done.iter().map(|i| i.id).collect();
        assert_eq!(older, vec![42]);
    }

    // ---- is_overdue：对齐"逾期只面向 pending/in_progress，按真实 event_at" ----

    #[test]
    fn marks_only_actionable_items_with_past_event_at_as_overdue() {
        let now = "2026-03-12 12:00";
        assert!(is_overdue(
            TodoStatus::Pending,
            Some("2026-03-12 11:59"),
            now
        ));
        assert!(is_overdue(
            TodoStatus::InProgress,
            Some("2026-03-01 09:00"),
            now
        ));
        assert!(!is_overdue(
            TodoStatus::Pending,
            Some("2026-03-12 12:00"),
            now
        ));
        assert!(!is_overdue(TodoStatus::Pending, Some("2026-03-13 09:00"), now));
        assert!(!is_overdue(TodoStatus::Pending, None, now));
        assert!(!is_overdue(
            TodoStatus::Completed,
            Some("2026-03-01 09:00"),
            now
        ));
    }

    // ---- parse_event_text：校验口径对齐 todoSchedule 的 combineDateTimeParts ----

    #[test]
    fn parses_canonical_datetime_and_normalises_single_digit_hour() {
        assert_eq!(
            parse_event_text("2026-03-08 09:05").unwrap(),
            Some("2026-03-08 09:05".to_string())
        );
        assert_eq!(
            parse_event_text("2026-03-08 9:05").unwrap(),
            Some("2026-03-08 09:05".to_string())
        );
        assert_eq!(
            parse_event_text("  2026-03-08 09:05  ").unwrap(),
            Some("2026-03-08 09:05".to_string())
        );
    }

    #[test]
    fn event_parts_extracts_calendar_fields_for_picker() {
        assert_eq!(event_parts("2026-08-31 09:05"), Some((2026, 8, 31, 9, 5)));
        assert_eq!(event_parts(" 2026-03-08 9:05 "), Some((2026, 3, 8, 9, 5)));
        assert_eq!(event_parts(""), None);
        assert_eq!(event_parts("   "), None);
        assert_eq!(event_parts("2026-02-30 10:00"), None);
        assert_eq!(event_parts("abc"), None);
        assert_eq!(event_parts("2026-03-08"), None);
    }

    #[test]
    fn parses_blank_input_as_no_schedule() {
        assert_eq!(parse_event_text("").unwrap(), None);
        assert_eq!(parse_event_text("   ").unwrap(), None);
    }

    #[test]
    fn rejects_malformed_datetime_input() {
        for bad in [
            "2026-02-30 10:00", // 日历不存在
            "2026-13-01 10:00",
            "2026-3-08 10:00",  // 月份必须两位
            "2026-03-8 10:00",  // 日必须两位
            "2026/03/08 10:00",
            "2026-03-08",       // 缺时间
            "2026-03-08 10",    // 时间缺分钟
            "2026-03-08 10:60", // 分钟越界
            "2026-03-08 24:00", // 小时越界
            "abc",
            "2026-03-08 10:00 extra",
        ] {
            assert!(parse_event_text(bad).is_err(), "应拒绝: {bad}");
        }
    }

    // ---- normalize_presets / presets_from_flags：对齐主仓预设归一化 ----

    #[test]
    fn normalises_dedups_and_sorts_presets_by_offset() {
        let presets = normalize_presets(&[
            "5m".into(),
            "1h".into(),
            "5m".into(),
            "0m".into(),
            "none".into(),
            "7m".into(),
        ]);
        assert_eq!(
            presets,
            vec![
                ReminderPreset::OnTime,
                ReminderPreset::FiveMinutes,
                ReminderPreset::OneHour,
            ]
        );
    }

    #[test]
    fn normalises_none_only_selection_to_no_reminder() {
        assert!(normalize_presets(&["none".into()]).is_empty());
        assert!(normalize_presets(&[]).is_empty());
    }

    #[test]
    fn maps_checkbox_flags_to_presets_in_offset_order() {
        assert!(presets_from_flags(false, false, false, false, false, false, false).is_empty());
        assert_eq!(
            presets_from_flags(false, true, false, false, false, false, true),
            vec![ReminderPreset::FiveMinutes, ReminderPreset::TwoDays]
        );
        assert_eq!(
            presets_from_flags(true, false, false, false, false, false, false),
            vec![ReminderPreset::OnTime]
        );
    }

    #[test]
    fn summarises_presets_for_list_display() {
        assert_eq!(presets_summary(&[]), "");
        assert_eq!(
            presets_summary(&[ReminderPreset::OnTime, ReminderPreset::FiveMinutes]),
            "准点、5m"
        );
    }

    // ---- 提醒调度：对齐主仓 compute_remind_at 语义（event - 提前量） ----

    #[test]
    fn computes_remind_at_by_subtracting_preset_offset() {
        assert_eq!(
            compute_remind_at("2026-03-08 09:00", ReminderPreset::OnTime)
                .unwrap()
                .format(EVENT_TIME_FORMAT)
                .to_string(),
            "2026-03-08 09:00"
        );
        assert_eq!(
            compute_remind_at("2026-03-08 09:00", ReminderPreset::FiveMinutes)
                .unwrap()
                .format(EVENT_TIME_FORMAT)
                .to_string(),
            "2026-03-08 08:55"
        );
        assert_eq!(
            compute_remind_at("2026-03-08 09:00", ReminderPreset::TwoDays)
                .unwrap()
                .format(EVENT_TIME_FORMAT)
                .to_string(),
            "2026-03-06 09:00"
        );
    }

    #[test]
    fn skips_reminders_without_event_time() {
        let notified = HashSet::new();
        let due = due_presets(
            None,
            &[ReminderPreset::OnTime, ReminderPreset::OneHour],
            &notified,
            1,
            NaiveDateTime::parse_from_str("2026-03-08 12:00", EVENT_TIME_FORMAT).unwrap(),
        );
        assert!(due.is_empty());
    }

    #[test]
    fn reports_due_presets_once_and_honours_session_dedup() {
        let notified: HashSet<(i64, ReminderPreset, String)> = HashSet::new();
        let now = NaiveDateTime::parse_from_str("2026-03-08 08:56", EVENT_TIME_FORMAT).unwrap();
        // 08:56 时：5m（08:55）与 1d（前一天 09:00）已到期，准点（09:00）未到。
        let due = due_presets(
            Some("2026-03-08 09:00"),
            &[
                ReminderPreset::OneHour,
                ReminderPreset::OnTime,
                ReminderPreset::FiveMinutes,
            ],
            &notified,
            7,
            now,
        );
        assert_eq!(
            due,
            vec![ReminderPreset::FiveMinutes, ReminderPreset::OneHour]
        );

        // 会话内去重：已通知过的 (id, preset, event_at) 不再返回。
        let mut notified = notified;
        notified.insert((7, ReminderPreset::FiveMinutes, "2026-03-08 09:00".into()));
        let due = due_presets(
            Some("2026-03-08 09:00"),
            &[ReminderPreset::FiveMinutes, ReminderPreset::OneHour],
            &notified,
            7,
            now,
        );
        assert_eq!(due, vec![ReminderPreset::OneHour]);

        // 同一 preset 作用于不同事项互不影响。
        let due = due_presets(
            Some("2026-03-08 09:00"),
            &[ReminderPreset::FiveMinutes],
            &notified,
            8,
            now,
        );
        assert_eq!(due, vec![ReminderPreset::FiveMinutes]);

        // 修改事件时间 → 新 key，重新可触发（对齐主仓修改时清理已通知状态）。
        let due = due_presets(
            Some("2026-03-08 10:00"),
            &[ReminderPreset::FiveMinutes],
            &notified,
            7,
            now,
        );
        assert!(due.is_empty(), "新时间 5m 提醒尚未到期");
        let later = NaiveDateTime::parse_from_str("2026-03-08 10:00", EVENT_TIME_FORMAT).unwrap();
        let due = due_presets(
            Some("2026-03-08 10:00"),
            &[ReminderPreset::FiveMinutes],
            &notified,
            7,
            later,
        );
        assert_eq!(due, vec![ReminderPreset::FiveMinutes]);
    }
}
