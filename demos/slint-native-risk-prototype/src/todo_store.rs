//! Todo 存储层：原型私有 SQLite（C 试点）。
//! - 单表 `todo_items`，每条写路径单语句事务（spec 阶段 1 边界）。
//! - `PRAGMA user_version` 版本迁移按主仓惯例；v1 起步。
//! - 完成语义对齐主仓 `items.rs` 的状态迁移 SQL：
//!   `completed_at = CASE WHEN 'completed' THEN COALESCE(completed_at, now) ELSE NULL END`。
//! - 提醒预设以逗号连接的预设字符串存储（固定 7 值枚举集，无 serde 依赖）。
//! - DB 路径：`SLINT_TODO_DB` 环境变量优先，否则原型 `data/todo.db`
//!   （spec：原型私有，gitignore）。

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::todo_model::{
    normalize_presets, now_local_text, NewItem, ReminderPreset, TodoItem, TodoPriority, TodoStatus,
    UpdateDraft,
};

pub fn todo_db_path() -> PathBuf {
    if let Ok(path) = std::env::var("SLINT_TODO_DB") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    default_db_dir().join("todo.db")
}

pub fn default_db_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
}

const SCHEMA_V1: &str = "
CREATE TABLE IF NOT EXISTS todo_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    priority TEXT NOT NULL DEFAULT 'P2',
    event_at TEXT,
    completed_at TEXT,
    reminder_presets TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
PRAGMA user_version = 1;
";

pub struct TodoStore {
    conn: Connection,
}

impl TodoStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建数据目录失败: {error}"))?;
        }
        let conn = Connection::open(path).map_err(|error| format!("打开 SQLite 失败: {error}"))?;
        conn.busy_timeout(std::time::Duration::from_millis(2000))
            .map_err(|error| format!("设置 busy_timeout 失败: {error}"))?;
        Self::migrate(&conn)?;
        Ok(Self { conn })
    }

    fn migrate(conn: &Connection) -> Result<(), String> {
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| format!("读取 user_version 失败: {error}"))?;
        if version < 1 {
            conn.execute_batch(SCHEMA_V1)
                .map_err(|error| format!("迁移 todo_items 到 v1 失败: {error}"))?;
        }
        Ok(())
    }

    pub fn insert(&self, draft: NewItem) -> Result<TodoItem, String> {
        let now = now_local_text();
        self.conn
            .execute(
                "INSERT INTO todo_items
                 (title, status, priority, event_at, completed_at, reminder_presets, created_at, updated_at)
                 VALUES (?1, 'pending', ?2, ?3, NULL, ?4, ?5, ?5)",
                params![
                    draft.title,
                    draft.priority.as_str(),
                    draft.event_at,
                    presets_to_text(&draft.reminder_presets),
                    now,
                ],
            )
            .map_err(|error| format!("写入事项失败: {error}"))?;
        let id = self.conn.last_insert_rowid();
        self.load(id)?
            .ok_or_else(|| "写入事项后回读失败".to_string())
    }

    pub fn update(&self, draft: UpdateDraft) -> Result<TodoItem, String> {
        let now = now_local_text();
        let changed = self
            .conn
            .execute(
                "UPDATE todo_items
                 SET title = ?1,
                     status = ?2,
                     priority = ?3,
                     event_at = ?4,
                     reminder_presets = ?5,
                     completed_at = CASE WHEN ?2 = 'completed' THEN COALESCE(completed_at, ?6) ELSE NULL END,
                     updated_at = ?6
                 WHERE id = ?7",
                params![
                    draft.title,
                    draft.status.as_str(),
                    draft.priority.as_str(),
                    draft.event_at,
                    presets_to_text(&draft.reminder_presets),
                    now,
                    draft.id,
                ],
            )
            .map_err(|error| format!("更新事项失败: {error}"))?;
        if changed == 0 {
            return Err(format!("事项 #{} 不存在", draft.id));
        }
        self.load(draft.id)?
            .ok_or_else(|| format!("事项 #{} 更新后回读失败", draft.id))
    }

    pub fn set_status(&self, id: i64, status: TodoStatus) -> Result<TodoItem, String> {
        let now = now_local_text();
        let changed = self
            .conn
            .execute(
                "UPDATE todo_items
                 SET status = ?1,
                     completed_at = CASE WHEN ?1 = 'completed' THEN COALESCE(completed_at, ?2) ELSE NULL END,
                     updated_at = ?2
                 WHERE id = ?3",
                params![status.as_str(), now, id],
            )
            .map_err(|error| format!("更新事项状态失败: {error}"))?;
        if changed == 0 {
            return Err(format!("事项 #{id} 不存在"));
        }
        self.load(id)?
            .ok_or_else(|| format!("事项 #{id} 状态更新后回读失败"))
    }

    pub fn delete(&self, id: i64) -> Result<bool, String> {
        let changed = self
            .conn
            .execute("DELETE FROM todo_items WHERE id = ?1", params![id])
            .map_err(|error| format!("删除事项失败: {error}"))?;
        Ok(changed > 0)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get(&self, id: i64) -> Result<Option<TodoItem>, String> {
        self.load(id)
    }

    pub fn list_all(&self) -> Result<Vec<TodoItem>, String> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ITEM_COLUMNS} FROM todo_items ORDER BY id ASC"
            ))
            .map_err(|error| format!("查询事项列表失败: {error}"))?;
        let rows = stmt
            .query_map([], row_to_item)
            .map_err(|error| format!("映射事项列表失败: {error}"))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|error| format!("读取事项失败: {error}"))?);
        }
        Ok(items)
    }

    fn load(&self, id: i64) -> Result<Option<TodoItem>, String> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ITEM_COLUMNS} FROM todo_items WHERE id = ?1"
            ))
            .map_err(|error| format!("查询单个事项失败: {error}"))?;
        stmt.query_row(params![id], row_to_item)
            .optional()
            .map_err(|error| format!("读取事项 #{id} 失败: {error}"))
    }
}

fn presets_to_text(presets: &[ReminderPreset]) -> String {
    presets
        .iter()
        .map(|preset| preset.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

fn presets_from_text(text: &str) -> Vec<ReminderPreset> {
    let names: Vec<String> = text.split(',').map(str::to_string).collect();
    normalize_presets(&names)
}

fn row_to_item(row: &rusqlite::Row) -> rusqlite::Result<TodoItem> {
    let status: String = row.get(2)?;
    let priority: String = row.get(3)?;
    // 未知枚举值回退口径对齐主仓 useTodoItem.normalizeStatus/normalizePriority。
    Ok(TodoItem {
        id: row.get(0)?,
        title: row.get(1)?,
        status: TodoStatus::parse(&status).unwrap_or(TodoStatus::Pending),
        priority: TodoPriority::parse(&priority).unwrap_or(TodoPriority::P2),
        event_at: row.get(4)?,
        completed_at: row.get(5)?,
        reminder_presets: presets_from_text(&row.get::<_, String>(6)?),
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

const ITEM_COLUMNS: &str =
    "id, title, status, priority, event_at, completed_at, reminder_presets, created_at, updated_at";

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DB_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn unique_db_path() -> PathBuf {
        let unique = DB_COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "slint-todo-store-{}-{unique}.db",
            std::process::id()
        ))
    }

    fn draft(title: &str) -> NewItem {
        NewItem {
            title: title.to_string(),
            priority: TodoPriority::P1,
            event_at: Some("2026-03-09 09:00".to_string()),
            reminder_presets: vec![ReminderPreset::OnTime, ReminderPreset::OneDay],
        }
    }

    #[test]
    fn migration_creates_schema_and_sets_user_version() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        assert!(store.list_all().unwrap().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn migration_reruns_are_noop_and_preserve_data() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        store.insert(draft("写周报")).unwrap();
        // 模拟"老库版本号缺失"：迁移入口必须幂等且不丢数据。
        store.conn.execute_batch("PRAGMA user_version = 0;").unwrap();
        drop(store);

        let reopened = TodoStore::open(&path).unwrap();
        let version: i64 = reopened
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        assert_eq!(reopened.list_all().unwrap().len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn insert_round_trips_and_is_visible_to_an_independent_connection() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let item = store.insert(draft("写周报")).unwrap();

        assert!(item.id > 0);
        assert_eq!(item.title, "写周报");
        assert_eq!(item.status, TodoStatus::Pending);
        assert_eq!(item.priority, TodoPriority::P1);
        assert_eq!(item.event_at.as_deref(), Some("2026-03-09 09:00"));
        assert_eq!(item.completed_at, None);
        assert_eq!(
            item.reminder_presets,
            vec![ReminderPreset::OnTime, ReminderPreset::OneDay]
        );
        assert!(!item.created_at.is_empty());
        assert_eq!(item.created_at, item.updated_at);

        // T1 硬门槛：写 → 独立连接读（非同一连接缓存）。
        let reader = Connection::open(&path).unwrap();
        let (title, presets): (String, String) = reader
            .query_row(
                "SELECT title, reminder_presets FROM todo_items WHERE id = ?1",
                params![item.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(title, "写周报");
        assert_eq!(presets, "0m,1d");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn update_applies_fields_and_drives_completed_at_transition() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let item = store.insert(draft("写周报")).unwrap();

        // 完成：写入真实 completed_at。
        let completed = store
            .update(UpdateDraft {
                id: item.id,
                title: "写周报（改）".into(),
                status: TodoStatus::Completed,
                priority: TodoPriority::P0,
                event_at: None,
                reminder_presets: vec![],
            })
            .unwrap();
        assert_eq!(completed.title, "写周报（改）");
        assert_eq!(completed.priority, TodoPriority::P0);
        assert_eq!(completed.event_at, None);
        assert_eq!(completed.reminder_presets, Vec::<ReminderPreset>::new());
        assert!(completed.completed_at.is_some());
        let completion_time = completed.completed_at.clone().unwrap();

        // 继续编辑已完成事项：completed_at 保持首次完成时间（COALESCE 语义）。
        let edited_again = store
            .update(UpdateDraft {
                id: item.id,
                title: "写周报（再改）".into(),
                status: TodoStatus::Completed,
                priority: TodoPriority::P0,
                event_at: None,
                reminder_presets: vec![],
            })
            .unwrap();
        assert_eq!(
            edited_again.completed_at.as_deref(),
            Some(completion_time.as_str())
        );

        // 回退为待办：completed_at 清空（对齐主仓 ELSE NULL 分支）。
        let reverted = store
            .update(UpdateDraft {
                id: item.id,
                title: "写周报（再改）".into(),
                status: TodoStatus::InProgress,
                priority: TodoPriority::P0,
                event_at: Some("2026-03-10 10:30".into()),
                reminder_presets: vec![ReminderPreset::FiveMinutes],
            })
            .unwrap();
        assert_eq!(reverted.completed_at, None);
        assert_eq!(reverted.event_at.as_deref(), Some("2026-03-10 10:30"));
        assert_eq!(reverted.reminder_presets, vec![ReminderPreset::FiveMinutes]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn set_status_keeps_first_completion_time_and_clears_on_revert() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let item = store.insert(draft("修bug")).unwrap();

        let completed = store
            .set_status(item.id, TodoStatus::Completed)
            .unwrap();
        let first = completed.completed_at.clone().unwrap();
        // 同分钟内重复完成：保持首次时间。
        let again = store.set_status(item.id, TodoStatus::Completed).unwrap();
        assert_eq!(again.completed_at.as_deref(), Some(first.as_str()));

        let reverted = store.set_status(item.id, TodoStatus::Pending).unwrap();
        assert_eq!(reverted.completed_at, None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn delete_removes_item_and_reports_missing_ids() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let item = store.insert(draft("临时")).unwrap();
        assert!(store.delete(item.id).unwrap());
        assert!(store.get(item.id).unwrap().is_none());
        assert!(!store.delete(item.id).unwrap());
        assert!(!store.delete(999).unwrap());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn get_missing_item_returns_none() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        assert!(store.get(123).unwrap().is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unknown_enum_values_fall_back_like_main_repo_normalizers() {
        let path = unique_db_path();
        let store = TodoStore::open(&path).unwrap();
        let item = store.insert(draft("兼容行")).unwrap();
        store
            .conn
            .execute(
                "UPDATE todo_items SET status = 'weird', priority = 'P9' WHERE id = ?1",
                params![item.id],
            )
            .unwrap();
        let loaded = store.get(item.id).unwrap().unwrap();
        assert_eq!(loaded.status, TodoStatus::Pending);
        assert_eq!(loaded.priority, TodoPriority::P2);
        let _ = std::fs::remove_file(&path);
    }
}
