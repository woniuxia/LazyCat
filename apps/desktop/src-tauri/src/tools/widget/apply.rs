//! `tool:widget:apply` —— 推数据给挂件
//!
//! 重构后职责精简：
//! 1. 拉 dashboard_data
//! 2. 注入 privacyMask 标记
//! 3. 算内容 hash（force=false 命中跳过）
//! 4. ensure 挂件存在（失败不阻塞）
//! 5. emit 挂件颜色模式与仪表盘数据事件
//! 6. 写 state.last_rendered_at
//!
//! 不再做：CapturePreview / 图像合成 / canvas-ready 握手 / hidden WebView 重建。

use std::time::Instant;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::events::{EVENT_WIDGET_COLOR_MODE, EVENT_WIDGET_DASHBOARD_DATA};
use crate::tools::widget::{config, dashboard_logic, data, session, widget};

/// `tool:widget:apply` 入口；force=true 跳过 hash 去重。
pub fn apply(app: &AppHandle) -> Result<Value, String> {
    apply_with_force(app, true)
}

/// 调度 / 事件驱动入口；force=false 启用内容 hash 去重。
pub fn apply_with_force(app: &AppHandle, force: bool) -> Result<Value, String> {
    let start = Instant::now();
    eprintln!("[widget] apply: enter (force={force})");

    // 0. 快速路径：已禁用时跳过，防御 TOCTOU 竞态
    //    （scheduler / events 在 should_skip 之后到进入本函数之间，用户可能已 disable）
    let cfg = config::read_config();
    if !cfg.enabled {
        eprintln!("[widget] apply: skipped (disabled)");
        return Ok(json!({
            "ok": true,
            "skipped": true,
            "reason": "disabled",
            "elapsedMs": start.elapsed().as_millis() as u64,
        }));
    }

    // 1. 数据
    let dashboard = data::dashboard_data(&Value::Null)?;

    // 2. 解析 privacy 状态（含到期清零）
    let privacy_mask = resolve_privacy_mask(&cfg);

    // 3. 内容 hash
    let todo_list_value: Vec<Value> = dashboard
        .get("todoList")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let hot_tools_value: Vec<Value> = dashboard
        .get("hotTools")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let ext_fixed = dashboard
        .get("extensionFixedTools")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let ext_limit = dashboard
        .get("extensionHotToolsLimit")
        .and_then(|v| v.as_i64())
        .unwrap_or(3);
    let total_count = dashboard
        .get("todoTotalCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(todo_list_value.len() as u64);
    let input_hash = compute_input_hash(
        &todo_list_value,
        &hot_tools_value,
        &ext_fixed,
        ext_limit,
        privacy_mask,
        total_count,
    );
    let prev_hash = session::session().input_hash();
    if !force && input_hash != 0 && input_hash == prev_hash {
        eprintln!("[widget] apply: skipped (no-change, hash={input_hash:#x})");
        return Ok(json!({
            "ok": true,
            "skipped": true,
            "reason": "no-change",
            "elapsedMs": start.elapsed().as_millis() as u64,
        }));
    }

    // 4. 确保挂件存在（失败仅 log，不阻塞数据推送——下次 apply 自然重试）
    eprintln!("[widget] apply: ensuring widget window");
    if let Err(e) = widget::ensure(app) {
        eprintln!("[widget] apply: widget ensure failed: {e}");
    }

    // 5. 注入 privacyMask 标记
    let mut dashboard_emit = dashboard;
    if let Some(obj) = dashboard_emit.as_object_mut() {
        obj.insert("privacyMask".into(), Value::Bool(privacy_mask));
    }

    // 6. 推送
    //    color-mode 固定 "dark"（浅玻璃蒙层 + 深色字）：挂件背景透明，
    //    深色字在多数壁纸上对比度都可接受，且不依赖 base 壁纸采样。
    //    未来可让用户在面板里切换 light / dark / auto。
    if let Err(e) = app.emit(EVENT_WIDGET_COLOR_MODE, "dark") {
        eprintln!("[widget] apply: emit color-mode failed: {e}");
    }
    app.emit(EVENT_WIDGET_DASHBOARD_DATA, &dashboard_emit)
        .map_err(|e| format!("emit dashboard-data failed: {e}"))?;

    // 7. 写状态
    session::session().update_last_rendered();

    if input_hash != 0 {
        session::session().store_input_hash(input_hash);
    }

    let elapsed = start.elapsed().as_millis() as u64;
    eprintln!("[widget] apply: done in {elapsed}ms");
    Ok(json!({
        "ok": true,
        "skipped": false,
        "elapsedMs": elapsed,
        "privacyMask": privacy_mask,
    }))
}

// ── 内部 ──────────────────────────────────────────

/// 判定当前是否处于敏感模式；过期则同步写回 widget.privacy_mask=false +
/// 清空 widget.privacy_mask_until。
fn resolve_privacy_mask(cfg: &config::WidgetConfig) -> bool {
    if !cfg.privacy_mask {
        return false;
    }
    let Some(until) = cfg.privacy_mask_until.as_deref() else {
        return true;
    };
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(until) else {
        return true;
    };
    if chrono::Utc::now() <= dt.with_timezone(&chrono::Utc) {
        return true;
    }
    if let Err(e) = config::set_string(config::KEY_PRIVACY_MASK, "false") {
        eprintln!("[widget] auto-clear privacy_mask failed: {e}");
    }
    if let Err(e) = config::set_string(config::KEY_PRIVACY_MASK_UNTIL, "") {
        eprintln!("[widget] auto-clear privacy_mask_until failed: {e}");
    }
    false
}

/// 内容哈希：dashboard（去掉 generatedAt 时间戳）+ hotTools + extension 配置 + privacy_mask + total_count。
/// 0 → 1 避免与 sentinel 冲突。
fn compute_input_hash(
    todo_list: &[Value],
    hot_tools: &[Value],
    ext_fixed: &[Value],
    ext_limit: i64,
    privacy_mask: bool,
    total_count: u64,
) -> u64 {
    let dashboard_hex = dashboard_logic::compute_dashboard_hash(todo_list);

    let mut hasher = blake3::Hasher::new();
    hasher.update(dashboard_hex.as_bytes());
    hasher.update(b"|");
    hasher.update(if privacy_mask { b"1" } else { b"0" });
    hasher.update(b"|");
    hasher.update(
        serde_json::to_string(hot_tools)
            .unwrap_or_default()
            .as_bytes(),
    );
    hasher.update(b"|");
    hasher.update(
        serde_json::to_string(ext_fixed)
            .unwrap_or_default()
            .as_bytes(),
    );
    hasher.update(b"|");
    hasher.update(ext_limit.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(total_count.to_string().as_bytes());

    let bytes = hasher.finalize();
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&bytes.as_bytes()[..8]);
    let result = u64::from_le_bytes(buf);
    if result == 0 {
        1
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_stable_for_same_input() {
        let todos = vec![json!({ "id": "todo:1", "title": "x" })];
        let hot = vec![json!({ "id": "inbox", "count": 3 })];
        let ext = vec![json!("todo"), json!("inbox")];
        let a = compute_input_hash(&todos, &hot, &ext, 3, false, 1);
        let b = compute_input_hash(&todos, &hot, &ext, 3, false, 1);
        assert_eq!(a, b);
    }

    #[test]
    fn hash_changes_with_todo_list() {
        let h1 = compute_input_hash(&[json!({ "id": "a" })], &[], &[], 3, false, 1);
        let h2 = compute_input_hash(&[json!({ "id": "b" })], &[], &[], 3, false, 1);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_changes_with_privacy_mask() {
        let h1 = compute_input_hash(&[], &[], &[], 3, false, 0);
        let h2 = compute_input_hash(&[], &[], &[], 3, true, 0);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_changes_with_hot_tools() {
        let h1 = compute_input_hash(&[], &[json!({ "id": "todo" })], &[], 3, false, 0);
        let h2 = compute_input_hash(&[], &[json!({ "id": "inbox" })], &[], 3, false, 0);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_changes_with_extension_fixed_tools() {
        let h1 = compute_input_hash(&[], &[], &[json!("todo")], 3, false, 0);
        let h2 = compute_input_hash(&[], &[], &[json!("todo"), json!("inbox")], 3, false, 0);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_changes_with_extension_hot_tools_limit() {
        let h1 = compute_input_hash(&[], &[], &[], 3, false, 0);
        let h2 = compute_input_hash(&[], &[], &[], 5, false, 0);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_changes_with_total_count() {
        let todos = vec![json!({ "id": "a" })];
        let h1 = compute_input_hash(&todos, &[], &[], 3, false, 1);
        let h2 = compute_input_hash(&todos, &[], &[], 3, false, 200);
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_never_returns_sentinel_zero() {
        let h = compute_input_hash(&[], &[], &[], 3, false, 0);
        assert_ne!(h, 0);
    }
}
