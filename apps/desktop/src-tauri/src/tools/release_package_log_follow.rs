use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::Emitter;

use super::release_package_deploy::RemoteFs;
use super::release_package_model::ReleasePackageEnvironmentKind;
use crate::events::EVENT_RELEASE_PACKAGE_REMOTE_LOG;

/// 远端日志缓冲容量：查看器与后端会话共用同一上限，超出后丢弃最旧行。
pub(crate) const REMOTE_LOG_BUFFER_CAPACITY: usize = 5000;
/// 手动日志查看会话默认空闲断开时间。
pub(crate) const MANUAL_SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// 丢弃提示事件的最小间隔，避免溢出风暴撑爆事件通道。
const DROPPED_EVENT_COOLDOWN: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemoteLogEventKind {
    Started,
    Line,
    Dropped,
    Stopped,
    Error,
}

/// 远端日志事件：携带会话身份（运行绑定或手动会话）、环境身份与行信息。
/// 只经本专用事件通道直达渲染层，不写入运行日志、不落入任何 lane。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteLogEvent {
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub environment_id: i64,
    pub project_id: i64,
    pub environment: ReleasePackageEnvironmentKind,
    pub kind: RemoteLogEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 远端日志事件出口：与运行日志持久化 writer 完全分离。
pub(crate) trait RemoteLogSink: Send + Sync {
    fn remote_log(&self, event: RemoteLogEvent);
}

/// Tauri 事件出口：直接通过专用事件名直达渲染层，不经运行日志 writer。
pub(crate) struct TauriRemoteLogSink {
    app: tauri::AppHandle,
}

impl TauriRemoteLogSink {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl RemoteLogSink for TauriRemoteLogSink {
    fn remote_log(&self, event: RemoteLogEvent) {
        let _ = self.app.emit(EVENT_RELEASE_PACKAGE_REMOTE_LOG, event);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteLogLine {
    pub index: u64,
    pub stream: String,
    pub line: String,
}

#[derive(Clone, Debug)]
pub(crate) struct RemoteLogRingBuffer {
    capacity: usize,
    entries: VecDeque<RemoteLogLine>,
    dropped: u64,
    next_index: u64,
}

impl RemoteLogRingBuffer {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: VecDeque::new(),
            dropped: 0,
            next_index: 0,
        }
    }

    /// 追加一行；当缓冲已满时丢弃最旧行并累计丢弃数。返回 (累计丢弃数, 本次是否丢弃)。
    fn push(&mut self, stream: String, line: String) -> (u64, bool) {
        let index = self.next_index;
        self.next_index += 1;
        let mut dropped_now = false;
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
            self.dropped += 1;
            dropped_now = true;
        }
        self.entries.push_back(RemoteLogLine {
            index,
            stream,
            line,
        });
        (self.dropped, dropped_now)
    }

    pub(crate) fn snapshot(&self) -> (Vec<RemoteLogLine>, u64, u64) {
        (
            self.entries.iter().cloned().collect(),
            self.dropped,
            self.next_index,
        )
    }

    pub(crate) fn last_line(&self) -> Option<RemoteLogLine> {
        self.entries
            .back()
            .map(|entry| RemoteLogLine {
                index: entry.index,
                stream: entry.stream.clone(),
                line: entry.line.clone(),
            })
    }
}

/// 空闲判定：最后一次活动早于 `now - timeout` 即视为超时。
pub(crate) fn idle_expired(last_activity: Instant, now: Instant, timeout: Duration) -> bool {
    now.duration_since(last_activity) >= timeout
}

/// 判断自动跟随是否应当开始（server_upload + 后端目标已提交 + 已配置日志路径）。
pub(crate) fn should_auto_follow(committed_backend: bool, backend_log_path: &str) -> bool {
    committed_backend && !backend_log_path.trim().is_empty()
}

/// 运行级或手动级的远端日志跟随会话。会话只负责观察：输出经事件通道直达渲染层，
/// 不经过运行日志持久化 writer，不占用任何 lane，不参与部署成败判定。
pub(crate) struct RemoteLogFollowSession {
    session_id: String,
    run_id: Option<String>,
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    path: String,
    buffer: Arc<Mutex<RemoteLogRingBuffer>>,
    stop: Arc<AtomicBool>,
    last_activity: Arc<Mutex<Instant>>,
    idle_timeout: Option<Duration>,
    sink: Arc<dyn RemoteLogSink>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl RemoteLogFollowSession {
    #[allow(clippy::too_many_arguments)]
    fn new(
        session_id: String,
        run_id: Option<String>,
        environment_id: i64,
        project_id: i64,
        environment: ReleasePackageEnvironmentKind,
        path: String,
        idle_timeout: Option<Duration>,
        sink: Arc<dyn RemoteLogSink>,
    ) -> Self {
        Self {
            session_id,
            run_id,
            environment_id,
            project_id,
            environment,
            path,
            buffer: Arc::new(Mutex::new(RemoteLogRingBuffer::new(REMOTE_LOG_BUFFER_CAPACITY))),
            stop: Arc::new(AtomicBool::new(false)),
            last_activity: Arc::new(Mutex::new(Instant::now())),
            idle_timeout,
            sink,
            join: Mutex::new(None),
        }
    }

    fn emit(&self, event: RemoteLogEvent) {
        self.sink.remote_log(event);
    }

    fn spawn(
        &self,
        connector: Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>,
        backfill_lines: u32,
    ) {
        let session_id = self.session_id.clone();
        let run_id = self.run_id.clone();
        let environment_id = self.environment_id;
        let project_id = self.project_id;
        let environment = self.environment;
        let path = self.path.clone();
        let stop = Arc::clone(&self.stop);
        let sink = Arc::clone(&self.sink);
        let thread_buffer = Arc::clone(&self.buffer);
        let thread_last_activity = Arc::clone(&self.last_activity);
        let handle = thread::Builder::new()
            .name("release-package-log-follow".to_string())
            .spawn(move || {
                let mut line_state = LineState {
                    session_id: &session_id,
                    run_id: run_id.as_deref(),
                    environment_id,
                    project_id,
                    environment,
                    sink: sink.as_ref(),
                    buffer: &thread_buffer,
                    last_activity: &thread_last_activity,
                    last_dropped_emit: None,
                };
                let remote = match connector() {
                    Ok(remote) => remote,
                    Err(message) => {
                        line_state.emit_error(Some(message));
                        line_state.emit_stopped();
                        return;
                    }
                };
                line_state.emit_started();
                let mut remote = remote;
                let result = remote.tail_log(
                    &path,
                    backfill_lines,
                    stop.as_ref(),
                    &mut |stream: &str, line: String| {
                        line_state.on_line(stream, line);
                    },
                );
                match result {
                    Ok(_) => {}
                    Err(error) if error.cancelled => {}
                    Err(error) => {
                        line_state.emit_error(Some(error.message));
                    }
                }
                line_state.emit_stopped();
            })
            .map_err(|error| format!("启动远端日志跟随线程失败：{error}"));
        match handle {
            Ok(handle) => {
                *self.join.lock().unwrap() = Some(handle);
            }
            Err(message) => {
                self.emit(RemoteLogEvent {
                    session_id: self.session_id.clone(),
                    run_id: self.run_id.clone(),
                    environment_id: self.environment_id,
                    project_id: self.project_id,
                    environment: self.environment,
                    kind: RemoteLogEventKind::Error,
                    index: None,
                    stream: None,
                    line: None,
                    dropped: None,
                    error: Some(message),
                });
                self.emit(RemoteLogEvent {
                    session_id: self.session_id.clone(),
                    run_id: self.run_id.clone(),
                    environment_id: self.environment_id,
                    project_id: self.project_id,
                    environment: self.environment,
                    kind: RemoteLogEventKind::Stopped,
                    index: None,
                    stream: None,
                    line: None,
                    dropped: None,
                    error: None,
                });
            }
        }
    }

    fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn join(&self) {
        if let Some(handle) = self.join.lock().unwrap().take() {
            let _ = handle.join();
        }
    }

    fn touch(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }
}

/// 行回调状态机：追加缓冲、更新活动时间、按冷却期广播行与丢弃提示。
struct LineState<'a> {
    session_id: &'a str,
    run_id: Option<&'a str>,
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    sink: &'a dyn RemoteLogSink,
    buffer: &'a Mutex<RemoteLogRingBuffer>,
    last_activity: &'a Mutex<Instant>,
    last_dropped_emit: Option<Instant>,
}

impl<'a> LineState<'a> {
    fn base(&self, kind: RemoteLogEventKind) -> RemoteLogEvent {
        RemoteLogEvent {
            session_id: self.session_id.to_string(),
            run_id: self.run_id.map(str::to_string),
            environment_id: self.environment_id,
            project_id: self.project_id,
            environment: self.environment,
            kind,
            index: None,
            stream: None,
            line: None,
            dropped: None,
            error: None,
        }
    }

    fn emit_started(&self) {
        self.sink.remote_log(self.base(RemoteLogEventKind::Started));
    }

    fn emit_stopped(&self) {
        self.sink.remote_log(self.base(RemoteLogEventKind::Stopped));
    }

    fn emit_error(&self, error: Option<String>) {
        let mut event = self.base(RemoteLogEventKind::Error);
        event.error = error;
        self.sink.remote_log(event);
    }

    fn on_line(&mut self, stream: &str, line: String) {
        *self.last_activity.lock().unwrap() = Instant::now();
        let (dropped, dropped_now) = {
            let mut buffer = self.buffer.lock().unwrap();
            buffer.push(stream.to_string(), line)
        };
        let line_event = {
            let buffer = self.buffer.lock().unwrap();
            let Some(entry) = buffer.last_line() else {
                return;
            };
            let mut event = self.base(RemoteLogEventKind::Line);
            event.index = Some(entry.index);
            event.stream = Some(entry.stream);
            event.line = Some(entry.line);
            event
        };
        self.sink.remote_log(line_event);
        if dropped_now {
            let now = Instant::now();
            let due = self
                .last_dropped_emit
                .map(|last| now.duration_since(last) >= DROPPED_EVENT_COOLDOWN)
                .unwrap_or(true);
            if due {
                self.last_dropped_emit = Some(now);
                let mut event = self.base(RemoteLogEventKind::Dropped);
                event.dropped = Some(dropped);
                self.sink.remote_log(event);
            }
        }
    }
}

struct FollowRegistry {
    sessions: Mutex<Vec<Arc<RemoteLogFollowSession>>>,
    manual_active: Mutex<Option<String>>,
}

static REGISTRY: OnceLock<FollowRegistry> = OnceLock::new();

fn registry() -> &'static FollowRegistry {
    REGISTRY.get_or_init(|| FollowRegistry {
        sessions: Mutex::new(Vec::new()),
        manual_active: Mutex::new(None),
    })
}

fn find_session(session_id: &str) -> Option<Arc<RemoteLogFollowSession>> {
    registry()
        .sessions
        .lock()
        .unwrap()
        .iter()
        .find(|session| session.session_id == session_id)
        .cloned()
}

/// 保留最近 `KEEP_STOPPED` 个已停止会话供查看器继续检查，其余已停止会话的缓冲随注册表移除。
const KEEP_STOPPED: usize = 5;

fn prune_if_over_budget() {
    let mut sessions = registry().sessions.lock().unwrap();
    while sessions.len() > KEEP_STOPPED {
        let Some(index) = sessions
            .iter()
            .position(|session| session.stop.load(Ordering::Acquire))
        else {
            break;
        };
        sessions.remove(index);
    }
}

/// 自动跟随：绑定运行（session id = run id）。只创建会话与线程，不参与部署结果。
#[allow(clippy::too_many_arguments)]
pub(crate) fn attach_run_follow(
    run_id: &str,
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    path: &str,
    connector: Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>,
    sink: Arc<dyn RemoteLogSink>,
    backfill_lines: u32,
) {
    let session = Arc::new(RemoteLogFollowSession::new(
        run_id.to_string(),
        Some(run_id.to_string()),
        environment_id,
        project_id,
        environment,
        path.to_string(),
        None,
        sink,
    ));
    session.spawn(connector, backfill_lines);
    registry().sessions.lock().unwrap().push(session);
}

/// 手动查看：创建手动日志查看会话（session id 独立于 run），撞空闲超时自动断开。
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_manual_session(
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    path: &str,
    connector: Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>,
    sink: Arc<dyn RemoteLogSink>,
    backfill_lines: u32,
) -> Result<String, String> {
    start_manual_session_with_idle(
        environment_id,
        project_id,
        environment,
        path,
        connector,
        sink,
        backfill_lines,
        MANUAL_SESSION_IDLE_TIMEOUT,
    )
}

/// 手动查看会话，允许用受控空闲时限驱动测试（不改变默认 30 分钟语义）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_manual_session_with_idle(
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    path: &str,
    connector: Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>,
    sink: Arc<dyn RemoteLogSink>,
    backfill_lines: u32,
    idle_timeout: Duration,
) -> Result<String, String> {
    let mut manual = registry().manual_active.lock().unwrap();
    if manual.is_some() {
        return Err("已有一个远端日志查看会话在运行，请先关闭".into());
    }
    let session_id = uuid::Uuid::new_v4().to_string();
    let session = Arc::new(RemoteLogFollowSession::new(
        session_id.clone(),
        None,
        environment_id,
        project_id,
        environment,
        path.to_string(),
        Some(idle_timeout),
        sink,
    ));
    session.spawn(connector, backfill_lines);
    // 空闲监视线程：超过时限后请求停止，由跟随线程统一广播流已停止。
    // 空闲断开同样释放手动会话单槽，避免"已有一个远端日志查看会话在运行"卡死后续手动查看。
    let idle_session = Arc::clone(&session);
    let idle_session_id = session_id.clone();
    let poll_interval = idle_timeout.min(Duration::from_millis(250));
    let idle_handle = thread::Builder::new()
        .name("release-package-log-follow-idle".to_string())
        .spawn(move || {
            loop {
                if idle_session.stop.load(Ordering::Acquire) {
                    return;
                }
                let last = *idle_session.last_activity.lock().unwrap();
                if idle_expired(last, Instant::now(), idle_timeout) {
                    idle_session.request_stop();
                    if let Ok(mut manual) = registry().manual_active.lock() {
                        if manual.as_deref() == Some(idle_session_id.as_str()) {
                            *manual = None;
                        }
                    }
                    return;
                }
                thread::sleep(poll_interval);
            }
        })
        .map_err(|error| format!("启动远端日志查看空闲监视失败：{error}"))?;
    drop(idle_handle);
    *manual = Some(session_id.clone());
    registry().sessions.lock().unwrap().push(session);
    Ok(session_id)
}

/// 手动查看：用户交互（打开查看器、滚动、搜索等）刷新活动时间。
pub(crate) fn touch_manual_session(session_id: &str) -> Result<(), String> {
    let session = find_session(session_id).ok_or("远端日志查看会话不存在或已结束")?;
    if session.idle_timeout.is_none() {
        return Err("远端日志查看会话不是手动会话".into());
    }
    session.touch();
    Ok(())
}

/// 取消手动会话：复用现有取消语义，停止读取并关闭通道。返回是否取消了仍在运行的会话。
/// 当前仅测试消费；生产链路一律直调 `cancel_follow_session`（同时覆盖自动跟随会话）。
#[cfg(test)]
pub(crate) fn cancel_manual_session(session_id: &str) -> Result<bool, String> {
    cancel_follow_session(session_id)
}

/// 取消任意跟随会话（手动或自动跟随）：停止读取并关闭通道，返回是否取消了仍在运行的会话。
/// 手动会话会释放全局单槽；自动跟随会话则在下次运行终态到达前保持创建状态但不再接收。
pub(crate) fn cancel_follow_session(session_id: &str) -> Result<bool, String> {
    let session = find_session(session_id).ok_or("远端日志查看会话不存在或已结束")?;
    if session.idle_timeout.is_some() {
        if let Ok(mut manual) = registry().manual_active.lock() {
            if manual.as_deref() == Some(session_id) {
                *manual = None;
            }
        }
    }
    let was_active = !session.stop.load(Ordering::Acquire);
    session.request_stop();
    session.join();
    Ok(was_active)
}

/// 运行终态统一关流：与既有终态广播同一时机调用。
pub(crate) fn stop_run_follow(run_id: &str) {
    if let Some(session) = find_session(run_id) {
        session.request_stop();
        session.join();
    }
}

/// 打开查看器时读取缓冲快照：(行、已丢弃行数、下一行序号)。空目录时返回空快照。
pub(crate) fn buffer_snapshot(session_id: &str) -> (Vec<RemoteLogLine>, u64, u64) {
    match find_session(session_id) {
        Some(session) => {
            let buffer = session.buffer.lock().unwrap();
            buffer.snapshot()
        }
        None => (Vec::new(), 0, 0),
    }
}

/// 应用退出时停止所有跟随会话（含手动会话）。
pub(crate) fn shutdown_all() {
    if let Some(registry) = REGISTRY.get() {
        {
            let mut manual = registry.manual_active.lock().unwrap();
            *manual = None;
        }
        let sessions = std::mem::take(&mut *registry.sessions.lock().unwrap());
        for session in sessions {
            session.request_stop();
            session.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::release_package_deploy::DeployError;
    use std::path::Path;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct RecordingSink {
        events: StdMutex<Vec<RemoteLogEvent>>,
    }

    impl RemoteLogSink for RecordingSink {
        fn remote_log(&self, event: RemoteLogEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    fn events_of(sink: &RecordingSink) -> Vec<RemoteLogEvent> {
        sink.events.lock().unwrap().clone()
    }

    struct FakeRemoteFs {
        lines: StdMutex<VecDeque<(String, String)>>,
    }

    impl RemoteFs for FakeRemoteFs {
        fn metadata(
            &self,
            _path: &str,
        ) -> Result<Option<super::super::release_package_deploy::RemoteMetadata>, DeployError>
        {
            Ok(None)
        }

        fn create_dir(&mut self, _path: &str) -> Result<(), DeployError> {
            Ok(())
        }

        fn read_dir(
            &self,
            _path: &str,
        ) -> Result<Vec<super::super::release_package_deploy::RemoteDirEntry>, DeployError>
        {
            Ok(Vec::new())
        }

        fn write_file(
            &mut self,
            _remote_path: &str,
            _local_path: &Path,
            _cancelled: &AtomicBool,
            _progress: &mut dyn FnMut(u64),
        ) -> Result<(), DeployError> {
            Ok(())
        }

        fn extract_tar_gz(
            &mut self,
            _archive_path: &str,
            _destination: &str,
            _cancelled: &AtomicBool,
        ) -> Result<(), DeployError> {
            Ok(())
        }

        fn rename(&mut self, _source: &str, _target: &str) -> Result<(), DeployError> {
            Ok(())
        }

        fn remove_tree(&mut self, _path: &str) -> Result<(), DeployError> {
            Ok(())
        }

        fn execute_command(
            &mut self,
            _command: &str,
            _cancelled: &AtomicBool,
            _output: &mut dyn FnMut(&str, String),
        ) -> Result<super::super::release_package_deploy::RemoteCommandResult, DeployError>
        {
            Ok(super::super::release_package_deploy::RemoteCommandResult { exit_code: 0 })
        }

        fn tail_log(
            &mut self,
            _path: &str,
            _lines: u32,
            cancelled: &AtomicBool,
            output: &mut dyn FnMut(&str, String),
        ) -> Result<super::super::release_package_deploy::RemoteCommandResult, DeployError>
        {
            // 先耗尽队列（回填+已缓冲行），再等待取消信号，模拟 tail 停止前的排空语义。
            loop {
                let queued = self.lines.lock().unwrap().pop_front();
                match queued {
                    Some((stream, line)) => output(&stream, line),
                    None => {
                        if cancelled.load(Ordering::Acquire) {
                            return Err(DeployError::cancelled_command());
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                }
            }
        }
    }

    fn fake_connector(lines: Vec<(String, String)>) -> Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync> {
        let lines = StdMutex::new(VecDeque::from(lines));
        Arc::new(move || {
            Ok(Box::new(FakeRemoteFs {
                lines: StdMutex::new(lines.lock().unwrap().clone()),
            }))
        })
    }

    #[test]
    fn idle_expired_detects_timeout_and_manual_timeout_is_30_minutes() {
        let start = Instant::now();
        assert!(!idle_expired(
            start,
            start + Duration::from_secs(29 * 60),
            MANUAL_SESSION_IDLE_TIMEOUT,
        ));
        assert!(idle_expired(
            start,
            start + Duration::from_secs(31 * 60),
            MANUAL_SESSION_IDLE_TIMEOUT,
        ));
        assert_eq!(MANUAL_SESSION_IDLE_TIMEOUT, Duration::from_secs(30 * 60));
    }

    #[test]
    fn manual_session_auto_disconnects_after_idle_timeout_with_stopped_broadcast() {
        let _guard = manual_session_test_lock().lock().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let idle_timeout = Duration::from_millis(60);
        let session_id = start_manual_session_with_idle(
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(vec![("stdout".to_string(), "hello".to_string())]),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
            idle_timeout,
        )
        .unwrap();
        // 空闲监视线程在 idle_timeout 后请求停止，跟随线程随后广播流已停止；
        // 轮询等待停止事件，避免并行负载下固定 sleep 不稳定。
        let stopped = wait_for_stopped(&sink, Duration::from_secs(5));
        assert!(stopped, "idle timeout must broadcast a stopped event");
        let was_active = cancel_manual_session(&session_id).unwrap_or(false);
        let events = events_of(sink.as_ref());
        assert!(events.iter().all(|event| event.run_id.is_none()));
        // 空闲超时已使会话收口，取消不再视为正在运行。
        assert!(!was_active);
    }

    fn wait_for_stopped(sink: &RecordingSink, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if events_of(sink)
                .iter()
                .any(|event| event.kind == RemoteLogEventKind::Stopped)
            {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn ring_buffer_drops_oldest_and_tracks_dropped_count_and_indexes() {
        let mut buffer = RemoteLogRingBuffer::new(3);
        buffer.push("stdout".to_string(), "1".to_string());
        buffer.push("stderr".to_string(), "2".to_string());
        buffer.push("stdout".to_string(), "3".to_string());
        buffer.push("stdout".to_string(), "4".to_string());
        buffer.push("stdout".to_string(), "5".to_string());
        let (lines, dropped, next) = buffer.snapshot();
        assert_eq!(dropped, 2);
        assert_eq!(next, 5);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].line, "3");
        assert_eq!(lines[0].index, 2);
        assert_eq!(lines[2].line, "5");
        assert_eq!(lines[2].index, 4);
    }

    #[test]
    fn auto_follow_only_attaches_when_backend_committed_and_path_configured() {
        assert!(!should_auto_follow(false, "/var/log/app.log"));
        assert!(!should_auto_follow(true, ""));
        assert!(!should_auto_follow(true, "   "));
        assert!(should_auto_follow(true, "/var/log/app.log"));
    }

    #[test]
    fn retry_run_rebinds_a_fresh_follow_session_with_its_own_run_id() {
        // 上传重试与命令重试是新运行：新 run id 触发新会话（重绑），旧会话已停止不再接收。
        let sink = Arc::new(RecordingSink::default());
        attach_run_follow(
            "run-retry-1",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(vec![("stdout".to_string(), "first".to_string())]),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-retry-1");
        attach_run_follow(
            "run-retry-2",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(vec![("stdout".to_string(), "second".to_string())]),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-retry-2");

        let events = events_of(sink.as_ref());
        let first_lines = events
            .iter()
            .filter(|event| event.kind == RemoteLogEventKind::Line && event.session_id == "run-retry-1")
            .collect::<Vec<_>>();
        let second_lines = events
            .iter()
            .filter(|event| event.kind == RemoteLogEventKind::Line && event.session_id == "run-retry-2")
            .collect::<Vec<_>>();
        assert_eq!(first_lines.len(), 1);
        assert_eq!(first_lines[0].line.as_deref(), Some("first"));
        assert_eq!(second_lines.len(), 1);
        assert_eq!(second_lines[0].line.as_deref(), Some("second"));
        // 旧会话不写入新会话缓冲：两个会话各有一条自己的行。
        assert_eq!(events.iter().filter(|event| event.kind == RemoteLogEventKind::Line).count(), 2);
    }

    #[test]
    fn follow_session_streams_lines_then_stops_on_run_terminal() {
        let sink = Arc::new(RecordingSink::default());
        let connector = fake_connector(vec![
            ("stdout".to_string(), "started".to_string()),
            ("stderr".to_string(), "warn".to_string()),
            ("stdout".to_string(), "ready".to_string()),
        ]);
        attach_run_follow(
            "run-1",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-1");

        let events = events_of(sink.as_ref());
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Started));
        let lines = events
            .iter()
            .filter(|event| event.kind == RemoteLogEventKind::Line)
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].line.as_deref(), Some("started"));
        assert_eq!(lines[0].stream.as_deref(), Some("stdout"));
        assert_eq!(lines[1].stream.as_deref(), Some("stderr"));
        assert_eq!(lines[2].line.as_deref(), Some("ready"));
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Stopped));
        assert!(events.iter().all(|event| event.session_id == "run-1"));
        assert!(events
            .iter()
            .all(|event| event.run_id.as_deref() == Some("run-1")));
        assert!(events.iter().all(|event| {
            event.environment_id == 1 && event.project_id == 7
        }));
    }

    #[test]
    fn cancel_follow_session_stops_an_auto_follow_run_session() {
        // 面板「停止跟随」可能作用于自动跟随会话（session id = run id），应能取消而不报错。
        let sink = Arc::new(RecordingSink::default());
        let connector = fake_connector(vec![("stdout".to_string(), "boot".to_string())]);
        attach_run_follow(
            "run-auto-cancel",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        let was_active = cancel_follow_session("run-auto-cancel").unwrap();
        assert!(was_active);
        let events = events_of(sink.as_ref());
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Stopped));
    }

    #[test]
    fn buffer_snapshot_keeps_last_lines_after_stream_stopped() {
        let sink = Arc::new(RecordingSink::default());
        let connector = fake_connector(
            (0..10)
                .map(|index| ("stdout".to_string(), format!("line-{index}")))
                .collect(),
        );
        attach_run_follow(
            "run-buffered",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-buffered");

        let (lines, dropped, next) = buffer_snapshot("run-buffered");
        assert_eq!(dropped, 0);
        assert_eq!(next, 10);
        assert_eq!(lines.len(), 10);
        assert_eq!(lines[0].line, "line-0");
        assert_eq!(lines[9].line, "line-9");
    }

    #[test]
    fn ring_buffer_overflows_report_dropped_events_and_snapshot_keeps_tail() {
        let sink = Arc::new(RecordingSink::default());
        let connector = fake_connector(
            (0..(REMOTE_LOG_BUFFER_CAPACITY as u32 + 20))
                .map(|index| ("stdout".to_string(), format!("line-{index}")))
                .collect(),
        );
        attach_run_follow(
            "run-overflow",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-overflow");

        let (lines, dropped, next) = buffer_snapshot("run-overflow");
        assert_eq!(dropped, 20);
        assert_eq!(next as usize, REMOTE_LOG_BUFFER_CAPACITY + 20);
        assert_eq!(lines.len(), REMOTE_LOG_BUFFER_CAPACITY);
        assert_eq!(
            lines[0].line,
            format!("line-{}", 20)
        );
        let dropped_events = events_of(sink.as_ref())
            .iter()
            .filter(|event| event.kind == RemoteLogEventKind::Dropped)
            .count();
        assert!(dropped_events >= 1);
    }

    #[test]
    fn follow_failure_reports_error_and_stops_without_affecting_deployment() {
        let sink = Arc::new(RecordingSink::default());
        let connector: Arc<
            dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync,
        > = Arc::new(|| Err("SSH 认证失败".into()));
        attach_run_follow(
            "run-fail",
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        stop_run_follow("run-fail");

        let events = events_of(sink.as_ref());
        let error = events
            .iter()
            .find(|event| event.kind == RemoteLogEventKind::Error)
            .expect("follow failure must be reported explicitly");
        assert_eq!(error.error.as_deref(), Some("SSH 认证失败"));
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Stopped));
    }

    #[test]
    fn manual_session_cancel_stops_stream_and_releases_active_slot() {
        let _guard = manual_session_test_lock().lock().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let connector = fake_connector(vec![("stdout".to_string(), "hello".to_string())]);
        let session_id = start_manual_session(
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            connector,
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        )
        .unwrap();
        touch_manual_session(&session_id).unwrap();
        let cancelled = cancel_manual_session(&session_id).unwrap();
        assert!(cancelled);

        let events = events_of(sink.as_ref());
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Started));
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Line));
        assert!(events
            .iter()
            .any(|event| event.kind == RemoteLogEventKind::Stopped));
        assert!(events.iter().all(|event| {
            event.session_id == session_id && event.run_id.is_none()
        }));
    }

    #[test]
    fn only_one_active_manual_session_is_allowed() {
        let _guard = manual_session_test_lock().lock().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let first = start_manual_session(
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(Vec::new()),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        )
        .unwrap();
        let second = start_manual_session(
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(Vec::new()),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        assert!(second.is_err());
        cancel_manual_session(&first).unwrap();
        let third = start_manual_session(
            1,
            7,
            ReleasePackageEnvironmentKind::Test,
            "/var/log/app.log",
            fake_connector(Vec::new()),
            Arc::clone(&sink) as Arc<dyn RemoteLogSink>,
            500,
        );
        assert!(third.is_ok());
        // 释放全局手动会话单槽，避免污染后续测试。
        cancel_manual_session(&third.unwrap()).unwrap();
    }
}

#[cfg(test)]
fn manual_session_test_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}