#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod clipboard;
mod events;
mod global_notification;
#[cfg(windows)]
mod jump_list;
mod reference_card;
mod shortcuts;
mod tools;
mod tray;
mod window_manager;

#[cfg(windows)]
pub(crate) use window_manager::force_foreground;
pub(crate) use window_manager::{
    navigate_main_window_to_tool, navigate_main_window_to_tool_context,
};

use tauri::{
    webview::PageLoadEvent,
    Emitter, Manager,
};
use tauri_plugin_autostart::MacosLauncher;

use events::EVENT_MAIN_WINDOW_TOGGLE;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

use tools::hotkey::HOTKEY_MAPPINGS_DIR;
use tools::regex::REGEX_TEMPLATES_DIR;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
struct ToolRequest {
    request_id: String,
    domain: String,
    action: String,
    payload: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
struct ToolError {
    code: String,
    message: String,
    details: Option<Value>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
struct ToolMeta {
    duration_ms: u128,
    warnings: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
struct ToolResponse {
    request_id: String,
    ok: bool,
    data: Option<Value>,
    error: Option<ToolError>,
    meta: ToolMeta,
}

#[tauri::command]
fn tool_execute(app: tauri::AppHandle, request: ToolRequest) -> ToolResponse {
    let start = Instant::now();
    match tools::execute_tool_with_app(&request.domain, &request.action, &request.payload, &app) {
        Ok(data) => ToolResponse {
            request_id: request.request_id,
            ok: true,
            data: Some(data),
            error: None,
            meta: ToolMeta {
                duration_ms: start.elapsed().as_millis(),
                warnings: None,
            },
        },
        Err(message) => ToolResponse {
            request_id: request.request_id,
            ok: false,
            data: None,
            error: Some(ToolError {
                code: "TOOL_EXECUTION_FAILED".to_string(),
                message,
                details: None,
            }),
            meta: ToolMeta {
                duration_ms: start.elapsed().as_millis(),
                warnings: None,
            },
        },
    }
}

#[tauri::command]
async fn request_forward_preflight(payload: Value) -> Result<Value, ToolError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        tools::request_forward::execute("preflight", &payload)
    })
    .await
    .map_err(|error| {
        let message = tools::request_forward::encode_preflight_task_error(&format!(
            "配置预检任务异常结束: {error}"
        ));
        ToolError {
            code: "REQUEST_FORWARD_PREFLIGHT_TASK_FAILED".to_string(),
            message,
            details: None,
        }
    })?;

    result.map_err(|message| ToolError {
        code: "TOOL_EXECUTION_FAILED".to_string(),
        message,
        details: None,
    })
}

/// 任务区条目点下来的启动请求：浏览器或 Hosts 切回二选一。
#[derive(Clone, Debug, PartialEq, Eq)]
enum LaunchRequest {
    BrowserProfile(ProfileLaunchRequest),
    /// 「切回上一个 Hosts 配置」：目标由 `hosts_last_profile_name` 决定，不随参数传递。
    HostsToggleLast,
}

/// 解析任务区参数。两个分支同时出现时浏览器身份优先；其余情况按普通启动处理。
fn parse_launch_args<I>(args: I) -> Option<LaunchRequest>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();
    if let Some(request) = parse_profile_launch_args(args.iter().cloned()) {
        return Some(LaunchRequest::BrowserProfile(request));
    }
    if args.iter().any(|arg| arg == tools::hosts::HOSTS_TOGGLE_ARGUMENT) {
        return Some(LaunchRequest::HostsToggleLast);
    }
    None
}

/// 任务区条目点下来的启动请求：只带浏览器和 profile 目录。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProfileLaunchRequest {
    browser: String,
    profile_dir: String,
}

/// 解析 `--browser-profile=<edge|chrome> --profile-dir="<目录>"`。
/// 两个参数必须成对出现且值非空，否则返回 None——调用方按普通启动处理，不弹错误框。
fn parse_profile_launch_args<I>(args: I) -> Option<ProfileLaunchRequest>
where
    I: IntoIterator<Item = String>,
{
    let mut browser: Option<String> = None;
    let mut profile_dir: Option<String> = None;
    for arg in args {
        if let Some(value) = arg.strip_prefix("--browser-profile=") {
            browser = Some(value.trim().to_string());
        } else if let Some(value) = arg.strip_prefix("--profile-dir=") {
            profile_dir = Some(value.trim().trim_matches('"').trim().to_string());
        }
    }

    let browser = browser?;
    let profile_dir = profile_dir?;
    if profile_dir.is_empty() || !matches!(browser.as_str(), "edge" | "chrome") {
        eprintln!(
            "[browser-profiles] 忽略无效的任务区启动参数：browser={browser:?} profile-dir={profile_dir:?}"
        );
        return None;
    }
    Some(ProfileLaunchRequest {
        browser,
        profile_dir,
    })
}

fn autostart_minimized_enabled() -> bool {
    let Ok(conn) = tools::helpers::db_conn() else {
        return false;
    };
    let value: Result<String, _> = conn.query_row(
        "SELECT value FROM user_settings WHERE key = ?1",
        ["autostart_minimized"],
        |row| row.get(0),
    );
    matches!(value.as_deref(), Ok("true"))
}

fn main() {
    // 绿色免安装包支持：检测 exe 同级目录下的 WebView2 Fixed Runtime，
    // 设置环境变量让 WebView2Loader.dll 使用本地运行时而非系统安装版本。
    // 必须在 Tauri 初始化之前调用。
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                // 查找 exe 同级的 Microsoft.WebView2.FixedVersionRuntime.* 目录
                if let Ok(entries) = std::fs::read_dir(exe_dir) {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let name_str = name.to_string_lossy();
                        if name_str.starts_with("Microsoft.WebView2.FixedVersionRuntime.")
                            && entry.path().is_dir()
                        {
                            unsafe {
                                std::env::set_var(
                                    "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
                                    entry.path(),
                                );
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    let cold_start_launch = parse_launch_args(std::env::args());
    let is_cold_start_launch = cold_start_launch.is_some();

    let mut builder = tauri::Builder::default();
    #[cfg(windows)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // 任务区条目：只执行目标动作，不碰主窗口、不给成功反馈。
            match parse_launch_args(args) {
                Some(LaunchRequest::BrowserProfile(request)) => {
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        if let Err(message) = tools::browser_profiles::launch_from_taskbar(
                            &request.browser,
                            &request.profile_dir,
                        ) {
                            tools::browser_profiles::report_taskbar_launch_failure(&handle, &message);
                        }
                    });
                    return;
                }
                Some(LaunchRequest::HostsToggleLast) => {
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        if let Err(message) = tools::hosts::toggle_last_from_jump_list(&handle) {
                            tools::hosts::report_toggle_failure(&handle, &message);
                        }
                    });
                    return;
                }
                None => {}
            }
            window_manager::reveal_main_window(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit(EVENT_MAIN_WINDOW_TOGGLE, json!({}));
            }
        }));
    }

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .on_page_load(|webview, payload| {
            if let PageLoadEvent::Finished = payload.event() {
                if let Some(title) = window_manager::expected_window_title(webview.window().label())
                {
                    // 绿色包在 Win10 + WebView2 下可能把 HTML 标题里的中文解错，
                    // 这里在页面加载完成后强制回写原生标题，绕开错误同步链路。
                    let _ = webview.window().set_title(title);
                }
            }
        })
        .setup(move |app| {
            match tools::helpers::get_data_dir() {
                Ok(data_dir) => {
                    let connection = tools::helpers::db_conn();
                    let mut project_exists = |project_id| match &connection {
                        Ok(connection) => connection
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM release_package_projects WHERE id=?1)",
                                [project_id],
                                |row| row.get::<_, bool>(0),
                            )
                            .map_err(|error| error.to_string()),
                        Err(error) => Err(error.clone()),
                    };
                    for warning in tools::release_package_log::initialize_with_project_check(
                        &data_dir.join("release-package-logs"),
                        &mut project_exists,
                    ) {
                        eprintln!("release package log startup reconciliation failed: {warning}");
                    }
                }
                Err(error) => eprintln!("release package log data directory failed: {error}"),
            }
            tools::request_forward::initialize_manager().map_err(std::io::Error::other)?;
            std::thread::spawn(
                || match tools::request_forward::restore_auto_start_rules() {
                    Ok(results) => {
                        for result in results.into_iter().filter(|result| !result.ok) {
                            eprintln!(
                                "request-forward restore failed for rule {}: {}",
                                result.rule_id,
                                result.error.as_deref().unwrap_or("未知错误")
                            );
                        }
                    }
                    Err(error) => eprintln!("request-forward restore failed: {error}"),
                },
            );

            // 允许附件目录通过 asset:// 协议访问，覆盖默认目录与用户自定义数据目录两种场景
            if let Ok(dir) = tools::helpers::get_attachments_dir() {
                if let Err(e) = app.asset_protocol_scope().allow_directory(&dir, true) {
                    eprintln!("allow attachments dir failed: {e}");
                }
            }

            // 初始化正则模板目录
            let regex_dir = {
                let rd = app
                    .path()
                    .resource_dir()
                    .ok()
                    .map(|d| d.join("regex-library"));
                if rd
                    .as_ref()
                    .is_some_and(|d| d.join("templates.json").exists())
                {
                    rd.unwrap()
                } else {
                    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../../resources/regex-library");
                    std::fs::canonicalize(&dev).unwrap_or(dev)
                }
            };
            let _ = REGEX_TEMPLATES_DIR.set(regex_dir);

            // 初始化热键映射目录
            let hotkey_dir = {
                let rd = app
                    .path()
                    .resource_dir()
                    .ok()
                    .map(|d| d.join("hotkey-library"));
                if rd
                    .as_ref()
                    .is_some_and(|d| d.join("app-hotkey-mappings.json").exists())
                {
                    rd.unwrap()
                } else {
                    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../../resources/hotkey-library");
                    std::fs::canonicalize(&dev).unwrap_or(dev)
                }
            };
            let _ = HOTKEY_MAPPINGS_DIR.set(hotkey_dir);

            // 检查是否为开机自启动且用户设置了启动时最小化
            let args: Vec<String> = std::env::args().collect();
            let is_autostart = args.contains(&"--minimized".to_string());
            let start_hidden = is_autostart && autostart_minimized_enabled();

            if is_cold_start_launch {
                // 任务区条目点下来的冷启动：不建托盘、不起后台线程、不显示主窗口，
                // 启动完在 RunEvent::Ready 里直接退出。
                return Ok(());
            }

            tray::init_tray(app.handle())?;

            // 启动待办调度线程（周期实例生成 + 到期提醒派发）
            background::start_todo_scheduler(app.handle().clone());
            background::start_clipboard_monitor(app.handle().clone());
            tools::vault::start_auto_lock_monitor(app.handle().clone());

            // 跳转列表是 shell 数据，进程退出后仍保留：每次启动重建一次，
            // 否则应用没跑时右键菜单会一直是上次的快照。
            #[cfg(windows)]
            jump_list::request_rebuild();

            // 主窗口在 tauri.conf.json 里声明为不可见，所有该显示的路径都在这里收口，
            // 避免「按配置先显示、再 hide」闪一下。
            if !start_hidden {
                window_manager::reveal_main_window(app.handle());
            }

            // 延迟预创建 spotlight 隐藏窗口，首次呼出仅需 show/focus，避免 WebView 冷启动延迟
            let app_for_preload = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let handle_inner = app_for_preload.clone();
                let _ = app_for_preload.run_on_main_thread(move || {
                    if handle_inner
                        .get_webview_window(window_manager::SPOTLIGHT_LABEL)
                        .is_some()
                    {
                        return;
                    }
                    let _ = window_manager::build_spotlight_window(&handle_inner);
                });
            });

            Ok(())
        })
        .on_window_event(window_manager::handle_window_event)
        .invoke_handler(tauri::generate_handler![
            tool_execute,
            request_forward_preflight,
            shortcuts::register_hotkey,
            shortcuts::unregister_hotkey,
            shortcuts::register_named_hotkey,
            shortcuts::unregister_named_hotkey,
            shortcuts::pause_all_shortcuts,
            shortcuts::resume_all_shortcuts,
            background::reminder_popup_complete,
            background::reminder_popup_snooze,
            background::follow_up_popup_snooze,
            background::reminder_popup_dismiss,
            global_notification::global_notification_open_tool,
            global_notification::global_notification_open_follow_up,
            window_manager::spotlight_open,
            window_manager::spotlight_pick,
            window_manager::spotlight_close,
            reference_card::reference_card_show,
            reference_card::reference_card_ready,
            tools::access_path_diagnostics::runtime::diagnosis_start,
            tools::access_path_diagnostics::runtime::diagnosis_get,
            tools::access_path_diagnostics::runtime::diagnosis_cancel,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(move |app_handle, event| match &event {
            tauri::RunEvent::Ready => {
                // 冷启动的任务区启动：等事件循环就绪后执行，然后直接退出。
                let Some(request) = cold_start_launch.clone() else {
                    return;
                };
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    let exit_code = match request {
                        LaunchRequest::BrowserProfile(request) => {
                            let result = tools::browser_profiles::launch_from_taskbar(
                                &request.browser,
                                &request.profile_dir,
                            );
                            // 同步重建：后面就要退出进程，异步那一次会被杀掉。
                            #[cfg(windows)]
                            jump_list::rebuild_now();
                            if let Err(message) = &result {
                                tools::browser_profiles::report_taskbar_launch_failure(
                                    &handle, message,
                                );
                            }
                            if result.is_ok() { 0 } else { 1 }
                        }
                        LaunchRequest::HostsToggleLast => {
                            let result = tools::hosts::activate_last_profile();
                            // 同步重建同上：切回后列表里的「上一条」已经变了。
                            #[cfg(windows)]
                            jump_list::rebuild_now();
                            match result {
                                Ok(name) => {
                                    // 冷启动路径没有窗口，成功也必须给通知。
                                    tools::hosts::report_toggle_success(&handle, &name);
                                    0
                                }
                                Err(message) => {
                                    tools::hosts::report_toggle_failure(&handle, &message);
                                    1
                                }
                            }
                        }
                    };
                    handle.exit(exit_code);
                });
            }
            // 应用退出时取消长任务
            tauri::RunEvent::ExitRequested { .. } => {
                tools::release_package_runtime::on_app_exit();
                tools::access_path_diagnostics::runtime::on_app_exit();
                tools::request_forward::on_app_exit();
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn parse_profile_launch_args_reads_both_flags() {
        let parsed = parse_profile_launch_args(args(&[
            "lazycat.exe",
            "--browser-profile=edge",
            "--profile-dir=Profile 1",
        ]))
        .expect("parsed");

        assert_eq!(parsed.browser, "edge");
        assert_eq!(parsed.profile_dir, "Profile 1");
    }

    #[test]
    fn parse_profile_launch_args_requires_both_flags() {
        assert!(parse_profile_launch_args(args(&["--browser-profile=edge"])).is_none());
        assert!(parse_profile_launch_args(args(&["--profile-dir=Default"])).is_none());
    }

    #[test]
    fn parse_profile_launch_args_rejects_unknown_browser_and_empty_dir() {
        assert!(parse_profile_launch_args(args(&[
            "--browser-profile=firefox",
            "--profile-dir=Default"
        ]))
        .is_none());
        assert!(parse_profile_launch_args(args(&[
            "--browser-profile=edge",
            "--profile-dir="
        ]))
        .is_none());
    }

    #[test]
    fn parse_profile_launch_args_tolerates_quoted_values() {
        let parsed = parse_profile_launch_args(args(&[
            "--browser-profile=chrome",
            "--profile-dir=\"Profile 2\"",
        ]))
        .expect("parsed");

        assert_eq!(parsed.profile_dir, "Profile 2");
    }

    #[test]
    fn parse_launch_args_reads_hosts_toggle_flag() {
        assert_eq!(
            parse_launch_args(args(&["lazycat.exe", "--hosts-toggle-last"])),
            Some(LaunchRequest::HostsToggleLast)
        );
    }

    #[test]
    fn parse_launch_args_prefers_browser_profile_over_hosts_toggle() {
        let parsed = parse_launch_args(args(&[
            "lazycat.exe",
            "--hosts-toggle-last",
            "--browser-profile=edge",
            "--profile-dir=Profile 1",
        ]))
        .expect("parsed");

        match parsed {
            LaunchRequest::BrowserProfile(request) => {
                assert_eq!(request.browser, "edge");
                assert_eq!(request.profile_dir, "Profile 1");
            }
            other => panic!("expected browser profile request, got {other:?}"),
        }
    }

    #[test]
    fn parse_launch_args_ignores_plain_startup() {
        assert_eq!(parse_launch_args(args(&["lazycat.exe", "--minimized"])), None);
    }
}
