//! 托盘图标与菜单。
//!
//! 菜单只有「显示 / 退出」两项：Hosts 切换已迁到任务栏跳转列表（见 `jump_list.rs`），
//! 菜单不再随配置变化，因此是静态的，只在初始化时构建一次。
//! 左键单击托盘图标仍然切换主窗口显隐。

use serde_json::json;
use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::events::EVENT_MAIN_WINDOW_TOGGLE;
use crate::window_manager;

const TRAY_ID: &str = "main-tray";

pub(crate) fn init_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let menu = build_menu(app)?;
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

fn build_menu(app: &AppHandle) -> Result<Menu<Wry>, String> {
    let show_item = MenuItem::with_id(app, "show", "显示", true, None::<&str>)
        .map_err(|error| format!("create tray show item failed: {error}"))?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)
        .map_err(|error| format!("create tray quit item failed: {error}"))?;
    Menu::with_items(app, &[&show_item, &quit_item])
        .map_err(|error| format!("create tray menu failed: {error}"))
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
        _ => {}
    }
}
