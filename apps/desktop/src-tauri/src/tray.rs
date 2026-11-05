//! 托盘图标与动态菜单。
//!
//! 菜单结构：显示 / [Hosts 配置 ▸] / [当前：X 切到：Y] / 退出。Hosts 子菜单包含全部
//! 配置（当前配置勾选并禁用），底部为「打开 Hosts 工具」；根级「当前：X 切到：Y」是
//! 一键切回上一配置的快捷项，没有可切回目标（无上一条、上一条即当前或已删除）时隐藏。
//! Hosts 配置或激活状态变化后整体重建菜单；Hosts 菜单项构建失败时降级为基础菜单并记录诊断信息。

use serde_json::json;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_notification::NotificationExt;

use crate::events::{
    EVENT_HOSTS_APPLIED, EVENT_HOSTS_APPLY_FAILED, EVENT_MAIN_WINDOW_TOGGLE,
};
use crate::tools;
use crate::window_manager;

const TRAY_ID: &str = "main-tray";
const HOSTS_PROFILE_PREFIX: &str = "hosts-profile:";
const HOSTS_NOTIFICATION_TITLE: &str = "LazyCat";

pub(crate) fn init_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let menu = match build_menu(app) {
        Ok(menu) => menu,
        Err(error) => return Err(error.into()),
    };
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().expect("app icon missing").clone())
        .menu(&menu)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                window_manager::handle_main_window_shortcut(app, "toggle");
            }
        })
        .build(app)?;
    Ok(())
}

/// 配置或激活状态变化后重建托盘菜单；调度到主线程执行，失败仅记录，不阻塞调用方。
pub(crate) fn rebuild_hosts_menu(app: &AppHandle) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id(TRAY_ID) else {
            eprintln!("[tray] rebuild hosts menu failed: tray icon not initialized");
            return;
        };
        match build_menu(&handle) {
            Ok(menu) => {
                if let Err(error) = tray.set_menu(Some(menu)) {
                    eprintln!("[tray] set tray menu failed: {error}");
                }
            }
            Err(error) => eprintln!("[tray] rebuild hosts menu failed: {error}"),
        }
    }) {
        eprintln!("[tray] schedule hosts menu rebuild failed: {error}");
    }
}

fn build_menu(app: &AppHandle) -> Result<Menu<Wry>, String> {
    let show_item = MenuItem::with_id(app, "show", "显示", true, None::<&str>)
        .map_err(|error| format!("create tray show item failed: {error}"))?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)
        .map_err(|error| format!("create tray quit item failed: {error}"))?;

    let profiles = match tools::hosts::list_profile_summaries() {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("[tray] read hosts profiles failed: {error}");
            Vec::new()
        }
    };
    let hosts_submenu = if profiles.is_empty() {
        None
    } else {
        match build_hosts_submenu(app, &profiles) {
            Ok(submenu) => Some(submenu),
            Err(error) => {
                eprintln!("[tray] build hosts submenu failed: {error}");
                None
            }
        }
    };
    let hosts_toggle_item = match build_hosts_toggle_item(app, &profiles) {
        Ok(item) => item,
        Err(error) => {
            eprintln!("[tray] build hosts toggle item failed: {error}");
            None
        }
    };

    let mut items: Vec<&dyn IsMenuItem<Wry>> = vec![&show_item];
    if let Some(submenu) = &hosts_submenu {
        items.push(submenu);
    }
    if let Some(item) = &hosts_toggle_item {
        items.push(item);
    }
    items.push(&quit_item);
    Menu::with_items(app, &items).map_err(|error| format!("create tray menu failed: {error}"))
}

/// 根级「当前：X 切到：Y」快捷项：一键切回上一个使用过的配置；无可切回目标时隐藏。
fn build_hosts_toggle_item(
    app: &AppHandle,
    profiles: &[(i64, String, bool)],
) -> Result<Option<MenuItem<Wry>>, String> {
    if profiles.is_empty() {
        return Ok(None);
    }
    let current_name = profiles
        .iter()
        .find(|(_, _, enabled)| *enabled)
        .map(|(_, name, _)| name.as_str());
    let last_name = match tools::hosts::get_last_profile_name() {
        Ok(name) => name,
        Err(error) => {
            eprintln!("[tray] read last hosts profile failed: {error}");
            None
        }
    };
    let Some(label) = toggle_item_label(current_name, last_name.as_deref()) else {
        return Ok(None);
    };
    MenuItem::with_id(app, "hosts-toggle-last", label, true, None::<&str>)
        .map(Some)
        .map_err(|error| format!("create hosts toggle item failed: {error}"))
}

/// 根级快捷项的可见文案；无上一条配置或上一条即当前配置时不展示该项。
fn toggle_item_label(current: Option<&str>, last: Option<&str>) -> Option<String> {
    let last = last?;
    if current == Some(last) {
        return None;
    }
    Some(format!(
        "当前：{} 切到：{last}",
        current.unwrap_or("未设置")
    ))
}

fn build_hosts_submenu(
    app: &AppHandle,
    profiles: &[(i64, String, bool)],
) -> Result<Submenu<Wry>, String> {
    let mut items: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
    for (id, name, enabled) in profiles {
        let item = CheckMenuItem::with_id(
            app,
            format!("{HOSTS_PROFILE_PREFIX}{id}"),
            name,
            !enabled,
            *enabled,
            None::<&str>,
        )
        .map_err(|error| format!("create hosts profile item failed: {error}"))?;
        items.push(Box::new(item));
    }
    items.push(Box::new(separator(app)?));
    let open_item = MenuItem::with_id(app, "hosts-open-tool", "打开 Hosts 工具", true, None::<&str>)
        .map_err(|error| format!("create hosts open item failed: {error}"))?;
    items.push(Box::new(open_item));

    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|item| item.as_ref()).collect();
    Submenu::with_items(app, "Hosts 配置", true, &refs)
        .map_err(|error| format!("create hosts submenu failed: {error}"))
}

fn separator(app: &AppHandle) -> Result<PredefinedMenuItem<Wry>, String> {
    PredefinedMenuItem::separator(app).map_err(|error| format!("create separator failed: {error}"))
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id.as_ref() {
        "show" => {
            window_manager::reveal_main_window(app);
            if let Some(window) = app.get_webview_window(window_manager::MAIN_WINDOW_LABEL) {
                let _ = window.emit(EVENT_MAIN_WINDOW_TOGGLE, json!({}));
            }
        }
        "quit" => app.exit(0),
        "hosts-open-tool" => {
            if let Err(error) = window_manager::navigate_main_window_to_tool(app, "hosts") {
                eprintln!("[tray] open hosts tool failed: {error}");
            }
        }
        "hosts-toggle-last" => activate_last_from_tray(app),
        id => {
            if let Some(profile_id) = id.strip_prefix(HOSTS_PROFILE_PREFIX) {
                match profile_id.parse::<i64>() {
                    Ok(profile_id) => activate_from_tray(app, profile_id),
                    Err(_) => eprintln!("[tray] invalid hosts profile menu id: {profile_id}"),
                }
            }
        }
    }
}

fn activate_last_from_tray(app: &AppHandle) {
    let last = match tools::hosts::get_last_profile_name() {
        Ok(Some(name)) => name,
        Ok(None) => return,
        Err(error) => {
            eprintln!("[tray] read last hosts profile failed: {error}");
            return;
        }
    };
    match tools::hosts::find_profile_id_by_name(&last) {
        Ok(Some(profile_id)) => activate_from_tray(app, profile_id),
        Ok(None) => eprintln!("[tray] last hosts profile no longer exists: {last}"),
        Err(error) => eprintln!("[tray] resolve last hosts profile failed: {error}"),
    }
}

fn activate_from_tray(app: &AppHandle, profile_id: i64) {
    let display_name = tools::hosts::list_profile_summaries()
        .ok()
        .and_then(|profiles| {
            profiles
                .into_iter()
                .find(|(id, _, _)| *id == profile_id)
                .map(|(_, name, _)| name)
        });

    match tools::hosts::activate_profile_by_id(profile_id) {
        Ok(_) => {
            rebuild_hosts_menu(app);
            let _ = app.emit(
                EVENT_HOSTS_APPLIED,
                json!({ "name": display_name, "source": "tray" }),
            );
            if !main_window_visible(app) {
                notify(
                    app,
                    &format!(
                        "已切换 Hosts 配置：{}",
                        display_name.as_deref().unwrap_or("(未命名)")
                    ),
                );
            }
        }
        Err(error) => {
            let _ = app.emit(
                EVENT_HOSTS_APPLY_FAILED,
                json!({ "name": display_name, "error": error }),
            );
            if !main_window_visible(app) {
                notify(app, &format!("切换 Hosts 配置失败：{error}"));
            }
        }
    }
}

fn main_window_visible(app: &AppHandle) -> bool {
    app.get_webview_window(window_manager::MAIN_WINDOW_LABEL)
        .map(|window| window.is_visible().unwrap_or(false))
        .unwrap_or(false)
}

fn notify(app: &AppHandle, body: &str) {
    if let Err(error) = app
        .notification()
        .builder()
        .title(HOSTS_NOTIFICATION_TITLE)
        .body(body)
        .show()
    {
        eprintln!("[tray] notification failed: {error}; body: {body}");
    }
}

#[cfg(test)]
mod tests {
    use super::toggle_item_label;

    #[test]
    fn toggle_label_combines_current_and_previous_profile() {
        assert_eq!(
            toggle_item_label(Some("本地开发"), Some("测试环境")).as_deref(),
            Some("当前：本地开发 切到：测试环境")
        );
    }

    #[test]
    fn toggle_label_marks_missing_current_profile_as_unset() {
        assert_eq!(
            toggle_item_label(None, Some("测试环境")).as_deref(),
            Some("当前：未设置 切到：测试环境")
        );
    }

    #[test]
    fn toggle_label_is_hidden_without_previous_profile() {
        assert_eq!(toggle_item_label(Some("本地开发"), None), None);
    }

    #[test]
    fn toggle_label_is_hidden_when_previous_equals_current() {
        assert_eq!(toggle_item_label(Some("本地开发"), Some("本地开发")), None);
    }
}
