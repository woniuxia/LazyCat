//! 挂件仪表盘排序/格式化的纯函数集合
//!
//! 设计依据：
//! - design §5.2：`pinned → 已逾期 → P0 → P1 → P2 → P3 → 截止日期升序 → 创建时间降序`
//!
//! 所有函数保持纯：不依赖数据库、时钟、文件系统，便于完整覆盖单测。

use chrono::NaiveDate;
use serde_json::{json, Value};

use crate::tools::todo::is_open_status;

const DEFAULT_PRIORITY: &str = "P3";
const SENTINEL_DATE: &str = "9999-12-31";

/// Todo 优先级词表：P0 < P1 < P2 < P3，未知值视为 P3。
pub fn priority_rank(priority: &str) -> u8 {
    match priority {
        "P0" => 0,
        "P1" => 1,
        "P2" => 2,
        _ => 3,
    }
}

/// 未完成判定：复用 `todo::is_open_status`，不另起一套判定。
pub fn is_dashboard_open(status: &str) -> bool {
    is_open_status(status)
}

/// 把 `yyyy-mm-dd` 或 RFC3339 串归一化为 `yyyy-mm-dd`（取前 10 字符），失败返回 None。
pub fn normalize_deadline_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let prefix = &trimmed[..10];
    NaiveDate::parse_from_str(prefix, "%Y-%m-%d")
        .ok()
        .map(|_| prefix.to_string())
}

/// 逾期判定：`is_dashboard_open(status) && deadline_date < today`
pub fn is_overdue(status: &str, deadline_date: Option<&str>, today: &str) -> bool {
    if !is_dashboard_open(status) {
        return false;
    }
    deadline_date.map(|d| d < today).unwrap_or(false)
}

/// 把 Todo Value 归一化为挂件 dashboard 项。
pub fn todo_to_dashboard(item: &Value, today: &str) -> Value {
    let id = item.get("id").and_then(Value::as_i64).unwrap_or(0);
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let priority = item
        .get("priority")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_PRIORITY)
        .to_string();
    let pinned = item.get("pinned").and_then(Value::as_bool).unwrap_or(false);
    let status = item
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let event_at_raw = item.get("eventAt").and_then(Value::as_str).unwrap_or("");
    let deadline = normalize_deadline_date(event_at_raw);
    let created_at = item
        .get("createdAt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let overdue = is_overdue(&status, deadline.as_deref(), today);
    json!({
        "id": format!("todo:{id}"),
        "rawId": id,
        "title": title,
        "priority": priority,
        "pinned": pinned,
        "endAt": deadline,
        "status": status,
        "source": "todo",
        "isOverdue": overdue,
        "createdAt": created_at,
    })
}

/// 排序：`pinned desc → isOverdue desc → priority_rank asc → endAt asc → createdAt desc`
pub fn sort_dashboard_items(items: &mut [Value]) {
    items.sort_by(|a, b| {
        let pa = a.get("pinned").and_then(Value::as_bool).unwrap_or(false);
        let pb = b.get("pinned").and_then(Value::as_bool).unwrap_or(false);
        if pa != pb {
            return pb.cmp(&pa);
        }

        let oa = a.get("isOverdue").and_then(Value::as_bool).unwrap_or(false);
        let ob = b.get("isOverdue").and_then(Value::as_bool).unwrap_or(false);
        if oa != ob {
            return ob.cmp(&oa);
        }

        let ra = priority_rank(
            a.get("priority")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PRIORITY),
        );
        let rb = priority_rank(
            b.get("priority")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PRIORITY),
        );
        if ra != rb {
            return ra.cmp(&rb);
        }

        let da = a
            .get("endAt")
            .and_then(Value::as_str)
            .unwrap_or(SENTINEL_DATE);
        let dbb = b
            .get("endAt")
            .and_then(Value::as_str)
            .unwrap_or(SENTINEL_DATE);
        if da != dbb {
            return da.cmp(dbb);
        }

        let ca = a.get("createdAt").and_then(Value::as_str).unwrap_or("");
        let cb = b.get("createdAt").and_then(Value::as_str).unwrap_or("");
        cb.cmp(ca)
    });
}

/// 对排序后的 todoList 计算稳定 hash（hex），用于内容短路（design §14.1）。
pub fn compute_dashboard_hash(todo_list: &[Value]) -> String {
    let mut hasher = blake3::Hasher::new();
    for item in todo_list {
        hasher.update(item.to_string().as_bytes());
        hasher.update(b"\n");
    }
    hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(
        id: i64,
        priority: &str,
        status: &str,
        event_at: Option<&str>,
        pinned: bool,
    ) -> Value {
        json!({
            "id": id,
            "title": format!("todo-{id}"),
            "priority": priority,
            "status": status,
            "eventAt": event_at,
            "pinned": pinned,
            "createdAt": format!("2026-04-01T00:00:0{id}Z"),
        })
    }

    #[test]
    fn normalize_deadline_handles_iso_and_date() {
        assert_eq!(
            normalize_deadline_date("2026-05-07T16:00:00Z"),
            Some("2026-05-07".to_string())
        );
        assert_eq!(
            normalize_deadline_date("2026-05-07"),
            Some("2026-05-07".to_string())
        );
        assert_eq!(normalize_deadline_date(""), None);
        assert_eq!(normalize_deadline_date("not-a-date"), None);
    }

    #[test]
    fn overdue_only_when_open_and_past() {
        assert!(is_overdue("pending", Some("2026-05-04"), "2026-05-06"));
        assert!(is_overdue("in_progress", Some("2026-05-04"), "2026-05-06"));
        assert!(!is_overdue("done", Some("2026-05-04"), "2026-05-06"));
        assert!(!is_overdue("completed", Some("2026-05-04"), "2026-05-06"));
        assert!(!is_overdue("pending", Some("2026-05-06"), "2026-05-06"));
        assert!(!is_overdue("pending", None, "2026-05-06"));
    }

    #[test]
    fn sort_pinned_first_then_overdue_then_priority() {
        let today = "2026-05-06";
        let mut items = vec![
            // 普通 P0 未逾期
            todo_to_dashboard(&todo(1, "P0", "pending", Some("2026-05-10"), false), today),
            // 普通 P3 已逾期
            todo_to_dashboard(&todo(2, "P3", "pending", Some("2026-04-30"), false), today),
            // pinned P2 未逾期
            todo_to_dashboard(&todo(3, "P2", "pending", Some("2026-05-12"), true), today),
        ];
        sort_dashboard_items(&mut items);
        assert_eq!(items[0]["id"].as_str().unwrap(), "todo:3"); // pinned 最先
        assert_eq!(items[1]["id"].as_str().unwrap(), "todo:2"); // 然后逾期
        assert_eq!(items[2]["id"].as_str().unwrap(), "todo:1"); // 普通 P0
    }

    #[test]
    fn sort_overdue_p3_beats_normal_p0() {
        let today = "2026-05-06";
        let mut items = vec![
            todo_to_dashboard(&todo(1, "P0", "pending", Some("2026-05-10"), false), today),
            todo_to_dashboard(&todo(2, "P3", "pending", Some("2026-04-30"), false), today),
        ];
        sort_dashboard_items(&mut items);
        assert_eq!(items[0]["id"].as_str().unwrap(), "todo:2");
        assert_eq!(items[1]["id"].as_str().unwrap(), "todo:1");
    }

    #[test]
    fn sort_same_priority_uses_endat_then_created() {
        let today = "2026-05-06";
        let mut items = vec![
            todo_to_dashboard(&todo(1, "P1", "pending", Some("2026-05-12"), false), today),
            todo_to_dashboard(&todo(2, "P1", "pending", Some("2026-05-08"), false), today),
            todo_to_dashboard(&todo(3, "P1", "pending", None, false), today),
        ];
        sort_dashboard_items(&mut items);
        assert_eq!(items[0]["id"].as_str().unwrap(), "todo:2");
        assert_eq!(items[1]["id"].as_str().unwrap(), "todo:1");
        assert_eq!(items[2]["id"].as_str().unwrap(), "todo:3"); // 无截止落最后
    }

    #[test]
    fn dashboard_hash_is_stable_for_same_input() {
        let list = vec![todo_to_dashboard(
            &todo(1, "P0", "pending", Some("2026-05-10"), false),
            "2026-05-06",
        )];
        let h1 = compute_dashboard_hash(&list);
        let h2 = compute_dashboard_hash(&list);
        assert_eq!(h1, h2);
    }
}
