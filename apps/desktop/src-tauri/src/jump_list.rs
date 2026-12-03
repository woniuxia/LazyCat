//! 任务栏图标的跳转列表「任务」区：浏览器身份 + 最下方一条 Hosts「切回上一个配置」。
//!
//! 设计约束（见 `.scratch/browser-profile-picker/map.md` 与 `docs/adr/0016`、`0017`）：
//!
//! - 用 `AddUserTasks` 而不是 `AppendCategory`：Tasks 条目不可被 pin 或删除，
//!   因此不需要实现 `GetRemovedDestinations`，也不会出现「用户删了条目」后
//!   `AppendCategory` 永久失败的自锁状态。
//! - 全链路不设显式 AppUserModelID：只有这样，用户把 `lazycat.exe` 直接固定到任务栏
//!   才能挂上这个菜单。若将来改成显式 AUMID，安装包与绿色包必须同步改，否则会变成双图标。
//! - 每条任务是一个 `IShellLinkW`：目标为自身 exe、带启动参数、标题走 `PKEY_Title`。
//! - Hosts 只占最后一条（切换上一个配置），不搬全量配置列表，也不放「打开 Hosts 工具」。
//! - 必须在独立的 STA 线程里 `CoInitializeEx` 之后调用，不能放主线程。
//!
//! 菜单是 shell 数据：进程退出后仍然保留，所以应用没在跑时看到的是上次写入的快照。

use std::sync::Mutex;
use std::time::Duration;

use windows::core::{GUID, Interface, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoUninitialize,
    StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::{
    Common::{IObjectArray, IObjectCollection},
    DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
    PropertiesSystem::IPropertyStore, ShellLink,
};

use crate::tools::{browser_profiles, hosts};

/// 任务区的一条任务。宿主是 shell 快捷方式，字段一一对应 `IShellLinkW` 的属性。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JumpListEntry {
    pub title: String,
    pub arguments: String,
    pub icon_path: String,
}

/// `PKEY_Title`（`System.Title`）。`windows` crate 把它放在 `EnhancedStorage` feature 下，
/// 为一个常量引入整个 feature 不划算，这里直接写同样的 PROPERTYKEY。
const PKEY_TITLE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9),
    pid: 2,
};

const REBUILD_ATTEMPTS: usize = 3;
const REBUILD_RETRY_DELAY: Duration = Duration::from_millis(1500);

#[derive(Default)]
struct RebuildState {
    running: bool,
    pending: bool,
}

static REBUILD_STATE: Mutex<RebuildState> = Mutex::new(RebuildState {
    running: false,
    pending: false,
});

/// 串行化真正调用 COM 的那一段：并发 `BeginList` 会互相干扰。
static REBUILD_LOCK: Mutex<()> = Mutex::new(());

fn lock_state() -> std::sync::MutexGuard<'static, RebuildState> {
    REBUILD_STATE.lock().unwrap_or_else(|error| error.into_inner())
}

fn with_rebuild_lock<T>(action: impl FnOnce() -> T) -> T {
    let guard = REBUILD_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let value = action();
    drop(guard);
    value
}

/// 请求重建任务区。多次请求会合并：重建进行中只记一个 pending，跑完再补一次。
pub(crate) fn request_rebuild() {
    {
        let mut state = lock_state();
        if state.running {
            state.pending = true;
            return;
        }
        state.running = true;
    }

    std::thread::spawn(|| loop {
        if let Err(error) = with_rebuild_lock(rebuild_with_retries) {
            // 失败不静默：下一次触发会补做，日志用来定位是 COM 失败还是 shell 占用。
            eprintln!("[jump-list] 重建任务区失败：{error}");
        }
        let mut state = lock_state();
        if state.pending {
            state.pending = false;
            state.running = true;
            drop(state);
            continue;
        }
        state.running = false;
        return;
    });
}

/// 同步重建。仅用于「重建完就要退出进程」的路径（任务区条目的冷启动），
/// 异步的那一次会被随之而来的退出杀掉。
pub(crate) fn rebuild_now() {
    if let Err(error) = with_rebuild_lock(rebuild_with_retries) {
        eprintln!("[jump-list] 同步重建任务区失败：{error}");
    }
}

fn rebuild_with_retries() -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..REBUILD_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(REBUILD_RETRY_DELAY);
        }
        match rebuild_once() {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

fn rebuild_once() -> Result<(), String> {
    // 顺序即菜单顺序：浏览器身份按使用次数从低到高自上而下，最高频紧贴最下方，
    // Hosts 切回固定占住最后一条（见 docs/adr/0018）。
    let mut entries = browser_profiles::jump_list_entries()?;
    if let Some(toggle) = hosts::jump_list_toggle_entry() {
        entries.push(toggle);
    }
    unsafe { submit_entries(&entries) }
}

unsafe fn submit_entries(entries: &[JumpListEntry]) -> Result<(), String> {
    let _apartment = ComApartment::new()?;
    let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)
        .map_err(|error| format!("创建 ICustomDestinationList 失败：{error}"))?;

    // 不调用 SetAppID：显式 AUMID 与用户手动固定的快捷方式不一致时会变成双图标。
    let mut min_slots = 0u32;
    let _removed = list
        .BeginList::<IObjectArray>(&mut min_slots)
        .map_err(|error| format!("BeginList 失败：{error}"))?;

    let tasks = build_tasks(entries)?;
    list.AddUserTasks(&tasks)
        .map_err(|error| format!("AddUserTasks 失败：{error}"))?;
    list.CommitList()
        .map_err(|error| format!("CommitList 失败：{error}"))?;
    Ok(())
}

unsafe fn build_tasks(entries: &[JumpListEntry]) -> Result<IObjectArray, String> {
    let collection: IObjectCollection =
        CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("创建任务集合失败：{error}"))?;
    let target = std::env::current_exe()
        .map_err(|error| format!("获取自身 exe 路径失败：{error}"))?
        .to_string_lossy()
        .to_string();
    let target = wide(&target);

    for entry in entries {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("创建任务快捷方式失败：{error}"))?;
        link.SetPath(PCWSTR(target.as_ptr()))
            .map_err(|error| format!("设置任务目标失败：{error}"))?;
        let arguments = wide(&entry.arguments);
        link.SetArguments(PCWSTR(arguments.as_ptr()))
            .map_err(|error| format!("设置任务参数失败：{error}"))?;
        if !entry.icon_path.is_empty() {
            let icon = wide(&entry.icon_path);
            link.SetIconLocation(PCWSTR(icon.as_ptr()), 0)
                .map_err(|error| format!("设置任务图标失败：{error}"))?;
        }
        set_title(&link, &entry.title)?;
        collection
            .AddObject(&link)
            .map_err(|error| format!("加入任务集合失败：{error}"))?;
    }

    collection
        .cast::<IObjectArray>()
        .map_err(|error| format!("任务集合转换失败：{error}"))
}

unsafe fn set_title(link: &IShellLinkW, title: &str) -> Result<(), String> {
    let store: IPropertyStore = link
        .cast()
        .map_err(|error| format!("读取任务属性失败：{error}"))?;
    let value = prop_variant_string(title)?;
    store
        .SetValue(&PKEY_TITLE, &value)
        .map_err(|error| format!("写入任务标题失败：{error}"))?;
    store
        .Commit()
        .map_err(|error| format!("提交任务标题失败：{error}"))
}

/// 构造 `VT_LPWSTR` 类型的 PROPVARIANT。内存由 `CoTaskMemAlloc` 分配，
/// `PROPVARIANT` 的 Drop 会通过 `PropVariantClear` 释放。
fn prop_variant_string(value: &str) -> Result<PROPVARIANT, String> {
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    let buffer = unsafe { CoTaskMemAlloc(bytes) } as *mut u16;
    if buffer.is_null() {
        return Err("为任务标题分配内存失败".into());
    }
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), buffer, wide.len()) };
    Ok(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_LPWSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    pwszVal: windows::core::PWSTR(buffer),
                },
            }),
        },
    })
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 每个重建线程自己的 COM 单元。shell 接口要求 STA，所以不能复用主线程的 apartment。
struct ComApartment;

impl ComApartment {
    fn new() -> Result<Self, String> {
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Ok(Self)
        } else {
            Err(format!("CoInitializeEx 失败：{result:?}"))
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
