use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use super::helpers::{db_conn, get_data_dir};
use crate::events::{EVENT_HOSTS_APPLIED, EVENT_HOSTS_APPLY_FAILED};
#[cfg(windows)]
use crate::jump_list::JumpListEntry;
use crate::window_manager;

/// Error code returned to the frontend when `mode = "create"` hits a UNIQUE
/// constraint. The frontend matches on this string to surface a "name already
/// exists" confirmation dialog instead of silently overwriting.
pub const ERR_DUPLICATE_NAME: &str = "DUPLICATE_NAME";

const ACTIONS: &[&str] = &[
    "save",
    "list",
    "delete",
    "activate",
    "reorder",
    "read_system",
    "admin_check",
    "backup_list",
    "backup_restore",
    "backup_delete",
    "last_profile",
];

#[cfg(test)]
pub(crate) fn supported_actions() -> &'static [&'static str] {
    ACTIONS
}

pub fn execute(action: &str, payload: &Value) -> Result<Value, String> {
    if !ACTIONS.contains(&action) {
        return Err(format!("unsupported hosts action: {action}"));
    }
    match action {
        "save" => hosts_save(payload),
        "list" => hosts_list(),
        "delete" => hosts_delete(payload),
        "activate" => hosts_activate(payload),
        "reorder" => hosts_reorder(payload),
        "read_system" => hosts_read_system(),
        "admin_check" => hosts_admin_check(),
        "backup_list" => hosts_backup_list(),
        "backup_restore" => hosts_backup_restore(payload),
        "backup_delete" => hosts_backup_delete(payload),
        "last_profile" => hosts_last_profile(),
        _ => Err(format!("unsupported hosts action: {action}")),
    }
}

pub(crate) fn load_action_target_with_conn(
    conn: &Connection,
    id: i64,
) -> Result<Option<(String, String)>, String> {
    conn.query_row(
        "SELECT name, content FROM hosts_profiles WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(|error| format!("读取 Hosts 动作目标失败: {error}"))
}

fn normalized_hosts_content_matches(left: &str, right: &str) -> bool {
    left.replace("\r\n", "\n") == right.replace("\r\n", "\n")
}

fn validate_hosts_activation_content(content: &str) -> Result<(), String> {
    if content.is_empty() {
        Err("Hosts profile content is empty.".into())
    } else {
        Ok(())
    }
}

fn hosts_save(payload: &Value) -> Result<Value, String> {
    let name = payload["name"].as_str().unwrap_or_default().trim();
    let content = payload["content"].as_str().unwrap_or_default();
    let mode = payload["mode"].as_str().unwrap_or("upsert");
    if name.is_empty() {
        return Err("hosts profile name is empty".into());
    }
    let conn = db_conn()?;
    match mode {
        // "create": strict insert; duplicate name returns ERR_DUPLICATE_NAME so
        // the frontend can prompt instead of silently overwriting.
        "create" => {
            let next_order: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM hosts_profiles",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO hosts_profiles(name, content, enabled, sort_order, updated_at) VALUES(?1, ?2, 0, ?3, CURRENT_TIMESTAMP)",
                params![name, content, next_order],
            )
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("UNIQUE") || msg.contains("constraint") {
                    ERR_DUPLICATE_NAME.to_string()
                } else {
                    format!("save hosts profile failed: {e}")
                }
            })?;
        }
        // "update": only updates existing rows; returns error if name is unknown.
        "update" => {
            let affected = conn
                .execute(
                    "UPDATE hosts_profiles SET content = ?1, updated_at = CURRENT_TIMESTAMP WHERE name = ?2",
                    params![content, name],
                )
                .map_err(|e| format!("update hosts profile failed: {e}"))?;
            if affected == 0 {
                return Err(format!("hosts profile '{name}' not found"));
            }
        }
        // Legacy upsert path — kept for callers that haven't migrated to
        // explicit create/update. Newly-written frontend code should specify mode.
        _ => {
            let next_order: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM hosts_profiles",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO hosts_profiles(name, content, enabled, sort_order, updated_at) VALUES(?1, ?2, 0, ?3, CURRENT_TIMESTAMP)
                ON CONFLICT(name) DO UPDATE SET content=excluded.content, updated_at=CURRENT_TIMESTAMP",
                params![name, content, next_order],
            )
            .map_err(|e| format!("save hosts profile failed: {e}"))?;
        }
    }
    Ok(json!({ "ok": true }))
}

fn hosts_list() -> Result<Value, String> {
    let conn = db_conn()?;
    let mut stmt = conn
        .prepare("SELECT id, name, content, enabled, updated_at, sort_order FROM hosts_profiles ORDER BY enabled DESC, sort_order ASC, id ASC")
        .map_err(|e| format!("prepare query failed: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "content": row.get::<_, String>(2)?,
                "enabled": row.get::<_, i64>(3)? == 1,
                "updatedAt": row.get::<_, String>(4)?,
                "sortOrder": row.get::<_, i64>(5)?,
            }))
        })
        .map_err(|e| format!("query hosts failed: {e}"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

fn hosts_delete(payload: &Value) -> Result<Value, String> {
    let name = payload["name"].as_str().unwrap_or_default();
    if name.is_empty() {
        return Err("hosts profile name is empty".into());
    }
    let conn = db_conn()?;
    // Capture enabled flag before delete so the frontend can warn that the
    // system hosts file is still using the deleted profile's content.
    let was_active: bool = conn
        .query_row(
            "SELECT enabled FROM hosts_profiles WHERE name = ?1",
            params![name],
            |r| r.get::<_, i64>(0).map(|v| v == 1),
        )
        .unwrap_or(false);
    let affected = conn
        .execute("DELETE FROM hosts_profiles WHERE name = ?1", params![name])
        .map_err(|e| format!("delete hosts profile failed: {e}"))?;
    if affected > 0 {
        clear_last_profile_if_matches_with_conn(&conn, name)?;
    }
    Ok(json!({
        "ok": true,
        "wasActive": was_active,
        "deleted": affected > 0,
    }))
}

fn hosts_activate(payload: &Value) -> Result<Value, String> {
    let profile_name = payload["profileName"].as_str().unwrap_or_default();
    let mut content = payload["content"].as_str().unwrap_or_default().to_string();

    let conn = db_conn()?;
    if content.is_empty() {
        let mut stmt = conn
            .prepare("SELECT content FROM hosts_profiles WHERE name=?1 LIMIT 1")
            .map_err(|e| format!("prepare get profile failed: {e}"))?;
        let mut rows = stmt
            .query(params![profile_name])
            .map_err(|e| format!("query profile failed: {e}"))?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            content = row.get::<_, String>(0).map_err(|e| e.to_string())?;
        }
    }
    let result = activate_hosts_profile(
        &conn,
        profile_name,
        &content,
        EnabledProfile::Name(profile_name),
    )?;
    Ok(json!({
      "backupPath": result.backup_path.to_string_lossy().to_string(),
      "digest": result.digest
    }))
}

enum EnabledProfile<'a> {
    Id(i64),
    Name(&'a str),
}

pub(crate) struct HostsActivation {
    pub(crate) backup_path: PathBuf,
    pub(crate) digest: String,
}

/// user_settings 中记录「上一个使用过的配置名」的键，供面板互切按钮与任务栏
/// 跳转列表「切回」项使用。
const LAST_PROFILE_SETTING_KEY: &str = "hosts_last_profile_name";

/// 是否应把 `previous_enabled`（激活目标前处于当前状态的配置名）记为「上一个配置」。
/// 重复激活同一条配置时不能覆盖已有的切回目标，否则 A↔B 互切会退化。
fn should_record_last_profile(previous_enabled: Option<&str>, target: &str) -> bool {
    match previous_enabled {
        Some(previous) => previous != target,
        None => false,
    }
}

fn set_last_profile_with_conn(conn: &Connection, name: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO user_settings(key, value, updated_at) VALUES(?1, ?2, CURRENT_TIMESTAMP)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP",
        params![LAST_PROFILE_SETTING_KEY, name],
    )
    .map_err(|e| format!("record last hosts profile failed: {e}"))?;
    Ok(())
}

pub(crate) fn get_last_profile_with_conn(conn: &Connection) -> Result<Option<String>, String> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM user_settings WHERE key = ?1",
            [LAST_PROFILE_SETTING_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("read last hosts profile failed: {e}"))?;
    let Some(name) = stored else {
        return Ok(None);
    };
    // 配置可能已被删除；残留指向不存在配置的记录按无「上一个配置」处理。
    let exists: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM hosts_profiles WHERE name = ?1)",
            [&name],
            |row| row.get(0),
        )
        .map_err(|e| format!("verify last hosts profile failed: {e}"))?;
    if exists == 1 {
        Ok(Some(name))
    } else {
        Ok(None)
    }
}

/// 清除指向已删除配置的「上一个配置」记录；其他配置不受影响。
fn clear_last_profile_if_matches_with_conn(conn: &Connection, name: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM user_settings WHERE key = ?1 AND value = ?2",
        params![LAST_PROFILE_SETTING_KEY, name],
    )
    .map_err(|e| format!("clear last hosts profile failed: {e}"))?;
    Ok(())
}

fn hosts_last_profile() -> Result<Value, String> {
    let conn = db_conn()?;
    let name = get_last_profile_with_conn(&conn)?;
    Ok(json!({ "name": name }))
}

pub(crate) fn get_last_profile_name() -> Result<Option<String>, String> {
    let conn = db_conn()?;
    get_last_profile_with_conn(&conn)
}

pub(crate) fn find_profile_id_by_name(name: &str) -> Result<Option<i64>, String> {
    let conn = db_conn()?;
    conn.query_row(
        "SELECT id FROM hosts_profiles WHERE name = ?1",
        [name],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| format!("query hosts profile id failed: {e}"))
}

/// 任务区最下方那条「切回上一个配置」：只切换，不列全部配置。
/// 无可切回目标（从未切换过、上一条即当前、上一条已删除）时返回 `None`，菜单里不出现。
#[cfg(windows)]
pub(crate) fn jump_list_toggle_entry() -> Option<JumpListEntry> {
    let profiles = match list_profile_summaries() {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("[hosts] read profiles for jump list failed: {error}");
            return None;
        }
    };
    let current = profiles
        .iter()
        .find(|(_, _, enabled)| *enabled)
        .map(|(_, name, _)| name.as_str());
    let last = match get_last_profile_name() {
        Ok(name) => name,
        Err(error) => {
            eprintln!("[hosts] read last profile for jump list failed: {error}");
            return None;
        }
    };
    let title = toggle_entry_title(current, last.as_deref())?;
    Some(JumpListEntry {
        title,
        arguments: HOSTS_TOGGLE_ARGUMENT.into(),
        // 图标用自身 exe：hosts 条目没有独立 exe，靠标题区分身份。
        icon_path: std::env::current_exe()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default(),
    })
}

/// 切回条目的可见文案；无上一条或上一条即当前时不展示。
pub(crate) fn toggle_entry_title(current: Option<&str>, last: Option<&str>) -> Option<String> {
    let last = last?;
    if current == Some(last) {
        return None;
    }
    Some(format!(
        "当前：{} 切到：{last}",
        current.unwrap_or("未设置")
    ))
}

/// 切回条目的启动参数：不携带配置标识，目标由 `hosts_last_profile_name` 决定。
pub(crate) const HOSTS_TOGGLE_ARGUMENT: &str = "--hosts-toggle-last";

/// 按「上一个配置」执行完整激活链路，返回实际生效的配置名。
/// 激活会重写「上一个配置」，因此连续触发会在最近两条之间互切。
pub(crate) fn activate_last_profile() -> Result<String, String> {
    let last = get_last_profile_name()?.ok_or_else(|| "没有可切回的上一条配置".to_string())?;
    let profile_id = find_profile_id_by_name(&last)?
        .ok_or_else(|| format!("上一条配置已不存在：{last}"))?;
    activate_profile_by_id(profile_id)?;
    Ok(last)
}

/// 任务区条目点下来、且已有实例在跑：进程内切回并重建任务区。
pub(crate) fn toggle_last_from_jump_list(app: &AppHandle) -> Result<(), String> {
    let name = match activate_last_profile() {
        Ok(name) => name,
        Err(error) => {
            let _ = app.emit(EVENT_HOSTS_APPLY_FAILED, json!({ "error": error }));
            return Err(error);
        }
    };
    let _ = app.emit(
        EVENT_HOSTS_APPLIED,
        json!({ "name": name, "source": "jump-list" }),
    );
    request_jump_list_rebuild();
    if !main_window_visible(app) {
        notify_hosts(app, &format!("已切换 Hosts 配置：{name}"));
    }
    Ok(())
}

/// 任务区切回失败的用户可见反馈：主窗口看不见时不能静默。
pub(crate) fn report_toggle_failure(app: &AppHandle, message: &str) {
    eprintln!("[hosts] 任务区切回失败：{message}");
    notify_hosts(app, &format!("切换 Hosts 配置失败：{message}"));
    request_jump_list_rebuild();
}

/// 冷启动切回成功：此时主窗口从未显示过，切换结果只能靠通知传达。
pub(crate) fn report_toggle_success(app: &AppHandle, name: &str) {
    notify_hosts(app, &format!("已切换 Hosts 配置：{name}"));
}

fn request_jump_list_rebuild() {
    #[cfg(target_os = "windows")]
    crate::jump_list::request_rebuild();
}

fn main_window_visible(app: &AppHandle) -> bool {
    app.get_webview_window(window_manager::MAIN_WINDOW_LABEL)
        .map(|window| window.is_visible().unwrap_or(false))
        .unwrap_or(false)
}

fn notify_hosts(app: &AppHandle, body: &str) {
    use tauri_plugin_notification::NotificationExt;

    if let Err(error) = app
        .notification()
        .builder()
        .title("LazyCat")
        .body(body)
        .show()
    {
        eprintln!("[hosts] notification failed: {error}; body: {body}");
    }
}

/// 供面板、Spotlight 等非前端入口按配置 ID 执行完整激活链路（备份 → 写入 → 校验 → 更新标记）。
pub(crate) fn activate_profile_by_id(id: i64) -> Result<HostsActivation, String> {
    let conn = db_conn()?;
    let (profile_name, content) = load_action_target_with_conn(&conn, id)?
        .ok_or_else(|| format!("Hosts 配置不存在: id={id}"))?;
    activate_hosts_profile(&conn, &profile_name, &content, EnabledProfile::Id(id))
}

/// 面板与任务区使用的配置摘要：按启用状态与手动排序返回（与面板列表一致）。
pub(crate) fn list_profile_summaries() -> Result<Vec<(i64, String, bool)>, String> {
    let conn = db_conn()?;
    let mut stmt = conn
        .prepare("SELECT id, name, enabled FROM hosts_profiles ORDER BY enabled DESC, sort_order ASC, id ASC")
        .map_err(|e| format!("prepare hosts summaries failed: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)? == 1,
            ))
        })
        .map_err(|e| format!("query hosts summaries failed: {e}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("read hosts summaries failed: {e}"))
}

fn activate_hosts_profile(
    conn: &Connection,
    profile_name: &str,
    content: &str,
    enabled_profile: EnabledProfile<'_>,
) -> Result<HostsActivation, String> {
    validate_hosts_activation_content(content)?;
    let backup_dir = get_data_dir()?.join("hosts-backups");
    fs::create_dir_all(&backup_dir).map_err(|e| format!("create backup dir failed: {e}"))?;
    let original =
        fs::read_to_string(system_hosts_path()).map_err(|e| format!("read hosts failed: {e}"))?;
    let stamp = Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
    let safe_name = sanitize_filename(profile_name);
    let backup_path = backup_dir.join(format!("{stamp}-{safe_name}.hosts.bak"));
    fs::write(&backup_path, original).map_err(|e| format!("write backup failed: {e}"))?;
    write_hosts_file(content)?;
    let actual = fs::read_to_string(system_hosts_path())
        .map_err(|e| format!("verify hosts write failed: {e}"))?;
    if !normalized_hosts_content_matches(&actual, content) {
        return Err("hosts 文件写入后校验失败".into());
    }
    // 在清零启用标记前记录「上一个配置」，作为互切/切回的目标。
    let previous_enabled: Option<String> = conn
        .query_row(
            "SELECT name FROM hosts_profiles WHERE enabled = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("read previous enabled profile failed: {e}"))?;
    if should_record_last_profile(previous_enabled.as_deref(), profile_name) {
        set_last_profile_with_conn(conn, previous_enabled.as_deref().expect("checked above"))?;
    }
    conn.execute("UPDATE hosts_profiles SET enabled = 0", [])
        .map_err(|e| format!("disable previous profiles failed: {e}"))?;
    match enabled_profile {
        EnabledProfile::Id(id) => conn.execute(
            "UPDATE hosts_profiles SET enabled = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            [id],
        ),
        EnabledProfile::Name(name) => conn.execute(
            "UPDATE hosts_profiles SET enabled = 1, updated_at = CURRENT_TIMESTAMP WHERE name = ?1",
            [name],
        ),
    }
    .map_err(|e| format!("mark profile enabled failed: {e}"))?;
    Ok(HostsActivation {
        backup_path,
        digest: format!("{:x}", md5::compute(content.as_bytes())),
    })
}

/// Accepts { "ids": [3, 1, 2] } — new display order of profile IDs.
fn hosts_reorder(payload: &Value) -> Result<Value, String> {
    let ids = payload["ids"].as_array().ok_or("ids must be an array")?;
    let conn = db_conn()?;
    for (idx, id_val) in ids.iter().enumerate() {
        let id = id_val.as_i64().ok_or("each id must be an integer")?;
        conn.execute(
            "UPDATE hosts_profiles SET sort_order = ?1 WHERE id = ?2",
            params![idx as i64, id],
        )
        .map_err(|e| format!("update sort_order failed: {e}"))?;
    }
    Ok(json!({"ok": true}))
}

pub(crate) fn system_hosts_path() -> PathBuf {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    PathBuf::from(system_root)
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts")
}

/// Try direct write first; on PermissionDenied, trigger UAC elevation via PowerShell.
fn write_hosts_file(content: &str) -> Result<(), String> {
    let path = system_hosts_path();

    match fs::write(&path, content.as_bytes()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            elevated_write_hosts(content)?;
            // Verify the elevated write actually succeeded
            let actual =
                fs::read_to_string(&path).map_err(|e| format!("verify hosts write failed: {e}"))?;
            let content_normalized = content.replace('\r', "");
            let actual_normalized = actual.replace('\r', "");
            if actual_normalized != content_normalized {
                return Err("hosts 文件未被更新，UAC 提权可能被取消".into());
            }
            Ok(())
        }
        Err(e) => Err(format!("write hosts failed: {e}")),
    }
}

/// Write hosts via UAC-elevated PowerShell process.
/// 1. Save content to a temp file in .lazycat/
/// 2. Generate a .ps1 script that copies temp -> hosts
/// 3. Launch it elevated via `Start-Process -Verb RunAs`
///
/// Temp filenames carry a `<pid>-<ms>` nonce so that concurrent activations
/// (e.g. Spotlight + the panel firing at the same instant) don't trample each
/// other's pending state.
fn elevated_write_hosts(content: &str) -> Result<(), String> {
    let data_dir = get_data_dir()?;
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let temp_path = data_dir.join(format!("hosts-pending-{nonce}.tmp"));
    let script_path = data_dir.join(format!("hosts-elevate-{nonce}.ps1"));
    let vbs_path = data_dir.join(format!("hosts-elevate-{nonce}.vbs"));
    let marker_path = data_dir.join(format!("hosts-elevate-{nonce}.marker"));
    let hosts = system_hosts_path();

    fs::write(&temp_path, content).map_err(|e| format!("write temp file failed: {e}"))?;

    // PS1 script: 直接执行复制操作（假设已经是管理员）
    let temp_path_escaped = temp_path.to_string_lossy().to_string().replace("'", "''");
    let host_path_escaped = hosts.to_string_lossy().to_string().replace("'", "''");
    let marker_path_escaped = marker_path.to_string_lossy().to_string().replace("'", "''");

    let ps1 = format!(
        r#"Write-Host "执行复制..."
try {{
    Copy-Item -LiteralPath '{temp}' -Destination '{host}' -Force
    New-Item -ItemType File -Path '{marker}' -Force | Out-Null
    Remove-Item -LiteralPath '{temp}' -Force -ErrorAction SilentlyContinue
    Write-Host "复制成功"
    exit 0
}} catch {{
    Write-Host "复制失败: $_"
    exit 1
}}"#,
        temp = temp_path_escaped,
        host = host_path_escaped,
        marker = marker_path_escaped,
    );
    fs::write(&script_path, &ps1).map_err(|e| format!("write elevate script failed: {e}"))?;

    // 创建 VBScript 来启动提权的 PowerShell
    let vbs_content = format!(
        r#"Set UAC = CreateObject("Shell.Application")
UAC.ShellExecute "powershell.exe", "-NoProfile -ExecutionPolicy Bypass -File ""{}""", "", "runas", 1
Set UAC = Nothing"#,
        script_path.to_string_lossy()
    );
    fs::write(&vbs_path, vbs_content).map_err(|e| format!("write vbs script failed: {e}"))?;

    // 启动 VBScript，它会显示 UAC 对话框
    let vbs_path_str = vbs_path.to_string_lossy().to_string();
    let _status = Command::new("wscript")
        .arg(&vbs_path_str)
        .status()
        .map_err(|e| format!("launch VBS failed: {e}"))?;

    // VBS 是非阻塞的，必须轮询等待结果。10 秒足够覆盖 UAC 弹窗 + Copy-Item
    // 的常见耗时；用户拒绝 UAC 时这里会快速失败。
    let max_attempts = 10;
    let mut attempts = 0;
    let mut success = false;

    let content_normalized = content.replace('\r', "");

    while attempts < max_attempts {
        std::thread::sleep(std::time::Duration::from_secs(1));

        if marker_path.exists() {
            success = true;
            break;
        }

        if let Ok(current_content) = fs::read_to_string(&hosts) {
            let current_normalized = current_content.replace('\r', "");
            if content_normalized == current_normalized {
                success = true;
                break;
            }
        }

        attempts += 1;
    }

    // 清理所有临时文件（无论成功失败）
    let _ = fs::remove_file(&vbs_path);
    let _ = fs::remove_file(&script_path);
    let _ = fs::remove_file(&marker_path);
    let _ = fs::remove_file(&temp_path);

    if !success {
        // 最终验证：可能 marker 在我们检查后才被创建，再读一次 hosts 兜底
        let verify_content = fs::read_to_string(&hosts).unwrap_or_default();
        let verify_normalized = verify_content.replace('\r', "");
        if verify_normalized != content_normalized {
            return Err("hosts 文件未被更新，UAC 提权可能被取消".into());
        }
    }

    Ok(())
}

fn hosts_read_system() -> Result<Value, String> {
    let content = fs::read_to_string(system_hosts_path())
        .map_err(|e| format!("read system hosts failed: {e}"))?;
    Ok(json!({ "content": content }))
}

fn hosts_admin_check() -> Result<Value, String> {
    let path = system_hosts_path();
    let can_write = fs::OpenOptions::new().write(true).open(&path).is_ok();
    Ok(json!({ "canWrite": can_write }))
}

fn hosts_backup_list() -> Result<Value, String> {
    let backup_dir = get_data_dir()?.join("hosts-backups");
    if !backup_dir.exists() {
        return Ok(json!([]));
    }
    let mut entries: Vec<Value> = Vec::new();
    let read = fs::read_dir(&backup_dir).map_err(|e| format!("read backup dir failed: {e}"))?;
    for entry in read {
        let entry = entry.map_err(|e| format!("read dir entry failed: {e}"))?;
        let path = entry.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !name.ends_with(".bak") {
            continue;
        }
        let meta = fs::metadata(&path).map_err(|e| format!("read file metadata failed: {e}"))?;
        let size = meta.len();
        let modified = meta
            .modified()
            .map(|t| {
                let dt: chrono::DateTime<Local> = t.into();
                dt.format("%Y-%m-%d %H:%M:%S").to_string()
            })
            .unwrap_or_default();
        entries.push(json!({
            "filename": name,
            "size": size,
            "modifiedAt": modified,
        }));
    }
    entries.sort_by(|a, b| {
        let ma = a["modifiedAt"].as_str().unwrap_or("");
        let mb = b["modifiedAt"].as_str().unwrap_or("");
        mb.cmp(ma)
    });
    Ok(Value::Array(entries))
}

fn hosts_backup_restore(payload: &Value) -> Result<Value, String> {
    let filename = payload["filename"].as_str().unwrap_or_default();
    if filename.is_empty() {
        return Err("backup filename is empty".into());
    }
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err("invalid backup filename".into());
    }
    let backup_dir = get_data_dir()?.join("hosts-backups");
    let backup_path = backup_dir.join(filename);
    if !is_inside(&backup_dir, &backup_path) || !backup_path.exists() {
        return Err("backup file not found".into());
    }
    let backup_content =
        fs::read_to_string(&backup_path).map_err(|e| format!("read backup file failed: {e}"))?;

    let current = fs::read_to_string(system_hosts_path())
        .map_err(|e| format!("read current hosts failed: {e}"))?;
    fs::create_dir_all(&backup_dir).map_err(|e| format!("create backup dir failed: {e}"))?;
    let stamp = Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
    let pre_restore_name = format!("{stamp}-pre-restore.hosts.bak");
    fs::write(backup_dir.join(&pre_restore_name), current)
        .map_err(|e| format!("write pre-restore backup failed: {e}"))?;

    write_hosts_file(&backup_content)?;

    // System hosts is now arbitrary backup content; any "enabled" flag in the
    // profile table no longer reflects reality. Clear it so the UI doesn't
    // mislead users into thinking some profile is still active.
    let conn = db_conn()?;
    conn.execute("UPDATE hosts_profiles SET enabled = 0", [])
        .map_err(|e| format!("clear enabled flag failed: {e}"))?;

    Ok(json!({ "ok": true, "restoredFrom": filename }))
}

fn hosts_backup_delete(payload: &Value) -> Result<Value, String> {
    let filename = payload["filename"].as_str().unwrap_or_default();
    if filename.is_empty() {
        return Err("backup filename is empty".into());
    }
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err("invalid backup filename".into());
    }
    let backup_dir = get_data_dir()?.join("hosts-backups");
    let backup_path = backup_dir.join(filename);
    if !is_inside(&backup_dir, &backup_path) || !backup_path.exists() {
        return Err("backup file not found".into());
    }
    fs::remove_file(&backup_path).map_err(|e| format!("remove backup failed: {e}"))?;
    Ok(json!({ "ok": true }))
}

/// Replace characters illegal in Windows filenames with `_`, trim trailing
/// dots/whitespace (also illegal), and cap to 80 chars to leave room for the
/// timestamp prefix and `.hosts.bak` suffix.
fn sanitize_filename(name: &str) -> String {
    const INVALID: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = name
        .chars()
        .map(|c| {
            if INVALID.contains(&c) || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        return "unnamed".to_string();
    }
    trimmed.chars().take(80).collect()
}

/// Canonicalised containment check — guards against symlink/junction escapes
/// in addition to literal `..` segments.
fn is_inside(parent: &Path, child: &Path) -> bool {
    let parent_canon = fs::canonicalize(parent).ok();
    let child_canon = fs::canonicalize(child).ok();
    match (parent_canon, child_canon) {
        (Some(p), Some(c)) => c.starts_with(&p),
        // Fallback to literal prefix check if either path can't be resolved
        // (e.g. file doesn't exist yet on the canonicalise call site).
        _ => child.starts_with(parent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn toggle_title_combines_current_and_previous_profile() {
        assert_eq!(
            toggle_entry_title(Some("本地开发"), Some("测试环境")).as_deref(),
            Some("当前：本地开发 切到：测试环境")
        );
    }

    #[test]
    fn toggle_title_marks_missing_current_profile_as_unset() {
        assert_eq!(
            toggle_entry_title(None, Some("测试环境")).as_deref(),
            Some("当前：未设置 切到：测试环境")
        );
    }

    #[test]
    fn toggle_title_is_hidden_without_previous_profile() {
        assert_eq!(toggle_entry_title(Some("本地开发"), None), None);
    }

    #[test]
    fn toggle_title_is_hidden_when_previous_equals_current() {
        assert_eq!(toggle_entry_title(Some("本地开发"), Some("本地开发")), None);
    }

    #[test]
    fn save_empty_name_should_fail() {
        let err = execute("save", &json!({ "name": "", "content": "" })).expect_err("empty name");
        assert!(err.contains("hosts profile name is empty"));
    }

    #[test]
    fn backup_restore_empty_filename_should_fail() {
        let err = execute("backup_restore", &json!({ "filename": "" })).expect_err("must fail");
        assert!(err.contains("backup filename is empty"));
    }

    #[test]
    fn backup_delete_empty_filename_should_fail() {
        let err = execute("backup_delete", &json!({ "filename": "" })).expect_err("must fail");
        assert!(err.contains("backup filename is empty"));
    }

    #[test]
    fn backup_delete_rejects_path_traversal() {
        for bad in ["../escape", "sub/dir", "..\\escape", "dir\\file"] {
            let err = execute("backup_delete", &json!({ "filename": bad })).expect_err("must fail");
            assert!(
                err.contains("invalid backup filename"),
                "{bad} expected reject"
            );
        }
    }

    #[test]
    fn delete_empty_name_should_fail() {
        let err = execute("delete", &json!({ "name": "" })).expect_err("empty name");
        assert!(err.contains("hosts profile name is empty"));
    }

    #[test]
    fn sanitize_filename_replaces_invalid_chars() {
        assert_eq!(sanitize_filename("a/b\\c:d*e"), "a_b_c_d_e");
        assert_eq!(sanitize_filename("hello<world>"), "hello_world_");
        assert_eq!(sanitize_filename("\"quoted\""), "_quoted_");
    }

    #[test]
    fn sanitize_filename_handles_empty_and_dots() {
        assert_eq!(sanitize_filename(""), "unnamed");
        assert_eq!(sanitize_filename("   "), "unnamed");
        assert_eq!(sanitize_filename("trailing..."), "trailing");
        assert_eq!(sanitize_filename("  leading"), "leading");
    }

    #[test]
    fn sanitize_filename_caps_length() {
        let long = "a".repeat(200);
        assert_eq!(sanitize_filename(&long).chars().count(), 80);
    }

    #[test]
    fn normalized_hosts_content_detects_already_satisfied_target() {
        assert!(normalized_hosts_content_matches(
            "127.0.0.1 localhost\r\n::1 localhost\r\n",
            "127.0.0.1 localhost\n::1 localhost\n",
        ));
        assert!(!normalized_hosts_content_matches(
            "127.0.0.1 localhost\r\n",
            "127.0.0.1 api.local\n",
        ));
    }

    #[test]
    fn shared_hosts_activation_rejects_empty_content_before_side_effects() {
        assert_eq!(
            validate_hosts_activation_content("").unwrap_err(),
            "Hosts profile content is empty."
        );
    }

    #[test]
    fn last_profile_recording_skips_reactivating_same_profile() {
        // 激活 B（当前为 A）→ 记录 A 为切回目标
        assert!(should_record_last_profile(Some("A"), "B"));
        // 重复激活当前配置 → 不覆盖切回目标
        assert!(!should_record_last_profile(Some("A"), "A"));
        // 无当前配置（如恢复备份后）→ 保留既有切回目标
        assert!(!should_record_last_profile(None, "B"));
    }
}
