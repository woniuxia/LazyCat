use chrono::Local;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::Emitter;
use tokio_util::sync::CancellationToken;

use super::release_package_archive::{
    archive_backend_artifact, archive_frontend_artifact, resolve_artifact_path,
    validate_artifact_target_collision, ArchiveError, ArchiveSession,
};
use super::release_package_artifact::{ArchivedTarget, ArtifactManifest};
use super::release_package_deploy::{
    deploy_parallel, DeployError, DeployEvent, DeploymentPlan, DeploymentRequest,
    DeploymentSuccess, DeploymentTarget, RemoteFs,
};
use super::release_package_log::{LogLane, PersistenceWarning, RunLogDescriptor, RunLogWriter};
use super::release_package_log_follow::{
    attach_run_follow, should_auto_follow, shutdown_all as shutdown_follow_sessions,
    stop_run_follow, RemoteLogSink, TauriRemoteLogSink,
};
#[cfg(test)]
use super::release_package_log_follow::RemoteLogEvent;
#[cfg(test)]
use super::release_package_model::ReleasePackageType;
use super::release_package_model::{
    ReleasePackageEnvironmentConfig, ReleasePackageEnvironmentKind, ReleaseTarget,
};
use super::release_package_remote::CommandRemoteFs;
use super::release_package_remote::RemoteEndpoint;
use super::release_package_remote::{
    consume_preflight, consume_preflight_after, ConsumedPreflight, PreflightBinding, RemoteTarget,
    SftpRemoteFs, SshSocketRegistry,
};
use super::release_package_transfer::create_frontend_transfer;
use crate::events::{EVENT_RELEASE_PACKAGE_LOG, EVENT_RELEASE_PACKAGE_STATUS};
use crate::global_notification::{build_release_package_notification, GlobalNotification};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
enum CommandError {
    Cancelled,
    ExitCode(i32),
    Spawn(String),
    Wait(String),
    Output(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CommandOutcome {
    success_keyword_matched: bool,
}

impl CommandError {
    fn message(&self) -> String {
        match self {
            Self::Cancelled => "构建已取消".into(),
            Self::ExitCode(code) => format!("PowerShell 命令退出码：{code}"),
            Self::Spawn(message) | Self::Wait(message) | Self::Output(message) => message.clone(),
        }
    }
}

fn decode_console_line(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(value) => value.to_string(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

fn read_console_output<R: BufRead>(
    reader: &mut R,
    stream: &'static str,
    emit: &dyn Fn(&'static str, String),
    success_keyword: Option<&str>,
    success_keyword_matched: &AtomicBool,
) -> Result<(), String> {
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => return Ok(()),
            Ok(_) => {
                let line = decode_console_line(&bytes);
                if success_keyword.is_some_and(|keyword| line.contains(keyword)) {
                    success_keyword_matched.store(true, Ordering::Release);
                }
                emit(stream, line);
            }
            Err(error) => {
                return Err(format!("读取 PowerShell {stream} 输出失败：{error}"));
            }
        }
    }
}

fn spawn_reader<R>(
    reader: R,
    stream: &'static str,
    emit: Arc<dyn Fn(&'static str, String) + Send + Sync>,
    success_keyword: Option<Arc<String>>,
    success_keyword_matched: Arc<AtomicBool>,
) -> thread::JoinHandle<Result<(), String>>
where
    R: Read + Send + 'static,
{
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        read_console_output(
            &mut reader,
            stream,
            emit.as_ref(),
            success_keyword.as_deref().map(String::as_str),
            success_keyword_matched.as_ref(),
        )
    })
}

fn join_reader(
    handle: thread::JoinHandle<Result<(), String>>,
    stream: &'static str,
) -> Result<(), CommandError> {
    handle
        .join()
        .map_err(|_| CommandError::Output(format!("PowerShell {stream} 输出读取线程异常退出")))?
        .map_err(CommandError::Output)
}
#[cfg(windows)]
fn run_powershell(
    cwd: &Path,
    command: &str,
    success_keyword: Option<&str>,
    cancelled: CancellationToken,
    pid_slot: Arc<Mutex<Option<u32>>>,
    emit: Arc<dyn Fn(&'static str, String) + Send + Sync>,
) -> Result<CommandOutcome, CommandError> {
    let mut pid_guard = pid_slot.lock().unwrap();
    if cancelled.is_cancelled() {
        return Err(CommandError::Cancelled);
    }
    let child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", command])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(_error) if cancelled.is_cancelled() => return Err(CommandError::Cancelled),
        Err(error) => {
            return Err(CommandError::Spawn(format!(
                "启动 PowerShell 失败：{error}"
            )))
        }
    };
    *pid_guard = Some(child.id());
    drop(pid_guard);

    let success_keyword = success_keyword.map(|keyword| Arc::new(keyword.to_owned()));
    let success_keyword_matched = Arc::new(AtomicBool::new(success_keyword.is_none()));
    let stdout = spawn_reader(
        child.stdout.take().unwrap(),
        "stdout",
        emit.clone(),
        success_keyword.clone(),
        Arc::clone(&success_keyword_matched),
    );
    let stderr = spawn_reader(
        child.stderr.take().unwrap(),
        "stderr",
        emit,
        success_keyword,
        Arc::clone(&success_keyword_matched),
    );
    let status = loop {
        if cancelled.is_cancelled() {
            let _ = terminate_process_tree(child.id());
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            *pid_slot.lock().unwrap() = None;
            return Err(CommandError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(error) => {
                let _ = terminate_process_tree(child.id());
                let _ = child.wait();
                let _ = stdout.join();
                let _ = stderr.join();
                *pid_slot.lock().unwrap() = None;
                if cancelled.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                return Err(CommandError::Wait(format!("等待 PowerShell 失败：{error}")));
            }
        }
    };
    let stdout_result = join_reader(stdout, "stdout");
    let stderr_result = join_reader(stderr, "stderr");
    *pid_slot.lock().unwrap() = None;
    if cancelled.is_cancelled() {
        return Err(CommandError::Cancelled);
    }
    stdout_result?;
    stderr_result?;
    if status.success() {
        Ok(CommandOutcome {
            success_keyword_matched: success_keyword_matched.load(Ordering::Acquire),
        })
    } else {
        Err(CommandError::ExitCode(status.code().unwrap_or(-1)))
    }
}

#[cfg(not(windows))]
fn run_powershell(
    _cwd: &Path,
    _command: &str,
    _success_keyword: Option<&str>,
    _cancelled: CancellationToken,
    _pid_slot: Arc<Mutex<Option<u32>>>,
    _emit: Arc<dyn Fn(&'static str, String) + Send + Sync>,
) -> Result<CommandOutcome, CommandError> {
    Err(CommandError::Spawn(
        "当前仅支持 Windows PowerShell 打包".into(),
    ))
}

#[cfg(windows)]
fn terminate_process_tree(pid: u32) -> Result<(), String> {
    let output = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("终止构建进程失败：{error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let message = decode_console_line(&output.stderr);
        if message.contains("没有此任务的实例")
            || message.contains("进程不存在")
            || message.contains("not found")
        {
            return Ok(());
        }
        Err(format!("终止构建进程失败：{message}"))
    }
}

#[cfg(not(windows))]
fn terminate_process_tree(_pid: u32) -> Result<(), String> {
    Err("当前仅支持 Windows PowerShell 打包".into())
}

#[derive(Clone)]
struct ProcessSlots {
    frontend: Arc<Mutex<Option<u32>>>,
    backend: Arc<Mutex<Option<u32>>>,
}

impl ProcessSlots {
    fn new() -> Self {
        Self {
            frontend: Arc::new(Mutex::new(None)),
            backend: Arc::new(Mutex::new(None)),
        }
    }

    fn for_target(&self, target: ReleaseTarget) -> Arc<Mutex<Option<u32>>> {
        match target {
            ReleaseTarget::Frontend => self.frontend.clone(),
            ReleaseTarget::Backend => self.backend.clone(),
        }
    }

    fn terminate_all(&self) {
        for slot in [&self.frontend, &self.backend] {
            if let Some(pid) = *slot.lock().unwrap() {
                let _ = terminate_process_tree(pid);
            }
        }
    }
}

struct ActiveRun {
    run_id: String,
    cancelled: CancellationToken,
    upload_stop: CancellationToken,
    process_slots: ProcessSlots,
    ssh_sockets: Arc<SshSocketRegistry>,
    finished: CancellationToken,
    claim_lock: Arc<Mutex<()>>,
}

static ACTIVE_RUN: OnceLock<Mutex<Option<ActiveRun>>> = OnceLock::new();
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

fn active_run() -> &'static Mutex<Option<ActiveRun>> {
    ACTIVE_RUN.get_or_init(|| Mutex::new(None))
}

struct ActiveRunGuard(String);

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = active_run().lock() {
            if active.as_ref().map(|run| run.run_id.as_str()) == Some(self.0.as_str()) {
                *active = None;
            }
        }
    }
}

#[derive(Clone, Debug)]
struct RunIdentity {
    run_id: String,
    environment_id: i64,
    project_id: i64,
    project_name: String,
    environment: ReleasePackageEnvironmentKind,
}

impl RunIdentity {
    fn new(run_id: impl Into<String>, project: &ReleasePackageEnvironmentConfig) -> Self {
        Self {
            run_id: run_id.into(),
            environment_id: project.id,
            project_id: project.project_id,
            project_name: project.project_name.clone(),
            environment: project.environment,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogEvent {
    run_id: String,
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    phase: String,
    stream: String,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusEvent {
    run_id: String,
    environment_id: i64,
    project_id: i64,
    environment: ReleasePackageEnvironmentKind,
    status: String,
    phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    archive_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uploaded_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    command_retry_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    command_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    command_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    persistence_warning: Option<PersistenceWarning>,
}

trait EventSink: Send + Sync {
    fn log(&self, event: LogEvent);
    fn status(&self, event: StatusEvent);
    fn notification(&self, event: GlobalNotification);
}

struct TauriEventSink {
    app: tauri::AppHandle,
}

impl EventSink for TauriEventSink {
    fn log(&self, event: LogEvent) {
        let _ = self.app.emit(EVENT_RELEASE_PACKAGE_LOG, event);
    }

    fn status(&self, event: StatusEvent) {
        let _ = self.app.emit(EVENT_RELEASE_PACKAGE_STATUS, event);
    }

    fn notification(&self, event: GlobalNotification) {
        crate::global_notification::show_notifications(&self.app, vec![event]);
    }
}

struct PersistentEventSink {
    live: Arc<dyn EventSink>,
    identity: RunIdentity,
    writer: Option<RunLogWriter>,
    warned: Mutex<HashSet<(String, String)>>,
}

impl PersistentEventSink {
    fn new(
        live: Arc<dyn EventSink>,
        identity: RunIdentity,
        operation: &str,
        source_run_id: Option<String>,
        retry_kind: Option<String>,
    ) -> Self {
        let root =
            crate::tools::helpers::get_data_dir().map(|path| path.join("release-package-logs"));
        match root {
            Ok(root) => Self::new_at(live, identity, &root, operation, source_run_id, retry_kind),
            Err(cause) => {
                emit_persistence_warning(
                    live.as_ref(),
                    &identity,
                    PersistenceWarning {
                        action: "resolve data directory".into(),
                        path: "release-package-logs".into(),
                        cause,
                    },
                );
                Self {
                    live,
                    identity,
                    writer: None,
                    warned: Mutex::new(HashSet::new()),
                }
            }
        }
    }

    fn new_at(
        live: Arc<dyn EventSink>,
        identity: RunIdentity,
        root: &Path,
        operation: &str,
        source_run_id: Option<String>,
        retry_kind: Option<String>,
    ) -> Self {
        let descriptor = RunLogDescriptor::new(
            &identity.run_id,
            identity.project_id,
            identity.environment_id,
            &identity.project_name,
            identity.environment.as_str(),
            operation,
            source_run_id,
            retry_kind,
            Local::now().fixed_offset(),
        );
        let writer = match RunLogWriter::create(root, descriptor) {
            Ok(writer) => {
                writer.start_flush_timer();
                Some(writer)
            }
            Err(failure) => {
                emit_persistence_warning(live.as_ref(), &identity, failure);
                None
            }
        };
        Self {
            live,
            identity,
            writer,
            warned: Mutex::new(HashSet::new()),
        }
    }

    fn persistence_failed(&self, failure: PersistenceWarning) {
        let manifest_failure = self
            .writer
            .as_ref()
            .and_then(|writer| writer.record_failure(failure.clone()));
        let key = (failure.action.clone(), failure.path.clone());
        if self.warned.lock().unwrap().insert(key) {
            emit_persistence_warning(self.live.as_ref(), &self.identity, failure);
        }
        if let Some(manifest_failure) = manifest_failure {
            let key = (
                manifest_failure.action.clone(),
                manifest_failure.path.clone(),
            );
            if self.warned.lock().unwrap().insert(key) {
                emit_persistence_warning(self.live.as_ref(), &self.identity, manifest_failure);
            }
        }
    }

    fn report_timer_failures(&self) {
        if let Some(writer) = &self.writer {
            for failure in writer.take_timer_failures() {
                self.persistence_failed(failure);
            }
        }
    }
}

impl EventSink for PersistentEventSink {
    fn log(&self, event: LogEvent) {
        self.report_timer_failures();
        if let (Some(writer), Some(lane)) = (&self.writer, LogLane::from_phase(&event.phase)) {
            if let Err(failure) = writer.append(lane, &event.stream, &event.line) {
                self.persistence_failed(failure);
            }
        }
        self.live.log(event);
    }

    fn status(&self, event: StatusEvent) {
        self.report_timer_failures();
        let terminal = event.phase == "overall" && is_terminal_status(&event.status);
        let lifecycle = event.status.clone();
        self.live.status(event);
        if terminal {
            if let Some(writer) = &self.writer {
                if let Err(failure) = writer.finalize(&lifecycle) {
                    self.persistence_failed(failure);
                }
                self.report_timer_failures();
                for failure in writer.reconcile_retention() {
                    self.persistence_failed(failure);
                }
            }
        }
    }

    fn notification(&self, event: GlobalNotification) {
        self.live.notification(event);
    }
}

impl Drop for PersistentEventSink {
    fn drop(&mut self) {
        if let Some(writer) = &self.writer {
            if let Err(failure) = writer.finalize("incomplete") {
                eprintln!("release package log panic cleanup failed: {failure}");
            }
        }
    }
}

fn is_terminal_status(status: &str) -> bool {
    !matches!(status, "running" | "uploading" | "prechecking")
}

fn emit_persistence_warning(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    warning: PersistenceWarning,
) {
    sink.status(StatusEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        status: "running".into(),
        phase: "overall".into(),
        archive_path: None,
        error: None,
        uploaded_bytes: None,
        total_bytes: None,
        current_path: None,
        retry_token: None,
        command_retry_token: None,
        command_target: None,
        command_status: None,
        persistence_warning: Some(warning),
    });
}

#[derive(Debug)]
enum PipelineError {
    Cancelled { phase: &'static str },
    Failed { message: String },
}

fn emit_status(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    status: &str,
    phase: &str,
    archive_path: Option<String>,
    error: Option<String>,
) {
    sink.status(StatusEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        status: status.into(),
        phase: phase.into(),
        archive_path,
        error,
        uploaded_bytes: None,
        total_bytes: None,
        current_path: None,
        retry_token: None,
        command_retry_token: None,
        command_target: None,
        command_status: None,
        persistence_warning: None,
    });
}

fn emit_upload_status(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    uploaded_bytes: u64,
    total_bytes: u64,
    current_path: Option<String>,
) {
    sink.status(StatusEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        status: "uploading".into(),
        phase: "upload".into(),
        archive_path: None,
        error: None,
        uploaded_bytes: Some(uploaded_bytes),
        total_bytes: Some(total_bytes),
        current_path,
        retry_token: None,
        command_retry_token: None,
        command_target: None,
        command_status: None,
        persistence_warning: None,
    });
}

fn emit_command_status(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    target: ReleaseTarget,
    command_status: &str,
    error: Option<String>,
) {
    let command_target = match target {
        ReleaseTarget::Frontend => "frontend",
        ReleaseTarget::Backend => "backend",
    };
    sink.status(StatusEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        status: "running".into(),
        phase: "upload".into(),
        archive_path: None,
        error,
        uploaded_bytes: None,
        total_bytes: None,
        current_path: None,
        retry_token: None,
        command_retry_token: None,
        command_target: Some(command_target.into()),
        command_status: Some(command_status.into()),
        persistence_warning: None,
    });
}
#[derive(Default)]
struct UploadProgressState {
    uploaded_bytes: u64,
    current_path: Option<String>,
    last_emitted_at: Option<Instant>,
}

fn should_emit_upload_progress(
    last_emitted_at: Option<Instant>,
    now: Instant,
    force: bool,
) -> bool {
    force
        || last_emitted_at
            .map(|last| now.duration_since(last) >= Duration::from_millis(100))
            .unwrap_or(true)
}

struct UploadProgressReporter {
    sink: Arc<dyn EventSink>,
    identity: RunIdentity,
    total_bytes: u64,
    state: Mutex<UploadProgressState>,
}

impl UploadProgressReporter {
    fn new(sink: Arc<dyn EventSink>, identity: RunIdentity, total_bytes: u64) -> Self {
        Self {
            sink,
            identity,
            total_bytes,
            state: Mutex::new(UploadProgressState::default()),
        }
    }

    fn report(&self, bytes: u64, path: &str) {
        self.report_at(bytes, path, Instant::now());
    }

    fn report_at(&self, bytes: u64, path: &str, now: Instant) {
        let mut state = self.state.lock().unwrap();
        state.uploaded_bytes = state.uploaded_bytes.saturating_add(bytes);
        state.current_path = Some(path.to_owned());
        if !should_emit_upload_progress(state.last_emitted_at, now, false) {
            return;
        }
        state.last_emitted_at = Some(now);
        emit_upload_status(
            self.sink.as_ref(),
            &self.identity,
            state.uploaded_bytes,
            self.total_bytes,
            state.current_path.clone(),
        );
    }

    fn force_emit(&self, success: bool) {
        self.force_emit_at(Instant::now(), success);
    }

    fn force_emit_at(&self, now: Instant, success: bool) {
        let mut state = self.state.lock().unwrap();
        if success {
            debug_assert_eq!(state.uploaded_bytes, self.total_bytes);
            state.uploaded_bytes = self.total_bytes;
        }
        state.last_emitted_at = Some(now);
        emit_upload_status(
            self.sink.as_ref(),
            &self.identity,
            state.uploaded_bytes,
            self.total_bytes,
            state.current_path.clone(),
        );
    }

    #[cfg(test)]
    fn uploaded_bytes(&self) -> u64 {
        self.state.lock().unwrap().uploaded_bytes
    }
}

fn emit_terminal_result(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    project: &ReleasePackageEnvironmentConfig,
    result: Result<PipelineSummary, PipelineError>,
    emit_package_logs: bool,
) {
    stop_run_follow(&identity.run_id);
    let (status, archive_path, mut error, retry_descriptor) = match result {
        Ok(summary) => (
            summary.status,
            summary
                .archive_path
                .map(|path| path.to_string_lossy().into_owned()),
            summary.error,
            summary.retry_descriptor,
        ),
        Err(PipelineError::Cancelled { .. }) => ("cancelled", None, None, None),
        Err(PipelineError::Failed { message }) => ("failed", None, Some(message), None),
    };
    #[cfg(not(test))]
    if let Err(error) =
        crate::tools::action_center::finish_release_package_run(&identity.run_id, status)
    {
        eprintln!(
            "action-center terminal update failed for run {}: {error}",
            identity.run_id
        );
    }
    if emit_package_logs
        && archive_path.is_some()
        && matches!(status, "succeeded" | "partially_succeeded")
    {
        for phase in ["frontend", "backend"] {
            emit_system_log(sink, identity, phase, "已完成打包");
        }
    }
    let retry_token = match retry_descriptor {
        Some(descriptor) => match issue_retry(project.id, &identity.run_id, descriptor) {
            Ok(token) => Some(token),
            Err(retry_error) => {
                let message = format!("创建上传重试任务失败：{retry_error}");
                error = Some(match error {
                    Some(error) => format!("{error}；{message}"),
                    None => message,
                });
                None
            }
        },
        None => None,
    };
    let command_retry_token = if status == "upload_succeeded_command_failed" {
        take_command_retry_token(&identity.run_id)
    } else {
        None
    };
    sink.status(StatusEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        status: status.into(),
        phase: "overall".into(),
        archive_path: archive_path.clone(),
        error: error.clone(),
        uploaded_bytes: None,
        total_bytes: None,
        current_path: None,
        retry_token,
        command_retry_token,
        command_target: None,
        command_status: None,
        persistence_warning: None,
    });
    if let Some(notification) = build_release_package_notification(
        &identity.run_id,
        identity.environment_id,
        identity.environment,
        identity.project_id,
        &identity.project_name,
        project.package_type,
        "overall",
        status,
        archive_path,
        error,
    ) {
        sink.notification(notification);
    }
}

fn emit_system_log(sink: &dyn EventSink, identity: &RunIdentity, phase: &str, line: &str) {
    sink.log(LogEvent {
        run_id: identity.run_id.clone(),
        environment_id: identity.environment_id,
        project_id: identity.project_id,
        environment: identity.environment,
        phase: phase.into(),
        stream: "system".into(),
        line: line.into(),
    });
}

fn run_command_phase(
    identity: &RunIdentity,
    phase: &'static str,
    cwd: &Path,
    command: &str,
    success_keyword: Option<&str>,
    cancelled: CancellationToken,
    pid: Arc<Mutex<Option<u32>>>,
    sink: Arc<dyn EventSink>,
) -> Result<CommandOutcome, PipelineError> {
    if cancelled.is_cancelled() {
        return Err(PipelineError::Cancelled { phase });
    }
    emit_status(sink.as_ref(), identity, "running", phase, None, None);
    emit_system_log(sink.as_ref(), identity, phase, "开始执行构建命令");
    let event_identity = identity.clone();
    let event_phase = phase.to_owned();
    let event_sink = sink.clone();
    run_powershell(
        cwd,
        command,
        success_keyword,
        cancelled,
        pid,
        Arc::new(move |stream, line| {
            event_sink.log(LogEvent {
                run_id: event_identity.run_id.clone(),
                environment_id: event_identity.environment_id,
                project_id: event_identity.project_id,
                environment: event_identity.environment,
                phase: event_phase.clone(),
                stream: stream.into(),
                line,
            });
        }),
    )
    .map_err(|error| match error {
        CommandError::Cancelled => PipelineError::Cancelled { phase },
        error => PipelineError::Failed {
            message: error.message(),
        },
    })
}

fn target_phase(target: ReleaseTarget) -> &'static str {
    match target {
        ReleaseTarget::Frontend => "frontend",
        ReleaseTarget::Backend => "backend",
    }
}

fn target_label(target: ReleaseTarget) -> &'static str {
    match target {
        ReleaseTarget::Frontend => "\u{524d}\u{7aef}",
        ReleaseTarget::Backend => "\u{540e}\u{7aef}",
    }
}

fn archive_pipeline_error(error: ArchiveError, phase: &'static str) -> PipelineError {
    match error {
        ArchiveError::Cancelled => PipelineError::Cancelled { phase },
        ArchiveError::Failed(message) => PipelineError::Failed { message },
        ArchiveError::CommittedWithWarning { warning, .. } => {
            // 该变体只由 ArchiveSession::commit 产生，并在本地归档提交点单独消费。
            // 此处保留防御性降级，避免未来新增调用方静默丢失警告。
            PipelineError::Failed { message: warning }
        }
    }
}

#[derive(Clone, Debug)]
struct BuiltTarget {
    target: ReleaseTarget,
    source_path: PathBuf,
    artifact_mode: String,
}

#[derive(Debug)]
struct BuildSummary {
    status: &'static str,
    built_targets: Vec<BuiltTarget>,
    selected_count: usize,
    error: Option<String>,
}

fn run_target(
    target: ReleaseTarget,
    identity: &RunIdentity,
    project: &ReleasePackageEnvironmentConfig,
    cancelled: CancellationToken,
    pid: Arc<Mutex<Option<u32>>>,
    sink: Arc<dyn EventSink>,
) -> Result<BuiltTarget, PipelineError> {
    let phase = target_phase(target);
    let (project_path, command, success_keyword, artifact_path) = match target {
        ReleaseTarget::Frontend => (
            PathBuf::from(&project.frontend_project_path),
            project.frontend_build_command.as_str(),
            project.frontend_success_keyword.trim(),
            project.frontend_artifact_path.as_str(),
        ),
        ReleaseTarget::Backend => (
            PathBuf::from(&project.backend_project_path),
            project.backend_build_command.as_str(),
            project.backend_success_keyword.trim(),
            project.backend_artifact_path.as_str(),
        ),
    };
    let outcome = run_command_phase(
        identity,
        phase,
        &project_path,
        command,
        (!success_keyword.is_empty()).then_some(success_keyword),
        cancelled.clone(),
        pid,
        sink.clone(),
    )?;
    if !outcome.success_keyword_matched {
        return Err(PipelineError::Failed {
            message: format!(
                "{}\u{6784}\u{5efa}\u{547d}\u{4ee4}\u{9000}\u{51fa}\u{6210}\u{529f}\u{ff0c}\u{4f46}\u{65e5}\u{5fd7}\u{672a}\u{5339}\u{914d}\u{6210}\u{529f}\u{5173}\u{952e}\u{5b57}\u{ff1a}{}",
                target_label(target),
                success_keyword
            ),
        });
    }
    let artifact = resolve_artifact_path(&project_path, artifact_path);
    match target {
        ReleaseTarget::Frontend if !artifact.is_dir() => {
            return Err(PipelineError::Failed {
                message: "前端产物必须是文件夹".into(),
            });
        }
        ReleaseTarget::Backend if !artifact.is_file() => {
            return Err(PipelineError::Failed {
                message: "后端产物必须是文件".into(),
            });
        }
        _ => {}
    }
    Ok(BuiltTarget {
        target,
        source_path: artifact,
        artifact_mode: match target {
            ReleaseTarget::Frontend => project.frontend_artifact_mode.clone(),
            ReleaseTarget::Backend => "file".into(),
        },
    })
}

fn emit_target_result(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    target: ReleaseTarget,
    result: &Result<BuiltTarget, PipelineError>,
) {
    let phase = target_phase(target);
    match result {
        Ok(_) => emit_status(sink, identity, "succeeded", phase, None, None),
        Err(PipelineError::Cancelled { .. }) => {
            emit_status(sink, identity, "cancelled", phase, None, None)
        }
        Err(PipelineError::Failed { message }) => {
            emit_status(sink, identity, "failed", phase, None, Some(message.clone()))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandSnapshot {
    target: ReleaseTarget,
    command: String,
}

impl CommandSnapshot {
    fn new(target: ReleaseTarget, command: impl Into<String>) -> Self {
        Self {
            target,
            command: command.into(),
        }
    }
}

#[derive(Debug)]
struct PipelineSummary {
    status: &'static str,
    archive_path: Option<PathBuf>,
    manifests: Vec<ArtifactManifest>,
    error: Option<String>,
    retry_descriptor: Option<RetryDescriptor>,
    remote_committed: bool,
    local_committed: bool,
    failed_commands: Vec<CommandSnapshot>,
}

#[derive(Clone, Debug)]
struct RetryDescriptor {
    manifests: Vec<ArtifactManifest>,
    commands: Vec<CommandSnapshot>,
}

#[derive(Clone, Debug)]
struct RetryJob {
    environment_id: i64,
    source_run_id: String,
    descriptor: RetryDescriptor,
}

impl RetryJob {
    #[cfg(test)]
    fn from_manifests(environment_id: i64, manifests: Vec<ArtifactManifest>) -> Self {
        Self {
            environment_id,
            source_run_id: "test-source".into(),
            descriptor: RetryDescriptor {
                manifests,
                commands: Vec::new(),
            },
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CommandAuthBinding {
    pub(crate) environment_id: i64,
    pub(crate) endpoint: RemoteEndpoint,
    pub(crate) auth_type: String,
    pub(crate) vault_entry_id: Option<i64>,
    pub(crate) private_key_path: String,
    pub(crate) fingerprint_sha256: String,
}

impl CommandAuthBinding {
    fn from_preflight(binding: &PreflightBinding, fingerprint_sha256: &str) -> Self {
        Self {
            environment_id: binding.environment_id,
            endpoint: binding.endpoint.clone(),
            auth_type: binding.auth_type.clone(),
            vault_entry_id: binding.vault_entry_id,
            private_key_path: binding.private_key_path.clone(),
            fingerprint_sha256: fingerprint_sha256.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
struct CommandRetryJob {
    environment_id: i64,
    source_run_id: String,
    binding: CommandAuthBinding,
    failed_commands: Vec<CommandSnapshot>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PreparedCommandRetry {
    pub(crate) targets: Vec<ReleaseTarget>,
    pub(crate) binding: CommandAuthBinding,
    failed_commands: Vec<CommandSnapshot>,
    source_run_id: String,
}

static COMMAND_RETRIES: OnceLock<Mutex<HashMap<String, CommandRetryJob>>> = OnceLock::new();

fn command_retries() -> &'static Mutex<HashMap<String, CommandRetryJob>> {
    COMMAND_RETRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

static COMMAND_RETRY_TOKENS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn command_retry_tokens() -> &'static Mutex<HashMap<String, String>> {
    COMMAND_RETRY_TOKENS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_command_retry_token(run_id: &str, token: String) -> Result<(), String> {
    let mut tokens = match command_retry_tokens().lock() {
        Ok(tokens) => tokens,
        Err(_) => {
            if let Ok(mut retries) = command_retries().lock() {
                retries.remove(&token);
            }
            return Err("命令重试令牌登记失败".into());
        }
    };
    tokens.insert(run_id.to_string(), token);
    Ok(())
}

fn append_pipeline_error(summary: &mut PipelineSummary, message: String) {
    summary.error = Some(match summary.error.take() {
        Some(existing) if !existing.is_empty() => format!("{existing}；{message}"),
        _ => message,
    });
}

fn take_command_retry_token(run_id: &str) -> Option<String> {
    command_retry_tokens()
        .lock()
        .ok()
        .and_then(|mut tokens| tokens.remove(run_id))
}

fn validate_failed_commands(commands: &[CommandSnapshot]) -> Result<(), String> {
    if commands.is_empty() {
        return Err("没有可重试的失败上传后命令".into());
    }
    if commands
        .iter()
        .any(|snapshot| snapshot.command.trim().is_empty())
        || commands.iter().enumerate().any(|(index, snapshot)| {
            commands[..index]
                .iter()
                .any(|other| other.target == snapshot.target)
        })
    {
        return Err("失败上传后命令快照无效".into());
    }
    Ok(())
}

fn issue_command_retry(
    environment_id: i64,
    source_run_id: &str,
    binding: CommandAuthBinding,
    failed_commands: Vec<CommandSnapshot>,
) -> Result<String, String> {
    if SHUTTING_DOWN.load(Ordering::Acquire) {
        return Err("应用正在退出，不能创建命令重试任务".into());
    }
    if binding.environment_id != environment_id {
        return Err("命令重试令牌与环境快照不匹配".into());
    }
    validate_failed_commands(&failed_commands)?;
    let token = uuid::Uuid::new_v4().to_string();
    command_retries()
        .lock()
        .map_err(|_| "命令重试任务存储不可用".to_string())?
        .insert(
            token.clone(),
            CommandRetryJob {
                environment_id,
                source_run_id: source_run_id.into(),
                binding,
                failed_commands,
            },
        );
    Ok(token)
}

pub(crate) fn prepare_command_retry(
    token: &str,
    environment_id: i64,
) -> Result<PreparedCommandRetry, String> {
    let retries = command_retries()
        .lock()
        .map_err(|_| "命令重试任务存储不可用".to_string())?;
    let retry = retries
        .get(token)
        .ok_or_else(|| "命令重试令牌无效或已使用".to_string())?;
    if retry.environment_id != environment_id {
        return Err("命令重试令牌与当前环境不匹配".into());
    }
    Ok(PreparedCommandRetry {
        targets: retry
            .failed_commands
            .iter()
            .map(|command| command.target)
            .collect(),
        binding: retry.binding.clone(),
        failed_commands: retry.failed_commands.clone(),
        source_run_id: retry.source_run_id.clone(),
    })
}

fn consume_command_retry(token: &str, environment_id: i64) -> Result<CommandRetryJob, String> {
    let mut retries = command_retries()
        .lock()
        .map_err(|_| "命令重试任务存储不可用".to_string())?;
    let retry = retries
        .get(token)
        .ok_or_else(|| "命令重试令牌无效或已使用".to_string())?;
    if retry.environment_id != environment_id {
        return Err("命令重试令牌与当前环境不匹配".into());
    }
    retries
        .remove(token)
        .ok_or_else(|| "命令重试令牌无效或已使用".to_string())
}

fn finish_command_retry(
    job: CommandRetryJob,
    source_run_id: &str,
    failed_commands: Vec<CommandSnapshot>,
) -> Result<String, String> {
    issue_command_retry(
        job.environment_id,
        source_run_id,
        job.binding,
        failed_commands,
    )
}

static RETRY_JOBS: OnceLock<Mutex<HashMap<String, RetryJob>>> = OnceLock::new();

fn retry_jobs() -> &'static Mutex<HashMap<String, RetryJob>> {
    RETRY_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn issue_retry(
    environment_id: i64,
    source_run_id: &str,
    descriptor: RetryDescriptor,
) -> Result<String, String> {
    let token = uuid::Uuid::new_v4().to_string();
    retry_jobs()
        .lock()
        .map_err(|_| "上传重试任务存储不可用".to_string())?
        .insert(
            token.clone(),
            RetryJob {
                environment_id,
                source_run_id: source_run_id.into(),
                descriptor,
            },
        );
    Ok(token)
}

fn consume_retry(token: &str, environment_id: i64) -> Result<RetryJob, String> {
    let mut retries = retry_jobs()
        .lock()
        .map_err(|_| "上传重试任务存储不可用".to_string())?;
    let retry = retries
        .get(token)
        .ok_or_else(|| "上传重试令牌无效或已使用".to_string())?;
    if retry.environment_id != environment_id {
        return Err("上传重试令牌与当前环境不匹配".into());
    }
    retries
        .remove(token)
        .ok_or_else(|| "上传重试令牌无效或已使用".to_string())
}

pub(crate) fn retry_targets(
    token: &str,
    environment_id: i64,
) -> Result<Vec<ReleaseTarget>, String> {
    let retries = retry_jobs()
        .lock()
        .map_err(|_| "上传重试任务存储不可用".to_string())?;
    let retry = retries
        .get(token)
        .filter(|retry| retry.environment_id == environment_id)
        .ok_or_else(|| "上传重试令牌无效或与当前环境不匹配".to_string())?;
    Ok(retry
        .descriptor
        .manifests
        .iter()
        .map(|manifest| manifest.target)
        .collect())
}

fn package_can_upload(summary: &PipelineSummary) -> bool {
    summary.status == "succeeded" && !summary.manifests.is_empty()
}

fn build_upload_summary(summary: BuildSummary) -> Result<PipelineSummary, PipelineError> {
    let mut manifests = Vec::with_capacity(summary.built_targets.len());
    for built in summary.built_targets {
        let manifest = match built.target {
            ReleaseTarget::Frontend => {
                ArtifactManifest::from_directory(built.target, &built.source_path)
            }
            ReleaseTarget::Backend => ArtifactManifest::from_file(built.target, &built.source_path),
        }
        .map_err(|message| PipelineError::Failed { message })?;
        manifests.push(manifest);
    }
    Ok(PipelineSummary {
        status: summary.status,
        archive_path: None,
        manifests,
        error: summary.error,
        retry_descriptor: None,
        remote_committed: false,
        local_committed: false,
        failed_commands: Vec::new(),
    })
}

fn combine_package_and_deploy(
    mut summary: PipelineSummary,
    deploy_result: Result<(), DeployError>,
) -> PipelineSummary {
    match deploy_result {
        Ok(()) => {
            summary.remote_committed = true;
            summary
        }
        Err(error) if error.committed => {
            let recovery = if error.recovery_paths.is_empty() {
                String::new()
            } else {
                format!("；需人工检查：{}", error.recovery_paths.join("、"))
            };
            let warning = format!("{}{recovery}", error.message);
            summary.error = Some(match summary.error.take() {
                Some(existing) => format!("{existing}；{warning}"),
                None => warning,
            });
            summary.retry_descriptor = None;
            summary.remote_committed = true;
            summary
        }
        Err(error) if error.cancelled => {
            summary.status = "cancelled";
            if !error.recovery_paths.is_empty() {
                let warning = format!(
                    "{}；需人工检查：{}",
                    error.message,
                    error.recovery_paths.join("、")
                );
                summary.error = Some(match summary.error.take() {
                    Some(existing) => format!("{existing}；{warning}"),
                    None => warning,
                });
            }
            summary.retry_descriptor = None;
            summary.remote_committed = false;
            summary
        }
        Err(error) => {
            let recovery = if error.recovery_paths.is_empty() {
                String::new()
            } else {
                format!("；需人工检查：{}", error.recovery_paths.join("、"))
            };
            summary.status = "package_succeeded_upload_failed";
            summary.error = Some(format!("{}{recovery}", error.message));
            summary.retry_descriptor = Some(RetryDescriptor {
                manifests: summary.manifests.clone(),
                commands: Vec::new(),
            });
            summary.remote_committed = false;
            summary
        }
    }
}

fn resolve_deployment_result(
    summary: PipelineSummary,
    deploy_result: Result<DeploymentSuccess, DeployError>,
) -> (PipelineSummary, Option<Box<dyn RemoteFs>>) {
    match deploy_result {
        Ok(success) => {
            let deploy_result = match success.warning {
                Some(warning) => Err(warning),
                None => Ok(()),
            };
            (
                combine_package_and_deploy(summary, deploy_result),
                Some(success.control),
            )
        }
        Err(error) => (combine_package_and_deploy(summary, Err(error)), None),
    }
}

fn preserve_retry_commands(
    mut summary: PipelineSummary,
    commands: Vec<CommandSnapshot>,
) -> PipelineSummary {
    if summary.status == "package_succeeded_upload_failed" {
        if let Some(descriptor) = summary.retry_descriptor.as_mut() {
            descriptor.commands = commands;
        }
    }
    summary
}

fn configured_post_upload_commands(
    project: &ReleasePackageEnvironmentConfig,
    manifests: &[ArtifactManifest],
) -> Vec<CommandSnapshot> {
    [ReleaseTarget::Frontend, ReleaseTarget::Backend]
        .into_iter()
        .filter(|target| manifests.iter().any(|manifest| manifest.target == *target))
        .filter_map(|target| {
            let command = match target {
                ReleaseTarget::Frontend => project.frontend_post_upload_command.trim(),
                ReleaseTarget::Backend => project.backend_post_upload_command.trim(),
            };
            (!command.is_empty()).then(|| CommandSnapshot::new(target, command))
        })
        .collect()
}

fn emit_cancelled_command_statuses(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    commands: &[CommandSnapshot],
    message: &str,
) {
    for snapshot in commands {
        emit_command_status(
            sink,
            identity,
            snapshot.target,
            "cancelled",
            Some(message.into()),
        );
    }
}

fn run_post_upload_commands(
    identity: &RunIdentity,
    mut summary: PipelineSummary,
    mut commands: Vec<CommandSnapshot>,
    mut control: Box<dyn RemoteFs>,
    cancelled: CancellationToken,
    command_timeout: Duration,
    sink: Arc<dyn EventSink>,
) -> PipelineSummary {
    if !summary.remote_committed {
        return summary;
    }

    for manifest in &summary.manifests {
        if !commands
            .iter()
            .any(|command| command.target == manifest.target)
        {
            emit_command_status(sink.as_ref(), identity, manifest.target, "skipped", None);
        }
    }
    if commands.is_empty() {
        return summary;
    }

    commands.sort_by_key(|snapshot| match snapshot.target {
        ReleaseTarget::Frontend => 0,
        ReleaseTarget::Backend => 1,
    });
    let mut failed = Vec::new();

    for (index, snapshot) in commands.iter().enumerate() {
        if cancelled.is_cancelled() {
            let message = "服务器文件已上传，上传后命令未全部完成，已按用户请求取消";
            emit_cancelled_command_statuses(sink.as_ref(), identity, &commands[index..], message);
            summary.status = "cancelled";
            summary.error = Some(message.into());
            summary.failed_commands.clear();
            summary.retry_descriptor = None;
            return summary;
        }

        let label = target_label(snapshot.target);
        emit_command_status(sink.as_ref(), identity, snapshot.target, "running", None);
        emit_system_log(
            sink.as_ref(),
            identity,
            "upload",
            &format!("[{label}命令] 开始执行上传后命令"),
        );
        let event_sink = Arc::clone(&sink);
        let event_identity = identity.clone();
        let prefix = format!("[{label}命令]");
        let result = control.execute_command_with_timeout(
            &snapshot.command,
            &cancelled,
            command_timeout,
            &mut move |stream, line| {
                event_sink.log(LogEvent {
                    run_id: event_identity.run_id.clone(),
                    environment_id: event_identity.environment_id,
                    project_id: event_identity.project_id,
                    environment: event_identity.environment,
                    phase: "upload".into(),
                    stream: stream.into(),
                    line: format!("{prefix}[{stream}] {line}"),
                });
            },
        );

        if cancelled.is_cancelled() || matches!(&result, Err(error) if error.cancelled) {
            let message = "服务器文件已上传，上传后命令未全部完成，已按用户请求取消";
            emit_cancelled_command_statuses(sink.as_ref(), identity, &commands[index..], message);
            summary.status = "cancelled";
            summary.error = Some(message.into());
            summary.failed_commands.clear();
            summary.retry_descriptor = None;
            return summary;
        }

        match result {
            Ok(result) if result.exit_code == 0 => {
                emit_system_log(
                    sink.as_ref(),
                    identity,
                    "upload",
                    &format!("[{label}命令] 上传后命令执行成功"),
                );
                emit_command_status(sink.as_ref(), identity, snapshot.target, "succeeded", None);
            }
            Ok(result) => {
                let error = format!("上传后命令执行失败，退出码：{}", result.exit_code);
                emit_system_log(
                    sink.as_ref(),
                    identity,
                    "upload",
                    &format!("[{label}命令] {error}"),
                );
                emit_command_status(
                    sink.as_ref(),
                    identity,
                    snapshot.target,
                    "failed",
                    Some(error),
                );
                failed.push(snapshot.clone());
            }
            Err(error) => {
                let message = format!("上传后命令执行失败：{}", error.message);
                emit_system_log(
                    sink.as_ref(),
                    identity,
                    "upload",
                    &format!("[{label}命令] {message}"),
                );
                emit_command_status(
                    sink.as_ref(),
                    identity,
                    snapshot.target,
                    "failed",
                    Some(message),
                );
                failed.push(snapshot.clone());
            }
        }
    }

    if !failed.is_empty() {
        summary.status = "upload_succeeded_command_failed";
        let command_error = "服务器文件已上传，但上传后命令未全部成功";
        summary.error = Some(match summary.error.take() {
            Some(existing) => format!("{existing}；{command_error}"),
            None => command_error.into(),
        });
        summary.retry_descriptor = None;
        summary.failed_commands = failed;
    }
    summary
}

const HEALTH_CHECK_RETRY_INTERVAL: Duration = Duration::from_secs(10);

fn wait_for_health_check_retry(cancelled: &CancellationToken) -> bool {
    let deadline = Instant::now() + HEALTH_CHECK_RETRY_INTERVAL;
    while Instant::now() < deadline {
        if cancelled.is_cancelled() {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    !cancelled.is_cancelled()
}

fn probe_health_check(url: &str) -> Result<u16, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_send_request(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(5)))
        .build()
        .into();
    match agent.get(url).call() {
        Ok(response) => Ok(response.status().as_u16()),
        Err(ureq::Error::StatusCode(status)) => Ok(status),
        Err(error) => Err(error.to_string()),
    }
}

fn sanitized_health_check_url(value: &str) -> String {
    let Ok(mut url) = url::Url::parse(value) else {
        return value.split(['?', '#']).next().unwrap_or(value).to_string();
    };
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

fn run_health_check_with<P, W>(
    identity: &RunIdentity,
    mut summary: PipelineSummary,
    url: &str,
    max_retries: u32,
    cancelled: &CancellationToken,
    sink: &dyn EventSink,
    mut probe: P,
    mut wait: W,
) -> PipelineSummary
where
    P: FnMut(&str) -> Result<u16, String>,
    W: FnMut(&CancellationToken) -> bool,
{
    if !summary.remote_committed || summary.status != "succeeded" {
        return summary;
    }

    let attempts = max_retries.saturating_add(1);
    emit_status(sink, identity, "running", "upload", None, None);
    let display_url = sanitized_health_check_url(url);
    emit_system_log(
        sink,
        identity,
        "upload",
        &format!("[健康检查] 开始检测 {display_url}"),
    );
    let mut last_error = String::new();
    for attempt in 1..=attempts {
        if cancelled.is_cancelled() {
            summary.status = "cancelled";
            summary.error = Some("服务器文件已部署，健康检查已按用户请求取消".into());
            return summary;
        }
        match probe(url) {
            Ok(status) if (200..300).contains(&status) => {
                emit_system_log(
                    sink,
                    identity,
                    "upload",
                    &format!("[健康检查] 第 {attempt}/{attempts} 次检测成功，HTTP {status}"),
                );
                return summary;
            }
            Ok(status) => {
                last_error = format!("HTTP {status}");
            }
            Err(error) => {
                last_error = error;
            }
        }
        emit_system_log(
            sink,
            identity,
            "upload",
            &format!("[健康检查] 第 {attempt}/{attempts} 次检测失败：{last_error}"),
        );
        if attempt < attempts {
            emit_system_log(sink, identity, "upload", "[健康检查] 10 秒后重试");
            if !wait(cancelled) {
                summary.status = "cancelled";
                summary.error = Some("服务器文件已部署，健康检查已按用户请求取消".into());
                return summary;
            }
        }
    }

    summary.status = "deployed_health_check_failed";
    append_pipeline_error(
        &mut summary,
        format!("已部署但是验证失败：健康检查共检测 {attempts} 次，最后一次失败：{last_error}"),
    );
    summary
}

fn run_health_check(
    identity: &RunIdentity,
    summary: PipelineSummary,
    project: &ReleasePackageEnvironmentConfig,
    cancelled: &CancellationToken,
    sink: &dyn EventSink,
) -> PipelineSummary {
    if !project.health_check_enabled {
        return summary;
    }
    run_health_check_with(
        identity,
        summary,
        &project.health_check_url,
        project.health_check_max_retries,
        &cancelled,
        sink,
        probe_health_check,
        wait_for_health_check_retry,
    )
}

fn validate_remote_overwrite(
    consumed: &ConsumedPreflight,
    confirmed: &[ReleaseTarget],
) -> Result<(), String> {
    let expected = consumed
        .expected_existing_targets
        .iter()
        .map(|target| match target {
            RemoteTarget::Frontend => ReleaseTarget::Frontend,
            RemoteTarget::Backend => ReleaseTarget::Backend,
        })
        .collect::<Vec<_>>();
    if expected.len() != confirmed.len()
        || expected.iter().any(|target| !confirmed.contains(target))
    {
        return Err("远端覆盖确认与预检结果不一致，请重新确认".into());
    }
    Ok(())
}

pub(crate) struct DeployAuthorization {
    consumed: ConsumedPreflight,
}

pub(crate) enum RuntimeStartRequest {
    LocalArchive {
        output_root: PathBuf,
        folder_name: String,
        overwrite_existing: bool,
    },
    ServerUpload {
        deploy_authorization: DeployAuthorization,
    },
}

pub(crate) fn consume_deploy_authorization(
    token: &str,
    binding: &PreflightBinding,
    confirmed_overwrites: &[ReleaseTarget],
) -> Result<DeployAuthorization, String> {
    let consumed = consume_preflight(token, binding)?;
    validate_remote_overwrite(&consumed, confirmed_overwrites)?;
    Ok(DeployAuthorization { consumed })
}

fn build_deployment_request(
    run_id: &str,
    summary: &PipelineSummary,
    consumed: &ConsumedPreflight,
) -> Result<DeploymentRequest, DeployError> {
    build_manifest_deployment_request(run_id, &summary.manifests, consumed)
}

fn build_manifest_deployment_request(
    run_id: &str,
    manifests: &[ArtifactManifest],
    consumed: &ConsumedPreflight,
) -> Result<DeploymentRequest, DeployError> {
    if manifests.len() != consumed.binding.targets.len() {
        return Err(DeployError::failed(
            "部署产物目标与远端预检目标不一致，请重新预检",
        ));
    }
    let mut targets = Vec::with_capacity(manifests.len());
    for manifest in manifests {
        let remote_target = match manifest.target {
            ReleaseTarget::Frontend => RemoteTarget::Frontend,
            ReleaseTarget::Backend => RemoteTarget::Backend,
        };
        if !consumed.binding.targets.contains(&remote_target) {
            return Err(DeployError::failed(
                "部署产物目标与远端预检目标不一致，请重新预检",
            ));
        }
        let remote_path = match manifest.target {
            ReleaseTarget::Frontend => consumed.binding.frontend_remote_dir.clone(),
            ReleaseTarget::Backend => consumed.binding.backend_remote_path.clone(),
        };
        targets.push(DeploymentTarget {
            manifest: manifest.clone(),
            remote_path,
            expected_exists: consumed.expected_existing_targets.contains(&remote_target),
            frontend_archive: None,
        });
    }
    Ok(DeploymentRequest {
        run_id: run_id.to_owned(),
        targets,
    })
}

fn build_retry_deployment_request(
    run_id: &str,
    retry: &RetryJob,
    consumed: &ConsumedPreflight,
) -> Result<DeploymentRequest, DeployError> {
    for manifest in &retry.descriptor.manifests {
        if manifest.verify_source().is_err() {
            return Err(DeployError::failed("部署产物在打包后发生变化，请重新打包"));
        }
    }
    build_manifest_deployment_request(run_id, &retry.descriptor.manifests, consumed)
}

fn run_deployment_phase(
    identity: &RunIdentity,
    project: &ReleasePackageEnvironmentConfig,
    summary: PipelineSummary,
    authorization: DeployAuthorization,
    cancelled: CancellationToken,
    upload_stop: CancellationToken,
    ssh_sockets: &Arc<SshSocketRegistry>,
    sink: Arc<dyn EventSink>,
    remote_log_sink: Arc<dyn RemoteLogSink>,
) -> PipelineSummary {
    if !package_can_upload(&summary) {
        return summary;
    }
    let commands = configured_post_upload_commands(project, &summary.manifests);
    let request =
        match build_deployment_request(&identity.run_id, &summary, &authorization.consumed) {
            Ok(request) => request,
            Err(error) => {
                return preserve_retry_commands(
                    combine_package_and_deploy(summary, Err(error)),
                    commands,
                );
            }
        };
    let summary = execute_deployment_request(
        identity,
        summary,
        request,
        commands,
        Duration::from_secs(u64::from(project.post_upload_command_timeout_seconds)),
        authorization.consumed,
        cancelled.clone(),
        upload_stop,
        ssh_sockets,
        Arc::clone(&sink),
        Arc::clone(&remote_log_sink),
        &project.backend_log_path,
    );
    run_health_check(identity, summary, project, &cancelled, sink.as_ref())
}

/// 判断本次部署是否包含后端目标且后端已提交。
fn committed_backend(summary: &PipelineSummary) -> bool {
    summary.remote_committed
        && summary
            .manifests
            .iter()
            .any(|manifest| manifest.target == ReleaseTarget::Backend)
}

fn execute_deployment_request(
    identity: &RunIdentity,
    summary: PipelineSummary,
    mut request: DeploymentRequest,
    commands: Vec<CommandSnapshot>,
    command_timeout: Duration,
    consumed: ConsumedPreflight,
    cancelled: CancellationToken,
    upload_stop: CancellationToken,
    ssh_sockets: &Arc<SshSocketRegistry>,
    sink: Arc<dyn EventSink>,
    remote_log_sink: Arc<dyn RemoteLogSink>,
    backend_log_path: &str,
) -> PipelineSummary {
    if let Err(error) =
        prepare_frontend_transfers(identity, &mut request, &cancelled, sink.as_ref())
    {
        ssh_sockets.clear();
        return preserve_retry_commands(combine_package_and_deploy(summary, Err(error)), commands);
    }
    let total_bytes = request
        .targets
        .iter()
        .map(DeploymentTarget::transfer_bytes)
        .sum();
    emit_system_log(sink.as_ref(), identity, "upload", "开始上传服务器");
    let reporter = Arc::new(UploadProgressReporter::new(
        Arc::clone(&sink),
        identity.clone(),
        total_bytes,
    ));
    reporter.force_emit(false);
    let progress = {
        let reporter = Arc::clone(&reporter);
        Arc::new(move |bytes: u64, path: &str| reporter.report(bytes, path))
            as Arc<dyn Fn(u64, &str) + Send + Sync>
    };
    let event = {
        let sink = Arc::clone(&sink);
        let identity = identity.clone();
        Arc::new(move |event: DeployEvent| match event {
            DeployEvent::FrontendArchiveUploaded { duration } => emit_system_log(
                sink.as_ref(),
                &identity,
                "upload",
                &format!(
                    "[前端传输] tar.gz 上传完成，耗时 {} ms",
                    duration.as_millis()
                ),
            ),
            DeployEvent::FrontendArchiveExtracted { duration } => emit_system_log(
                sink.as_ref(),
                &identity,
                "upload",
                &format!(
                    "[前端传输] 远端 tar.gz 解压完成，耗时 {} ms",
                    duration.as_millis()
                ),
            ),
        }) as Arc<dyn Fn(DeployEvent) + Send + Sync>
    };
    let binding = Arc::new(consumed.binding);
    let expected_fingerprint = Arc::new(consumed.expected_fingerprint);
    let secret = Arc::new(Mutex::new(consumed.secret));
    let connect_remote = {
        let binding = Arc::clone(&binding);
        let expected_fingerprint = Arc::clone(&expected_fingerprint);
        let secret = Arc::clone(&secret);
        let ssh_sockets = Arc::clone(ssh_sockets);
        Arc::new(move || -> Result<Box<dyn RemoteFs>, DeployError> {
            let secret = secret
                .lock()
                .map_err(|_| DeployError::failed("SSH 认证状态不可用"))?;
            Ok(Box::new(SftpRemoteFs::connect(
                binding.as_ref(),
                expected_fingerprint.as_ref(),
                &secret,
                ssh_sockets.as_ref(),
            )?))
        })
    };
    let deploy_result = (|| -> Result<DeploymentSuccess, DeployError> {
        let plan = DeploymentPlan::new(request)?;
        let mut remotes = Vec::with_capacity(plan.target_count());
        for _ in 0..plan.target_count() {
            remotes.push(connect_remote()?);
        }
        let interrupt_transport = {
            let ssh_sockets = Arc::clone(ssh_sockets);
            Arc::new(move || ssh_sockets.shutdown_all()) as Arc<dyn Fn() + Send + Sync>
        };
        let recover_remote = {
            let connect_remote = Arc::clone(&connect_remote);
            let ssh_sockets = Arc::clone(ssh_sockets);
            Arc::new(move || {
                ssh_sockets.reset_after_shutdown();
                connect_remote()
            }) as Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, DeployError> + Send + Sync>
        };
        deploy_parallel(
            remotes,
            plan,
            cancelled.clone(),
            upload_stop,
            progress,
            event,
            interrupt_transport,
            recover_remote,
        )
    })();
    reporter.force_emit(deploy_result.is_ok());
    let retry_commands = commands.clone();
    let (mut summary, control) = resolve_deployment_result(summary, deploy_result);
    summary = preserve_retry_commands(summary, retry_commands);
    if summary.remote_committed && should_auto_follow(committed_backend(&summary), backend_log_path)
    {
        let connector = {
            let binding = Arc::clone(&binding);
            let expected_fingerprint = Arc::clone(&expected_fingerprint);
            let secret = Arc::clone(&secret);
            let ssh_sockets = Arc::clone(ssh_sockets);
            Arc::new(move || -> Result<Box<dyn RemoteFs>, String> {
                let secret = secret
                    .lock()
                    .map_err(|_| "SSH 认证状态不可用".to_string())?;
                super::release_package_remote::connect_command_remote_fs(
                    &binding.endpoint,
                    &binding.private_key_path,
                    &expected_fingerprint,
                    &secret,
                    ssh_sockets.as_ref(),
                )
            }) as Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>
        };
        attach_run_follow(
            &identity.run_id,
            identity.environment_id,
            identity.project_id,
            identity.environment,
            backend_log_path,
            connector,
            Arc::clone(&remote_log_sink),
            super::release_package_remote::log_tail_backfill_lines(),
        );
    }
    if summary.remote_committed {
        emit_system_log(sink.as_ref(), identity, "upload", "服务器上传完成");
        if let Some(control) = control {
            summary = run_post_upload_commands(
                identity,
                summary,
                commands,
                control,
                cancelled.clone(),
                command_timeout,
                Arc::clone(&sink),
            );
        }
    }
    if summary.status == "upload_succeeded_command_failed" && !cancelled.is_cancelled() {
        if let Err(error) = issue_command_retry(
            binding.environment_id,
            &identity.run_id,
            CommandAuthBinding::from_preflight(binding.as_ref(), expected_fingerprint.as_ref()),
            summary.failed_commands.clone(),
        )
        .and_then(|token| remember_command_retry_token(&identity.run_id, token))
        {
            append_pipeline_error(&mut summary, format!("创建命令重试任务失败：{error}"));
        }
    }
    ssh_sockets.clear();
    summary
}

fn prepare_frontend_transfers(
    identity: &RunIdentity,
    request: &mut DeploymentRequest,
    cancelled: &CancellationToken,
    sink: &dyn EventSink,
) -> Result<(), DeployError> {
    for target in &mut request.targets {
        if target.manifest.target != ReleaseTarget::Frontend {
            continue;
        }
        emit_system_log(
            sink,
            identity,
            "upload",
            &format!(
                "[前端传输] 开始生成 tar.gz：{} 个文件，原始大小 {} 字节",
                target.manifest.file_count, target.manifest.total_bytes
            ),
        );
        let archive = create_frontend_transfer(&target.manifest, cancelled).map_err(|error| {
            if error.cancelled {
                DeployError::cancelled_compression()
            } else {
                DeployError::failed(error.message)
            }
        })?;
        let ratio = if archive.original_bytes == 0 {
            0.0
        } else {
            archive.compressed_bytes as f64 * 100.0 / archive.original_bytes as f64
        };
        emit_system_log(
            sink,
            identity,
            "upload",
            &format!(
                "[前端传输] tar.gz 生成完成：{} 个文件，原始 {} 字节，压缩后 {} 字节，压缩率 {:.2}%，耗时 {} ms",
                archive.file_count,
                archive.original_bytes,
                archive.compressed_bytes,
                ratio,
                archive.compression_duration.as_millis()
            ),
        );
        target.frontend_archive = Some(archive);
    }
    Ok(())
}

fn run_retry_deployment_phase(
    identity: &RunIdentity,
    project: &ReleasePackageEnvironmentConfig,
    retry: RetryJob,
    authorization: DeployAuthorization,
    cancelled: CancellationToken,
    upload_stop: CancellationToken,
    ssh_sockets: &Arc<SshSocketRegistry>,
    sink: Arc<dyn EventSink>,
    remote_log_sink: Arc<dyn RemoteLogSink>,
) -> PipelineSummary {
    let commands = retry.descriptor.commands.clone();
    let summary = PipelineSummary {
        status: "succeeded",
        archive_path: None,
        manifests: retry.descriptor.manifests.clone(),
        error: None,
        retry_descriptor: None,
        remote_committed: false,
        local_committed: false,
        failed_commands: Vec::new(),
    };
    let request =
        match build_retry_deployment_request(&identity.run_id, &retry, &authorization.consumed) {
            Ok(request) => request,
            Err(error) => {
                return preserve_retry_commands(
                    combine_package_and_deploy(summary, Err(error)),
                    commands,
                );
            }
        };
    let summary = execute_deployment_request(
        identity,
        summary,
        request,
        commands,
        Duration::from_secs(u64::from(project.post_upload_command_timeout_seconds)),
        authorization.consumed,
        cancelled.clone(),
        upload_stop,
        ssh_sockets,
        Arc::clone(&sink),
        Arc::clone(&remote_log_sink),
        &project.backend_log_path,
    );
    run_health_check(identity, summary, project, &cancelled, sink.as_ref())
}

fn run_build_pipeline(
    identity: &RunIdentity,
    project: ReleasePackageEnvironmentConfig,
    targets: Vec<ReleaseTarget>,
    cancelled: CancellationToken,
    process_slots: ProcessSlots,
    sink: Arc<dyn EventSink>,
) -> Result<BuildSummary, PipelineError> {
    let selected_count = targets.len();
    let mut handles = Vec::with_capacity(selected_count);
    for target in targets {
        let thread_identity = identity.clone();
        let thread_project = project.clone();
        let thread_cancelled = cancelled.clone();
        let thread_sink = sink.clone();
        let pid = process_slots.for_target(target);
        handles.push((
            target,
            thread::spawn(move || {
                let result = run_target(
                    target,
                    &thread_identity,
                    &thread_project,
                    thread_cancelled,
                    pid,
                    thread_sink.clone(),
                );
                emit_target_result(thread_sink.as_ref(), &thread_identity, target, &result);
                result
            }),
        ));
    }

    let mut built_targets = Vec::new();
    let mut errors = Vec::new();
    for (target, handle) in handles {
        let result = handle.join().unwrap_or_else(|_| {
            Err(PipelineError::Failed {
                message: "打包工作线程异常退出".into(),
            })
        });
        match result {
            Ok(built_target) => built_targets.push(built_target),
            Err(PipelineError::Cancelled { .. }) => {}
            Err(PipelineError::Failed { message }) => {
                errors.push(format!("{}：{message}", target_phase(target)));
            }
        }
    }
    if cancelled.is_cancelled() {
        return Err(PipelineError::Cancelled { phase: "overall" });
    }
    let success_count = built_targets.len();
    Ok(BuildSummary {
        status: if success_count == 0 {
            "failed"
        } else if success_count == selected_count {
            "succeeded"
        } else {
            "partially_succeeded"
        },
        built_targets,
        selected_count,
        error: (!errors.is_empty()).then(|| errors.join("；")),
    })
}

fn emit_local_archive_target_status(
    sink: &dyn EventSink,
    identity: &RunIdentity,
    target: ReleaseTarget,
    status: &str,
    error: Option<String>,
) {
    emit_status(sink, identity, status, target_phase(target), None, error);
}

fn merge_pipeline_error(existing: Option<&str>, error: PipelineError) -> PipelineError {
    match error {
        PipelineError::Cancelled { phase } => PipelineError::Cancelled { phase },
        PipelineError::Failed { message } => {
            let mut messages = Vec::new();
            for message in existing
                .into_iter()
                .flat_map(|message| message.split('；'))
                .chain(message.split('；'))
                .filter(|message| !message.is_empty())
            {
                if !messages.contains(&message) {
                    messages.push(message);
                }
            }
            PipelineError::Failed {
                message: messages.join("；"),
            }
        }
    }
}

fn cancelled_pipeline_result(error: Option<String>) -> Result<PipelineSummary, PipelineError> {
    match error.filter(|message| !message.is_empty()) {
        Some(error) => Ok(PipelineSummary {
            status: "cancelled",
            archive_path: None,
            manifests: Vec::new(),
            error: Some(error),
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        }),
        None => Err(PipelineError::Cancelled { phase: "overall" }),
    }
}

fn run_local_archive_pipeline(
    identity: &RunIdentity,
    summary: BuildSummary,
    output_root: PathBuf,
    folder_name: String,
    overwrite_existing: bool,
    cancelled: CancellationToken,
    sink: Arc<dyn EventSink>,
) -> Result<PipelineSummary, PipelineError> {
    run_local_archive_pipeline_with_commit(
        identity,
        summary,
        output_root,
        folder_name,
        overwrite_existing,
        cancelled,
        sink,
        ArchiveSession::commit,
    )
}

fn run_local_archive_pipeline_with_commit<C>(
    identity: &RunIdentity,
    summary: BuildSummary,
    output_root: PathBuf,
    folder_name: String,
    overwrite_existing: bool,
    cancelled: CancellationToken,
    sink: Arc<dyn EventSink>,
    commit_archive: C,
) -> Result<PipelineSummary, PipelineError>
where
    C: FnOnce(&mut ArchiveSession, &CancellationToken) -> Result<PathBuf, ArchiveError>,
{
    if cancelled.is_cancelled() {
        for target in &summary.built_targets {
            emit_local_archive_target_status(
                sink.as_ref(),
                identity,
                target.target,
                "cancelled",
                None,
            );
        }
        return Err(PipelineError::Cancelled { phase: "overall" });
    }
    if summary.built_targets.is_empty() {
        return Ok(PipelineSummary {
            status: summary.status,
            archive_path: None,
            manifests: Vec::new(),
            error: summary.error,
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        });
    }

    let frontend = summary
        .built_targets
        .iter()
        .find(|target| target.target == ReleaseTarget::Frontend);
    let backend = summary
        .built_targets
        .iter()
        .find(|target| target.target == ReleaseTarget::Backend);
    if let (Some(frontend), Some(backend)) = (frontend, backend) {
        if let Err(error) = validate_artifact_target_collision(
            &frontend.source_path,
            &frontend.artifact_mode,
            &backend.source_path,
        ) {
            let archive_error = archive_pipeline_error(error, "overall");
            let (status, message) = match &archive_error {
                PipelineError::Cancelled { .. } => ("cancelled", None),
                PipelineError::Failed { message } => ("failed", Some(message.clone())),
            };
            for target in &summary.built_targets {
                emit_local_archive_target_status(
                    sink.as_ref(),
                    identity,
                    target.target,
                    status,
                    message.clone(),
                );
            }
            return Err(merge_pipeline_error(
                summary.error.as_deref(),
                archive_error,
            ));
        }
    }

    let mut archive = match ArchiveSession::create(
        &output_root,
        &folder_name,
        &identity.run_id,
        overwrite_existing,
        &cancelled,
    ) {
        Ok(archive) => archive,
        Err(error) => {
            let archive_error = archive_pipeline_error(error, "overall");
            let (status, message) = match &archive_error {
                PipelineError::Cancelled { .. } => ("cancelled", None),
                PipelineError::Failed { message } => ("failed", Some(message.clone())),
            };
            for target in &summary.built_targets {
                emit_local_archive_target_status(
                    sink.as_ref(),
                    identity,
                    target.target,
                    status,
                    message.clone(),
                );
            }
            return Err(merge_pipeline_error(
                summary.error.as_deref(),
                archive_error,
            ));
        }
    };
    let staging_path = archive.staging_path().to_path_buf();
    let mut archived_targets = Vec::new();
    let mut errors = summary.error.into_iter().collect::<Vec<_>>();
    for built_target in summary.built_targets {
        let phase = target_phase(built_target.target);
        let emit = |line: &str| emit_system_log(sink.as_ref(), identity, phase, line);
        let archive_result = match built_target.target {
            ReleaseTarget::Frontend => archive_frontend_artifact(
                &built_target.source_path,
                &built_target.artifact_mode,
                &staging_path,
                &cancelled,
                emit,
            ),
            ReleaseTarget::Backend => {
                archive_backend_artifact(&built_target.source_path, &staging_path, &cancelled, emit)
            }
        };
        match archive_result {
            Ok(archive_entry_name) => archived_targets.push(ArchivedTarget {
                target: built_target.target,
                archive_entry_name,
                artifact_mode: built_target.artifact_mode,
            }),
            Err(ArchiveError::Cancelled) => emit_local_archive_target_status(
                sink.as_ref(),
                identity,
                built_target.target,
                "cancelled",
                None,
            ),
            Err(ArchiveError::Failed(message)) => {
                emit_local_archive_target_status(
                    sink.as_ref(),
                    identity,
                    built_target.target,
                    "failed",
                    Some(message.clone()),
                );
                errors.push(format!("{phase}：{message}"));
            }
            Err(ArchiveError::CommittedWithWarning { warning, .. }) => {
                emit_local_archive_target_status(
                    sink.as_ref(),
                    identity,
                    built_target.target,
                    "failed",
                    Some(warning.clone()),
                );
                errors.push(format!("{phase}：{warning}"));
            }
        }
    }
    if cancelled.is_cancelled() {
        for target in &archived_targets {
            emit_local_archive_target_status(
                sink.as_ref(),
                identity,
                target.target,
                "cancelled",
                None,
            );
        }
        if let Err(warning) = archive.cleanup_staging() {
            errors.push(warning);
        }
        return cancelled_pipeline_result((!errors.is_empty()).then(|| errors.join("；")));
    }
    let success_count = archived_targets.len();
    if success_count == 0 {
        return Ok(PipelineSummary {
            status: "failed",
            archive_path: None,
            manifests: Vec::new(),
            error: (!errors.is_empty()).then(|| errors.join("；")),
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        });
    }
    let (archive_path, cleanup_warning) = match commit_archive(&mut archive, &cancelled) {
        Ok(path) => (path, None),
        Err(ArchiveError::CommittedWithWarning {
            final_path,
            warning,
        }) => (final_path, Some(warning)),
        Err(error) => {
            let archive_error = archive_pipeline_error(error, "overall");
            if let Err(warning) = archive.cleanup_staging() {
                errors.push(warning);
            }
            if cancelled.is_cancelled() {
                for target in &archived_targets {
                    emit_local_archive_target_status(
                        sink.as_ref(),
                        identity,
                        target.target,
                        "cancelled",
                        None,
                    );
                }
                if let PipelineError::Failed { message } = archive_error {
                    errors.push(message);
                }
                return cancelled_pipeline_result((!errors.is_empty()).then(|| errors.join("；")));
            }
            let accumulated_error = errors.join("；");
            let (status, message) = match &archive_error {
                PipelineError::Cancelled { .. } => ("cancelled", None),
                PipelineError::Failed { message } => ("failed", Some(message.clone())),
            };
            for target in &archived_targets {
                emit_local_archive_target_status(
                    sink.as_ref(),
                    identity,
                    target.target,
                    status,
                    message.clone(),
                );
            }
            return Err(merge_pipeline_error(
                (!accumulated_error.is_empty()).then_some(accumulated_error.as_str()),
                archive_error,
            ));
        }
    };
    errors.extend(cleanup_warning);
    Ok(PipelineSummary {
        status: if success_count == summary.selected_count {
            "succeeded"
        } else {
            "partially_succeeded"
        },
        archive_path: Some(archive_path),
        manifests: Vec::new(),
        error: (!errors.is_empty()).then(|| errors.join("；")),
        retry_descriptor: None,
        remote_committed: false,
        local_committed: true,
        failed_commands: Vec::new(),
    })
}

fn claim_pipeline_result(
    result: Result<PipelineSummary, PipelineError>,
    cancelled: &CancellationToken,
    finished: &CancellationToken,
    cancel_won: &CancellationToken,
    claim_lock: &Mutex<()>,
) -> Result<PipelineSummary, PipelineError> {
    let _guard = claim_lock.lock().unwrap();
    let committed =
        matches!(&result, Ok(summary) if summary.remote_committed || summary.local_committed);
    let cancelled_summary = matches!(
        &result,
        Ok(summary) if summary.status == "cancelled" && summary.error.is_some()
    );
    let result = if cancelled.is_cancelled() && !committed {
        cancel_won.cancel();
        if cancelled_summary {
            result
        } else {
            Err(PipelineError::Cancelled { phase: "overall" })
        }
    } else {
        result
    };
    finished.cancel();
    result
}

fn request_cancel(active: &ActiveRun) -> bool {
    let _guard = active.claim_lock.lock().unwrap();
    if active.finished.is_cancelled() {
        return false;
    }
    active.cancelled.cancel();
    active.upload_stop.cancel();
    active.process_slots.terminate_all();
    active.ssh_sockets.shutdown_all();
    true
}

pub fn start(
    app: &tauri::AppHandle,
    project: ReleasePackageEnvironmentConfig,
    targets: Vec<ReleaseTarget>,
    request: RuntimeStartRequest,
    action_dispatch_id: Option<String>,
) -> Result<Value, String> {
    let run_id = uuid::Uuid::new_v4().to_string();
    let cancelled = CancellationToken::new();
    let upload_stop = CancellationToken::new();
    let process_slots = ProcessSlots::new();
    let ssh_sockets = Arc::new(SshSocketRegistry::new());
    let finished = CancellationToken::new();
    let cancel_won = CancellationToken::new();
    let claim_lock = Arc::new(Mutex::new(()));
    {
        let mut active = active_run()
            .lock()
            .map_err(|_| "release package runtime lock poisoned")?;
        if SHUTTING_DOWN.load(Ordering::Acquire) {
            return Err("应用正在退出，不能启动发布打包任务".into());
        }
        if active.is_some() {
            return Err("已有发布打包任务正在运行".into());
        }
        *active = Some(ActiveRun {
            run_id: run_id.clone(),
            cancelled: cancelled.clone(),
            upload_stop: upload_stop.clone(),
            process_slots: process_slots.clone(),
            ssh_sockets: ssh_sockets.clone(),
            finished: finished.clone(),
            claim_lock: claim_lock.clone(),
        });
    }

    if let Some(dispatch_id) = action_dispatch_id.as_deref() {
        if let Err(error) = crate::tools::action_center::associate_release_package_run(
            dispatch_id,
            &run_id,
            project.id,
        ) {
            if let Ok(mut active) = active_run().lock() {
                if active.as_ref().map(|run| run.run_id.as_str()) == Some(run_id.as_str()) {
                    *active = None;
                }
            }
            return Err(error);
        }
    }

    let identity = RunIdentity::new(&run_id, &project);
    let thread_identity = identity.clone();
    let terminal_project = project.clone();
    let emit_package_logs = matches!(&request, RuntimeStartRequest::LocalArchive { .. });
    let live: Arc<dyn EventSink> = Arc::new(TauriEventSink { app: app.clone() });
    let operation = if emit_package_logs {
        "local_archive"
    } else {
        "server_upload"
    };
    let sink: Arc<dyn EventSink> = Arc::new(PersistentEventSink::new(
        live, identity, operation, None, None,
    ));
    let remote_log_sink: Arc<dyn RemoteLogSink> =
        Arc::new(TauriRemoteLogSink::new(app.clone()));
    thread::spawn(move || {
        let _active_guard = ActiveRunGuard(thread_identity.run_id.clone());
        emit_status(
            sink.as_ref(),
            &thread_identity,
            "running",
            "overall",
            None,
            None,
        );
        let result = run_build_pipeline(
            &thread_identity,
            project,
            targets,
            cancelled.clone(),
            process_slots,
            sink.clone(),
        );
        let result = match request {
            RuntimeStartRequest::LocalArchive {
                output_root,
                folder_name,
                overwrite_existing,
            } => result.and_then(|summary| {
                run_local_archive_pipeline(
                    &thread_identity,
                    summary,
                    output_root,
                    folder_name,
                    overwrite_existing,
                    cancelled.clone(),
                    sink.clone(),
                )
            }),
            RuntimeStartRequest::ServerUpload {
                deploy_authorization,
            } => result.and_then(build_upload_summary).map(|summary| {
                run_deployment_phase(
                    &thread_identity,
                    &terminal_project,
                    summary,
                    deploy_authorization,
                    cancelled.clone(),
                    upload_stop.clone(),
                    &ssh_sockets,
                    sink.clone(),
                    Arc::clone(&remote_log_sink),
                )
            }),
        };
        let result = claim_pipeline_result(result, &cancelled, &finished, &cancel_won, &claim_lock);
        emit_terminal_result(
            sink.as_ref(),
            &thread_identity,
            &terminal_project,
            result,
            emit_package_logs,
        );
        if let Ok(mut active) = active_run().lock() {
            if active.as_ref().map(|run| run.run_id.as_str())
                == Some(thread_identity.run_id.as_str())
            {
                *active = None;
            }
        }
    });
    Ok(json!({ "runId": run_id }))
}

pub fn upload_retry(
    app: &tauri::AppHandle,
    project: ReleasePackageEnvironmentConfig,
    retry_token: &str,
    deploy_authorization: DeployAuthorization,
) -> Result<Value, String> {
    let run_id = uuid::Uuid::new_v4().to_string();
    let cancelled = CancellationToken::new();
    let upload_stop = CancellationToken::new();
    let process_slots = ProcessSlots::new();
    let ssh_sockets = Arc::new(SshSocketRegistry::new());
    let finished = CancellationToken::new();
    let cancel_won = CancellationToken::new();
    let claim_lock = Arc::new(Mutex::new(()));
    {
        let mut active = active_run()
            .lock()
            .map_err(|_| "release package runtime lock poisoned")?;
        if SHUTTING_DOWN.load(Ordering::Acquire) {
            return Err("应用正在退出，不能启动上传重试".into());
        }
        if active.is_some() {
            return Err("已有发布打包或上传任务正在运行".into());
        }
        *active = Some(ActiveRun {
            run_id: run_id.clone(),
            cancelled: cancelled.clone(),
            upload_stop: upload_stop.clone(),
            process_slots,
            ssh_sockets: ssh_sockets.clone(),
            finished: finished.clone(),
            claim_lock: claim_lock.clone(),
        });
    }
    let retry = match consume_retry(retry_token, project.id) {
        Ok(retry) => retry,
        Err(error) => {
            if let Ok(mut active) = active_run().lock() {
                if active.as_ref().map(|run| run.run_id.as_str()) == Some(run_id.as_str()) {
                    *active = None;
                }
            }
            return Err(error);
        }
    };

    let identity = RunIdentity::new(&run_id, &project);
    let thread_identity = identity.clone();
    let source_run_id = retry.source_run_id.clone();
    let live: Arc<dyn EventSink> = Arc::new(TauriEventSink { app: app.clone() });
    let sink: Arc<dyn EventSink> = Arc::new(PersistentEventSink::new(
        live,
        identity,
        "upload_retry",
        Some(source_run_id),
        Some("upload".into()),
    ));
    let remote_log_sink: Arc<dyn RemoteLogSink> =
        Arc::new(TauriRemoteLogSink::new(app.clone()));
    thread::spawn(move || {
        let _active_guard = ActiveRunGuard(thread_identity.run_id.clone());
        emit_status(
            sink.as_ref(),
            &thread_identity,
            "running",
            "overall",
            None,
            None,
        );
        let summary = run_retry_deployment_phase(
            &thread_identity,
            &project,
            retry,
            deploy_authorization,
            cancelled.clone(),
            upload_stop.clone(),
            &ssh_sockets,
            sink.clone(),
            Arc::clone(&remote_log_sink),
        );
        let result =
            claim_pipeline_result(Ok(summary), &cancelled, &finished, &cancel_won, &claim_lock);
        emit_terminal_result(sink.as_ref(), &thread_identity, &project, result, false);
        if let Ok(mut active) = active_run().lock() {
            if active.as_ref().map(|run| run.run_id.as_str())
                == Some(thread_identity.run_id.as_str())
            {
                *active = None;
            }
        }
    });
    Ok(json!({ "runId": run_id }))
}

pub fn command_retry(
    app: &tauri::AppHandle,
    project: ReleasePackageEnvironmentConfig,
    retry_token: &str,
    auth_token: &str,
    auth_binding: PreflightBinding,
) -> Result<Value, String> {
    let run_id = uuid::Uuid::new_v4().to_string();
    let project_id = project.project_id;
    let environment_id = project.id;
    let cancelled = CancellationToken::new();
    let upload_stop = CancellationToken::new();
    let ssh_sockets = Arc::new(SshSocketRegistry::new());
    let finished = CancellationToken::new();
    let cancel_won = CancellationToken::new();
    let claim_lock = Arc::new(Mutex::new(()));
    let process_slots = ProcessSlots::new();
    let prepared = prepare_command_retry(retry_token, environment_id)?;

    if auth_binding.environment_id != environment_id
        || auth_binding.project_id != project_id
        || auth_binding.command_retry_token.as_deref() != Some(retry_token)
        || auth_binding.endpoint != prepared.binding.endpoint
        || auth_binding.auth_type != prepared.binding.auth_type
        || auth_binding.vault_entry_id != prepared.binding.vault_entry_id
        || auth_binding.private_key_path != prepared.binding.private_key_path
    {
        return Err("命令重试认证令牌与失败任务不匹配".into());
    }

    let mut active = active_run()
        .lock()
        .map_err(|_| "release package runtime lock poisoned")?;
    if SHUTTING_DOWN.load(Ordering::Acquire) {
        return Err("应用正在退出，不能启动命令重试".into());
    }
    if active.is_some() {
        return Err("已有发布打包或上传任务正在运行".into());
    }

    let (start_tx, start_rx) =
        std::sync::mpsc::sync_channel::<(ConsumedPreflight, CommandRetryJob, Arc<dyn EventSink>)>(
            1,
        );
    let identity = RunIdentity::new(&run_id, &project);
    let thread_identity = identity.clone();
    let thread_project = project.clone();
    let worker_ssh_sockets = ssh_sockets.clone();
    let worker_remote_log_sink: Arc<dyn RemoteLogSink> =
        Arc::new(TauriRemoteLogSink::new(app.clone()));
    let worker_cancelled = cancelled.clone();
    let worker_finished = finished.clone();
    let worker_cancel_won = cancel_won.clone();
    let worker_claim_lock = claim_lock.clone();
    thread::Builder::new()
        .name("release-package-command-retry".into())
        .spawn(move || {
            let _active_guard = ActiveRunGuard(thread_identity.run_id.clone());
            let Ok((authorization, retry, sink)) = start_rx.recv() else {
                return;
            };
            emit_status(
                sink.as_ref(),
                &thread_identity,
                "running",
                "overall",
                None,
                None,
            );
            let commands = retry.failed_commands.clone();
            let remote = CommandRemoteFs::connect(
                &authorization.binding.endpoint,
                &authorization.binding.private_key_path,
                &authorization.expected_fingerprint,
                &authorization.secret,
                worker_ssh_sockets.as_ref(),
            );
            // 命令重试只重跑失败的上传后命令；仅当其中含后端命令且配置了日志路径时重绑跟随。
            let retry_includes_backend = commands
                .iter()
                .any(|command| command.target == ReleaseTarget::Backend);
            if remote.is_ok() && should_auto_follow(retry_includes_backend, &thread_project.backend_log_path)
            {
                let connector = {
                    let binding = authorization.binding.clone();
                    let expected_fingerprint = authorization.expected_fingerprint.clone();
                    let secret = authorization.secret.clone();
                    let ssh_sockets = worker_ssh_sockets.clone();
                    Arc::new(move || -> Result<Box<dyn RemoteFs>, String> {
                        super::release_package_remote::connect_command_remote_fs(
                            &binding.endpoint,
                            &binding.private_key_path,
                            &expected_fingerprint,
                            &secret,
                            ssh_sockets.as_ref(),
                        )
                    }) as Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>
                };
                attach_run_follow(
                    &thread_identity.run_id,
                    thread_identity.environment_id,
                    thread_identity.project_id,
                    thread_identity.environment,
                    &thread_project.backend_log_path,
                    connector,
                    Arc::clone(&worker_remote_log_sink),
                    super::release_package_remote::log_tail_backfill_lines(),
                );
            }
            let summary = match remote {
                Ok(remote) => run_post_upload_commands(
                    &thread_identity,
                    PipelineSummary {
                        status: "succeeded",
                        archive_path: None,
                        manifests: Vec::new(),
                        error: None,
                        retry_descriptor: None,
                        remote_committed: true,
                        local_committed: false,
                        failed_commands: Vec::new(),
                    },
                    commands,
                    Box::new(remote),
                    worker_cancelled.clone(),
                    Duration::from_secs(u64::from(
                        thread_project.post_upload_command_timeout_seconds,
                    )),
                    sink.clone(),
                ),
                Err(error) if worker_cancelled.is_cancelled() || error.cancelled => {
                    PipelineSummary {
                        status: "cancelled",
                        archive_path: None,
                        manifests: Vec::new(),
                        error: Some(
                            "服务器文件已上传，上传后命令未全部完成，已按用户请求取消".into(),
                        ),
                        retry_descriptor: None,
                        remote_committed: true,
                        local_committed: false,
                        failed_commands: Vec::new(),
                    }
                }
                Err(error) => PipelineSummary {
                    status: "upload_succeeded_command_failed",
                    archive_path: None,
                    manifests: Vec::new(),
                    error: Some(format!(
                        "服务器文件已上传，但上传后命令未全部成功：{}",
                        error.message
                    )),
                    retry_descriptor: None,
                    remote_committed: true,
                    local_committed: false,
                    failed_commands: commands,
                },
            };
            let mut summary = run_health_check(
                &thread_identity,
                summary,
                &thread_project,
                &worker_cancelled,
                sink.as_ref(),
            );
            if summary.status == "upload_succeeded_command_failed" {
                if let Err(error) = finish_command_retry(
                    retry,
                    &thread_identity.run_id,
                    summary.failed_commands.clone(),
                )
                .and_then(|token| remember_command_retry_token(&thread_identity.run_id, token))
                {
                    append_pipeline_error(&mut summary, format!("创建命令重试任务失败：{error}"));
                }
            }
            let result = claim_pipeline_result(
                Ok(summary),
                &worker_cancelled,
                &worker_finished,
                &worker_cancel_won,
                &worker_claim_lock,
            );
            emit_terminal_result(
                sink.as_ref(),
                &thread_identity,
                &thread_project,
                result,
                false,
            );
            if let Ok(mut active) = active_run().lock() {
                if active.as_ref().map(|run| run.run_id.as_str())
                    == Some(thread_identity.run_id.as_str())
                {
                    *active = None;
                }
            }
        })
        .map_err(|error| format!("启动命令重试线程失败：{error}"))?;

    let (authorization, retry) =
        consume_preflight_after(auth_token, &auth_binding, |authorization| {
            if authorization.expected_fingerprint != prepared.binding.fingerprint_sha256 {
                return Err("命令重试认证令牌与失败任务指纹不匹配".into());
            }
            consume_command_retry(retry_token, environment_id)
        })?;

    *active = Some(ActiveRun {
        run_id: run_id.clone(),
        cancelled,
        upload_stop,
        process_slots,
        ssh_sockets,
        finished,
        claim_lock,
    });
    let live: Arc<dyn EventSink> = Arc::new(TauriEventSink { app: app.clone() });
    let sink: Arc<dyn EventSink> = Arc::new(PersistentEventSink::new(
        live,
        identity,
        "command_retry",
        Some(prepared.source_run_id.clone()),
        Some("command".into()),
    ));
    if start_tx.send((authorization, retry, sink.clone())).is_err() {
        *active = None;
        emit_status(
            sink.as_ref(),
            &RunIdentity::new(&run_id, &project),
            "failed",
            "overall",
            None,
            Some("命令重试线程未能接收启动数据".into()),
        );
        return Err("命令重试线程未能接收启动数据".into());
    }
    Ok(json!({ "runId": run_id }))
}
pub fn cancel(run_id: &str) -> Result<Value, String> {
    let active = active_run()
        .lock()
        .map_err(|_| "release package runtime lock poisoned")?;
    let Some(active) = active.as_ref().filter(|active| active.run_id == run_id) else {
        return Err("发布打包任务不存在或 runId 不匹配".into());
    };
    Ok(json!({ "cancelRequested": request_cancel(active) }))
}

pub fn on_app_exit() {
    SHUTTING_DOWN.store(true, Ordering::Release);
    let active_id = active_run().lock().ok().and_then(|active| {
        active.as_ref().map(|active| {
            request_cancel(active);
            active.run_id.clone()
        })
    });
    if let Some(active_id) = active_id {
        let released = wait_for_release_with(Duration::from_secs(5), || {
            active_run()
                .lock()
                .ok()
                .and_then(|active| active.as_ref().map(|run| run.run_id == active_id))
                .unwrap_or(false)
        });
        if !released {
            eprintln!("release package runtime did not stop before application exit: {active_id}");
        }
    }
    for warning in super::release_package_log::seal_active_for_shutdown() {
        eprintln!("release package log shutdown flush failed: {warning}");
    }
    shutdown_follow_sessions();
    super::release_package_remote::clear_temporary_stores();
    if let Some(retries) = RETRY_JOBS.get() {
        if let Ok(mut retries) = retries.lock() {
            retries.clear();
        }
    }
    if let Some(retries) = COMMAND_RETRIES.get() {
        if let Ok(mut retries) = retries.lock() {
            retries.clear();
        }
    }
    if let Some(tokens) = COMMAND_RETRY_TOKENS.get() {
        if let Ok(mut tokens) = tokens.lock() {
            tokens.clear();
        }
    }
}

fn wait_for_release_with(timeout: Duration, mut is_active: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while is_active() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    fn cancelled_token() -> CancellationToken {
        let token = CancellationToken::new();
        token.cancel();
        token
    }

    #[test]
    fn command_retry_claims_the_run_slot_before_atomic_token_consumption() {
        let source = include_str!("release_package_runtime.rs");
        let start = source.find("pub fn command_retry(").unwrap();
        let end = source[start..]
            .find("pub fn cancel(")
            .map(|offset| start + offset)
            .unwrap();
        let command_retry = &source[start..end];

        let slot_check = command_retry.find("if active.is_some()").unwrap();
        let worker_spawn = command_retry.find("thread::Builder::new()").unwrap();
        let token_consumption = command_retry.find("consume_preflight_after(").unwrap();
        let slot_claim = command_retry.find("*active = Some(ActiveRun").unwrap();
        let worker_release = command_retry.find("start_tx.send").unwrap();

        assert!(slot_check < worker_spawn);
        assert!(worker_spawn < token_consumption);
        assert!(token_consumption < slot_claim);
        assert!(slot_claim < worker_release);
        assert!(command_retry.contains("command_retry_token.as_deref() != Some(retry_token)"));
    }

    #[test]
    fn exit_blocks_new_retry_state_before_clearing_all_command_tokens() {
        let source = include_str!("release_package_runtime.rs");
        let start = source.find("pub fn on_app_exit()").unwrap();
        let end = source[start..]
            .find("#[cfg(all(test, windows))]")
            .map(|offset| start + offset)
            .unwrap();
        let exit = &source[start..end];

        assert!(
            exit.find("SHUTTING_DOWN.store(true").unwrap()
                < exit.find("clear_temporary_stores()").unwrap()
        );
        assert!(exit.contains("COMMAND_RETRIES.get()"));
        assert!(exit.contains("COMMAND_RETRY_TOKENS.get()"));
    }

    #[test]
    fn action_dispatch_is_bound_before_worker_spawn_and_finished_before_status_emit() {
        let source = include_str!("release_package_runtime.rs");
        let start = &source[source.find("pub fn start(").unwrap()..];
        assert!(
            start.find("associate_release_package_run").unwrap()
                < start.find("thread::spawn").unwrap()
        );

        let terminal_start = source.find("fn emit_terminal_result(").unwrap();
        let terminal_end = source[terminal_start..]
            .find("\nfn emit_system_log")
            .map(|offset| terminal_start + offset)
            .unwrap();
        let terminal = &source[terminal_start..terminal_end];
        assert!(
            terminal.find("finish_release_package_run").unwrap()
                < terminal.find("sink.status").unwrap()
        );
    }

    #[test]
    fn powershell_output_read_error_is_not_treated_as_eof_after_keyword_match() {
        struct FailingReader {
            delivered_line: bool,
        }

        impl Read for FailingReader {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                if self.delivered_line {
                    return Err(std::io::Error::other("injected output read failure"));
                }
                self.delivered_line = true;
                let line = b"Build completed\n";
                buffer[..line.len()].copy_from_slice(line);
                Ok(line.len())
            }
        }

        let matched = AtomicBool::new(false);
        let logs = Mutex::new(Vec::new());
        let mut reader = BufReader::new(FailingReader {
            delivered_line: false,
        });
        let error = read_console_output(
            &mut reader,
            "stdout",
            &|stream: &'static str, line: String| {
                logs.lock().unwrap().push((stream.to_string(), line))
            },
            Some("Build completed"),
            &matched,
        )
        .unwrap_err();

        assert!(matched.load(Ordering::Acquire));
        assert_eq!(logs.lock().unwrap().len(), 1);
        assert!(error.contains("读取 PowerShell stdout 输出失败"));
    }

    #[test]
    fn powershell_reports_both_streams_and_nonzero_exit() {
        let logs = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let sink = logs.clone();
        let result = run_powershell(
            &std::env::temp_dir(),
            "Write-Output 'front-ok'; [Console]::Error.WriteLine('front-err'); exit 7",
            None,
            CancellationToken::new(),
            Arc::new(Mutex::new(None)),
            Arc::new(move |stream, line| sink.lock().unwrap().push((stream.to_string(), line))),
        );
        assert!(matches!(result, Err(CommandError::ExitCode(7))));
        let lines = logs.lock().unwrap();
        assert!(lines.iter().any(|(_, line)| line.contains("front-ok")));
        assert!(lines.iter().any(|(_, line)| line.contains("front-err")));
    }

    #[test]
    fn powershell_process_tree_can_be_cancelled() {
        let cancel = CancellationToken::new();
        let pid = Arc::new(Mutex::new(None));
        let handle = {
            let cancel = cancel.clone();
            let pid = pid.clone();
            thread::spawn(move || {
                run_powershell(
                    &std::env::temp_dir(),
                    "Start-Sleep -Seconds 30",
                    None,
                    cancel,
                    pid,
                    Arc::new(|_, _| {}),
                )
            })
        };
        thread::sleep(Duration::from_millis(500));
        cancel.cancel();
        if let Some(value) = *pid.lock().unwrap() {
            let _ = terminate_process_tree(value);
        }
        assert!(matches!(
            handle.join().unwrap(),
            Err(CommandError::Cancelled)
        ));
    }

    #[test]
    fn cancelled_before_spawn_does_not_try_to_start_process() {
        let cancelled = cancelled_token();
        let pid = Arc::new(Mutex::new(None));
        let result = run_powershell(
            Path::new("Z:\\missing-cancelled-cwd"),
            "exit 0",
            None,
            cancelled,
            pid.clone(),
            Arc::new(|_, _| {}),
        );
        assert!(matches!(result, Err(CommandError::Cancelled)));
        assert!(pid.lock().unwrap().is_none());
    }

    #[test]
    fn decoder_prefers_utf8_then_falls_back_to_gbk() {
        assert_eq!(decode_console_line("构建成功\r\n".as_bytes()), "构建成功");
        let (gbk, _, _) = encoding_rs::GBK.encode("构建成功\r\n");
        assert_eq!(decode_console_line(&gbk), "构建成功");
    }
}

#[cfg(test)]
mod pipeline_tests {
    use super::*;
    use std::collections::VecDeque;
    #[cfg(windows)]
    use std::fs;
    use std::sync::atomic::AtomicBool;

    fn cancelled_token() -> CancellationToken {
        let token = CancellationToken::new();
        token.cancel();
        token
    }

    struct NoopRemoteLogSink;

    impl RemoteLogSink for NoopRemoteLogSink {
        fn remote_log(&self, _event: RemoteLogEvent) {}
    }

    fn noop_remote_log_sink() -> Arc<dyn RemoteLogSink> {
        Arc::new(NoopRemoteLogSink)
    }

    #[cfg(windows)]
    struct TestDir(PathBuf);

    #[cfg(windows)]
    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("lazycat-release-runtime-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    #[cfg(windows)]
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(windows)]
    #[derive(Default)]
    struct CollectingSink {
        logs: Mutex<Vec<LogEvent>>,
        statuses: Mutex<Vec<StatusEvent>>,
        cancel_on_archive: Option<CancellationToken>,
    }

    #[cfg(windows)]
    impl EventSink for CollectingSink {
        fn log(&self, event: LogEvent) {
            if event.line == "正在归档前端产物" {
                if let Some(cancelled) = &self.cancel_on_archive {
                    cancelled.cancel();
                }
            }
            self.logs.lock().unwrap().push(event);
        }

        fn status(&self, event: StatusEvent) {
            self.statuses.lock().unwrap().push(event);
        }

        fn notification(&self, _event: GlobalNotification) {}
    }

    struct CommandRemote {
        outcomes: VecDeque<Result<i32, DeployError>>,
        calls: Arc<Mutex<Vec<String>>>,
        cancel_after_calls: Option<(usize, CancellationToken)>,
        observed_timeouts: Option<Arc<Mutex<Vec<Duration>>>>,
    }

    impl CommandRemote {
        fn new(
            outcomes: impl IntoIterator<Item = Result<i32, DeployError>>,
        ) -> (Self, Arc<Mutex<Vec<String>>>) {
            let calls = Arc::new(Mutex::new(Vec::new()));
            (
                Self {
                    outcomes: outcomes.into_iter().collect(),
                    calls: Arc::clone(&calls),
                    cancel_after_calls: None,
                    observed_timeouts: None,
                },
                calls,
            )
        }

        fn record_timeouts(&mut self, observed: Arc<Mutex<Vec<Duration>>>) {
            self.observed_timeouts = Some(observed);
        }

        fn cancelling_after(
            outcomes: impl IntoIterator<Item = Result<i32, DeployError>>,
            count: usize,
            cancelled: CancellationToken,
        ) -> (Self, Arc<Mutex<Vec<String>>>) {
            let (mut remote, calls) = Self::new(outcomes);
            remote.cancel_after_calls = Some((count, cancelled));
            (remote, calls)
        }
    }

    impl RemoteFs for CommandRemote {
        fn metadata(
            &self,
            _path: &str,
        ) -> Result<Option<crate::tools::release_package_deploy::RemoteMetadata>, DeployError>
        {
            Ok(None)
        }

        fn create_dir(&mut self, _path: &str) -> Result<(), DeployError> {
            Ok(())
        }

        fn read_dir(
            &self,
            _path: &str,
        ) -> Result<Vec<crate::tools::release_package_deploy::RemoteDirEntry>, DeployError>
        {
            Ok(Vec::new())
        }

        fn write_file(
            &mut self,
            _remote_path: &str,
            _local_path: &Path,
            _cancelled: &CancellationToken,
            _progress: &mut dyn FnMut(u64),
        ) -> Result<(), DeployError> {
            Ok(())
        }

        fn extract_tar_gz(
            &mut self,
            _archive_path: &str,
            _destination: &str,
            _cancelled: &CancellationToken,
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
            command: &str,
            cancelled: &CancellationToken,
            output: &mut dyn FnMut(&str, String),
        ) -> Result<crate::tools::release_package_deploy::RemoteCommandResult, DeployError>
        {
            if cancelled.is_cancelled() {
                return Err(DeployError::cancelled_command());
            }
            self.calls.lock().unwrap().push(command.to_string());
            output("stdout", format!("{command}-out"));
            if let Some((count, cancel)) = &self.cancel_after_calls {
                if self.calls.lock().unwrap().len() == *count {
                    cancel.cancel();
                }
            }
            match self.outcomes.pop_front().unwrap_or(Ok(0)) {
                Ok(exit_code) => {
                    Ok(crate::tools::release_package_deploy::RemoteCommandResult { exit_code })
                }
                Err(error) => Err(error),
            }
        }

        fn execute_command_with_timeout(
            &mut self,
            command: &str,
            cancelled: &CancellationToken,
            timeout: Duration,
            output: &mut dyn FnMut(&str, String),
        ) -> Result<crate::tools::release_package_deploy::RemoteCommandResult, DeployError>
        {
            if let Some(observed) = &self.observed_timeouts {
                observed.lock().unwrap().push(timeout);
            }
            self.execute_command(command, cancelled, output)
        }
    }

    fn succeeded_upload_summary() -> PipelineSummary {
        PipelineSummary {
            status: "succeeded",
            archive_path: None,
            manifests: Vec::new(),
            error: None,
            retry_descriptor: None,
            remote_committed: true,
            local_committed: false,
            failed_commands: Vec::new(),
        }
    }

    #[test]
    fn health_check_retries_until_success() {
        let sink = CollectingSink::default();
        let cancelled = CancellationToken::new();
        let mut attempts = 0;
        let mut waits = 0;

        let summary = run_health_check_with(
            &run_identity("health-success"),
            succeeded_upload_summary(),
            "https://example.com/health",
            2,
            &cancelled,
            &sink,
            |_| {
                attempts += 1;
                Ok(if attempts == 3 { 204 } else { 503 })
            },
            |_| {
                waits += 1;
                true
            },
        );

        assert_eq!(summary.status, "succeeded");
        assert_eq!(attempts, 3);
        assert_eq!(waits, 2);
    }

    #[test]
    fn health_check_log_url_removes_query_and_fragment() {
        assert_eq!(
            sanitized_health_check_url("https://example.com/health?token=secret#details"),
            "https://example.com/health"
        );
        assert_eq!(
            sanitized_health_check_url("not-a-url?token=secret#details"),
            "not-a-url"
        );
    }

    #[cfg(windows)]
    #[test]
    fn persistent_event_sink_routes_real_events_to_files_and_terminal_manifest() {
        let root = TestDir::new();
        let identity = run_identity("event-backed-run");
        let live = Arc::new(CollectingSink::default());
        let sink = PersistentEventSink::new_at(
            live.clone(),
            identity.clone(),
            &root.0,
            "local_archive",
            None,
            None,
        );

        emit_status(&sink, &identity, "running", "overall", None, None);
        emit_system_log(&sink, &identity, "frontend", "built from event sink");
        emit_status(&sink, &identity, "succeeded", "overall", None, None);

        let run_dir = root.0.join("projects/7/runs/event-backed-run");
        let log = fs::read_to_string(run_dir.join("frontend-start.log")).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(run_dir.join("manifest.json")).unwrap()).unwrap();
        assert!(log.contains("[system] built from event sink"));
        assert_eq!(manifest["lifecycle"], "succeeded");
        assert_eq!(
            live.statuses.lock().unwrap().last().unwrap().status,
            "succeeded"
        );
    }

    #[cfg(windows)]
    #[test]
    fn remote_log_events_never_reach_the_persistence_writer_or_any_lane() {
        use std::collections::VecDeque;
        // 远端日志走独立 RemoteLogSink（运行时传递 TauriRemoteLogSink），
        // PersistentEventSink 只实现 EventSink（log/status/notification），结构上收不到 remote_log。
        let root = TestDir::new();
        let identity = run_identity("remote-log-bypass");
        let live: Arc<dyn EventSink> = Arc::new(CollectingSink::default());
        let persistent = PersistentEventSink::new_at(
            Arc::clone(&live),
            identity.clone(),
            &root.0,
            "server_upload",
            None,
            None,
        );
        let remote_events = Arc::new(Mutex::new(Vec::<RemoteLogEvent>::new()));
        let recording: Arc<dyn RemoteLogSink> = Arc::new(RecordingRemoteLogSink {
            events: Arc::clone(&remote_events),
        });
        let follow_lines = Arc::new(Mutex::new(VecDeque::from(vec![(
            "stdout".to_string(),
            "remote secret line".to_string(),
        )])));
        let connector = Arc::new(move || -> Result<Box<dyn RemoteFs>, String> {
            Ok(Box::new(RemoteLogOnlyFake {
                lines: Arc::clone(&follow_lines),
            }))
        }) as Arc<dyn Fn() -> Result<Box<dyn RemoteFs>, String> + Send + Sync>;
        attach_run_follow(
            &identity.run_id,
            identity.environment_id,
            identity.project_id,
            identity.environment,
            "/var/log/app.log",
            connector,
            recording,
            crate::tools::release_package_remote::log_tail_backfill_lines(),
        );
        stop_run_follow(&identity.run_id);

        // 远端行只进入专用 RemoteLogSink。
        let delivered = remote_events.lock().unwrap();
        assert!(delivered
            .iter()
            .any(|event| event.kind == crate::tools::release_package_log_follow::RemoteLogEventKind::Line));
        assert!(delivered.iter().any(|event| {
            matches!(
                event.kind,
                crate::tools::release_package_log_follow::RemoteLogEventKind::Stopped
            )
        }));
        drop(delivered);
        // 持久化 writer 未收到任何行：目录可能在 writer 创建时已存在，
        // 但不应有任何 lane 段文件（frontend/backend/upload-start.log）。
        let run_dir = root.0.join("projects/7/runs/remote-log-bypass");
        for lane in ["frontend-start.log", "backend-start.log", "upload-start.log"] {
            assert!(
                !run_dir.join(lane).exists(),
                "remote log content must never create a lane file: {lane}"
            );
        }
        // 运行事件继续正常流向持久化 writer（对照：log/status 走 PersistentEventSink）。
        emit_status(&persistent, &identity, "running", "overall", None, None);
    }

    struct RecordingRemoteLogSink {
        events: Arc<Mutex<Vec<RemoteLogEvent>>>,
    }

    impl RemoteLogSink for RecordingRemoteLogSink {
        fn remote_log(&self, event: RemoteLogEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    struct RemoteLogOnlyFake {
        lines: Arc<Mutex<VecDeque<(String, String)>>>,
    }

    impl RemoteFs for RemoteLogOnlyFake {
        fn metadata(
            &self,
            _path: &str,
        ) -> Result<Option<crate::tools::release_package_deploy::RemoteMetadata>, DeployError>
        {
            Ok(None)
        }

        fn create_dir(&mut self, _path: &str) -> Result<(), DeployError> {
            Ok(())
        }

        fn read_dir(
            &self,
            _path: &str,
        ) -> Result<Vec<crate::tools::release_package_deploy::RemoteDirEntry>, DeployError>
        {
            Ok(Vec::new())
        }

        fn write_file(
            &mut self,
            _remote_path: &str,
            _local_path: &Path,
            _cancelled: &CancellationToken,
            _progress: &mut dyn FnMut(u64),
        ) -> Result<(), DeployError> {
            Ok(())
        }

        fn extract_tar_gz(
            &mut self,
            _archive_path: &str,
            _destination: &str,
            _cancelled: &CancellationToken,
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
            _cancelled: &CancellationToken,
            _output: &mut dyn FnMut(&str, String),
        ) -> Result<crate::tools::release_package_deploy::RemoteCommandResult, DeployError>
        {
            Ok(crate::tools::release_package_deploy::RemoteCommandResult { exit_code: 0 })
        }

        fn tail_log(
            &mut self,
            _path: &str,
            _lines: u32,
            cancelled: &CancellationToken,
            output: &mut dyn FnMut(&str, String),
        ) -> Result<crate::tools::release_package_deploy::RemoteCommandResult, DeployError>
        {
            loop {
                let Some((stream, line)) = self.lines.lock().unwrap().pop_front() else {
                    if cancelled.is_cancelled() {
                        return Err(DeployError::cancelled_command());
                    }
                    thread::sleep(Duration::from_millis(1));
                    continue;
                };
                output(&stream, line);
            }
        }
    }

    #[test]
    fn application_exit_waits_for_the_active_owner_and_has_a_bounded_timeout() {
        let is_active = Arc::new(AtomicBool::new(true));
        let worker_active = is_active.clone();
        let worker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            worker_active.store(false, Ordering::Release);
        });
        assert!(wait_for_release_with(Duration::from_secs(1), || {
            is_active.load(Ordering::Acquire)
        }));
        worker.join().unwrap();
        assert!(!wait_for_release_with(Duration::ZERO, || true));
    }

    #[test]
    fn health_check_exhaustion_keeps_deployment_and_reports_validation_failure() {
        let sink = CollectingSink::default();
        let cancelled = CancellationToken::new();
        let mut attempts = 0;

        let summary = run_health_check_with(
            &run_identity("health-failed"),
            succeeded_upload_summary(),
            "https://example.com/health",
            1,
            &cancelled,
            &sink,
            |_| {
                attempts += 1;
                Err("connection refused".into())
            },
            |_| true,
        );

        assert_eq!(summary.status, "deployed_health_check_failed");
        assert!(summary.remote_committed);
        assert_eq!(attempts, 2);
        assert!(summary.error.unwrap().contains("已部署但是验证失败"));
    }

    #[test]
    fn health_check_cancellation_during_retry_wait_stops_requests() {
        let sink = CollectingSink::default();
        let cancelled = CancellationToken::new();
        let mut attempts = 0;

        let summary = run_health_check_with(
            &run_identity("health-cancelled"),
            succeeded_upload_summary(),
            "https://example.com/health",
            3,
            &cancelled,
            &sink,
            |_| {
                attempts += 1;
                Ok(503)
            },
            |cancelled| {
                cancelled.cancel();
                false
            },
        );

        assert_eq!(summary.status, "cancelled");
        assert!(summary.remote_committed);
        assert_eq!(attempts, 1);
        assert!(summary.error.unwrap().contains("健康检查已按用户请求取消"));
    }
    #[cfg(windows)]
    impl CollectingSink {
        fn cancelling_during_archive(cancelled: CancellationToken) -> Self {
            Self {
                logs: Mutex::new(Vec::new()),
                statuses: Mutex::new(Vec::new()),
                cancel_on_archive: Some(cancelled),
            }
        }

        fn phases(&self) -> Vec<String> {
            self.statuses
                .lock()
                .unwrap()
                .iter()
                .filter(|event| event.status == "running")
                .map(|event| event.phase.clone())
                .fold(Vec::new(), |mut phases, phase| {
                    if phases.last() != Some(&phase) {
                        phases.push(phase);
                    }
                    phases
                })
        }

        fn last_status(&self, phase: &str) -> Option<String> {
            self.statuses
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|event| event.phase == phase)
                .map(|event| event.status.clone())
        }

        fn last_error(&self, phase: &str) -> Option<String> {
            self.statuses
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|event| event.phase == phase)
                .and_then(|event| event.error.clone())
        }
    }

    struct Sink;

    impl EventSink for Sink {
        fn log(&self, _event: LogEvent) {}
        fn status(&self, _event: StatusEvent) {}
        fn notification(&self, _event: GlobalNotification) {}
    }

    #[derive(Default)]
    struct TerminalSink {
        logs: Mutex<Vec<LogEvent>>,
        statuses: Mutex<Vec<StatusEvent>>,
        notifications: Mutex<Vec<GlobalNotification>>,
    }

    impl EventSink for TerminalSink {
        fn log(&self, event: LogEvent) {
            self.logs.lock().unwrap().push(event);
        }

        fn status(&self, event: StatusEvent) {
            self.statuses.lock().unwrap().push(event);
        }

        fn notification(&self, event: GlobalNotification) {
            self.notifications.lock().unwrap().push(event);
        }
    }

    #[derive(Default)]
    struct BlockingProgressSink {
        statuses: Mutex<Vec<StatusEvent>>,
        first_entered: Mutex<bool>,
        first_ready: std::sync::Condvar,
        release_first: Mutex<bool>,
        release_ready: std::sync::Condvar,
    }

    impl BlockingProgressSink {
        fn wait_until_first_event_blocks(&self) {
            let mut entered = self.first_entered.lock().unwrap();
            while !*entered {
                entered = self.first_ready.wait(entered).unwrap();
            }
        }

        fn release_first_event(&self) {
            *self.release_first.lock().unwrap() = true;
            self.release_ready.notify_all();
        }
    }

    impl EventSink for BlockingProgressSink {
        fn log(&self, _event: LogEvent) {}

        fn status(&self, event: StatusEvent) {
            if event.uploaded_bytes == Some(10) {
                *self.first_entered.lock().unwrap() = true;
                self.first_ready.notify_all();
                let mut release = self.release_first.lock().unwrap();
                while !*release {
                    release = self.release_ready.wait(release).unwrap();
                }
            }
            self.statuses.lock().unwrap().push(event);
        }

        fn notification(&self, _event: GlobalNotification) {}
    }

    #[test]
    fn upload_progress_is_initially_and_finally_forced_but_middle_is_throttled() {
        let start = Instant::now();
        assert!(should_emit_upload_progress(None, start, false));
        assert!(!should_emit_upload_progress(
            Some(start),
            start + Duration::from_millis(99),
            false,
        ));
        assert!(should_emit_upload_progress(
            Some(start),
            start + Duration::from_millis(100),
            false,
        ));
        assert!(should_emit_upload_progress(
            Some(start),
            start + Duration::from_millis(1),
            true,
        ));
    }

    #[test]
    fn upload_progress_aggregates_concurrent_bytes_without_bypassing_throttle() {
        let sink = Arc::new(TerminalSink::default());
        let reporter = Arc::new(UploadProgressReporter::new(
            sink.clone(),
            run_identity("run-progress"),
            200,
        ));
        let start = Instant::now();
        reporter.force_emit_at(start, false);

        let mut handles = Vec::new();
        for path in ["index.html", "app.jar"] {
            let reporter = Arc::clone(&reporter);
            handles.push(thread::spawn(move || {
                for _ in 0..100 {
                    reporter.report_at(1, path, start + Duration::from_millis(50));
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        reporter.force_emit_at(start + Duration::from_millis(100), true);

        let statuses = sink.statuses.lock().unwrap();
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].uploaded_bytes, Some(0));
        assert_eq!(statuses[1].uploaded_bytes, Some(200));
        assert_eq!(reporter.uploaded_bytes(), 200);
    }

    #[test]
    fn upload_progress_events_never_regress_when_the_first_sink_delivery_blocks() {
        let sink = Arc::new(BlockingProgressSink::default());
        let reporter = Arc::new(UploadProgressReporter::new(
            sink.clone(),
            run_identity("run-order"),
            20,
        ));
        let start = Instant::now();
        let first = {
            let reporter = Arc::clone(&reporter);
            thread::spawn(move || reporter.report_at(10, "first", start))
        };
        sink.wait_until_first_event_blocks();

        let (attempted_tx, attempted_rx) = std::sync::mpsc::channel();
        let second = {
            let reporter = Arc::clone(&reporter);
            thread::spawn(move || {
                attempted_tx.send(()).unwrap();
                reporter.report_at(10, "second", start + Duration::from_millis(100));
            })
        };
        attempted_rx.recv().unwrap();
        sink.release_first_event();
        first.join().unwrap();
        second.join().unwrap();

        let progress = sink
            .statuses
            .lock()
            .unwrap()
            .iter()
            .map(|event| event.uploaded_bytes.unwrap())
            .collect::<Vec<_>>();
        assert_eq!(progress, vec![10, 20]);
    }

    fn project() -> ReleasePackageEnvironmentConfig {
        ReleasePackageEnvironmentConfig {
            id: 7,
            project_id: 7,
            project_name: "test".into(),
            environment: ReleasePackageEnvironmentKind::Test,
            configured: true,
            output_root: "Z:\\output".into(),
            package_type: ReleasePackageType::LocalArchive,
            frontend_project_path: "Z:\\missing".into(),
            frontend_expected_branch: "master".into(),
            frontend_build_command: "exit 0".into(),
            frontend_success_keyword: String::new(),
            frontend_post_upload_command: String::new(),
            frontend_artifact_path: "dist".into(),
            frontend_artifact_mode: "copy_directory".into(),
            backend_project_path: "Z:\\missing".into(),
            backend_expected_branch: "master".into(),
            backend_build_command: "exit 0".into(),
            backend_success_keyword: String::new(),
            backend_post_upload_command: String::new(),
            backend_artifact_path: "server.jar".into(),
            ssh_host: String::new(),
            ssh_port: 22,
            ssh_username: String::new(),
            ssh_auth_type: "password".into(),
            vault_entry_id: None,
            ssh_private_key_path: String::new(),
            frontend_remote_dir: String::new(),
            backend_remote_path: String::new(),
            backend_log_path: String::new(),
            health_check_enabled: false,
            health_check_url: String::new(),
            health_check_max_retries: 6,
            post_upload_command_timeout_seconds: 600,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn run_identity(run_id: &str) -> RunIdentity {
        let mut project = project();
        project.id = 42;
        project.project_id = 7;
        project.project_name = "客户门户".into();
        project.environment = ReleasePackageEnvironmentKind::Production;
        RunIdentity::new(run_id, &project)
    }

    #[cfg(windows)]
    fn frontend_build_project(root: &Path, artifact_mode: &str) -> ReleasePackageEnvironmentConfig {
        let frontend_project = root.join("web");
        let backend_project = root.join("server");
        fs::create_dir_all(&frontend_project).unwrap();
        fs::create_dir_all(&backend_project).unwrap();
        let mut project = project();
        project.frontend_project_path = frontend_project.to_string_lossy().into_owned();
        project.frontend_build_command =
            "New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web"
                .into();
        project.frontend_artifact_path = "dist".into();
        project.frontend_artifact_mode = artifact_mode.into();
        project.backend_project_path = backend_project.to_string_lossy().into_owned();
        project
    }

    #[cfg(windows)]
    fn keyword_build_project(root: &Path) -> ReleasePackageEnvironmentConfig {
        let frontend_project = root.join("web");
        let backend_project = root.join("server");
        fs::create_dir_all(&frontend_project).unwrap();
        fs::create_dir_all(&backend_project).unwrap();
        let mut project = project();
        project.frontend_project_path = frontend_project.to_string_lossy().into_owned();
        project.frontend_build_command =
            "New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web"
                .into();
        project.frontend_artifact_path = "dist".into();
        project.backend_project_path = backend_project.to_string_lossy().into_owned();
        project.backend_build_command =
            "New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar jar"
                .into();
        project.backend_artifact_path = "target/app.jar".into();
        project
    }

    #[cfg(windows)]
    fn run_keyword_build(
        project: ReleasePackageEnvironmentConfig,
        targets: Vec<ReleaseTarget>,
    ) -> BuildSummary {
        run_build_pipeline(
            &run_identity("keyword-run"),
            project,
            targets,
            CancellationToken::new(),
            ProcessSlots::new(),
            Arc::new(CollectingSink::default()),
        )
        .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn empty_success_keyword_keeps_existing_build_success_behavior() {
        let root = TestDir::new();
        let project = keyword_build_project(&root.0);

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "succeeded");
        assert_eq!(summary.built_targets.len(), 1);
        assert!(summary.error.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn frontend_success_keyword_can_match_stdout_line() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.frontend_success_keyword = "Build completed".into();
        project.frontend_build_command =
            "Write-Output 'Build completed'; New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web".into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "succeeded");
        assert_eq!(summary.built_targets.len(), 1);
        assert!(summary.error.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn backend_success_keyword_can_match_stderr_line() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.backend_success_keyword = "BUILD SUCCESS".into();
        project.backend_build_command =
            "[Console]::Error.WriteLine('BUILD SUCCESS'); New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar jar".into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Backend]);

        assert_eq!(summary.status, "succeeded");
        assert_eq!(summary.built_targets.len(), 1);
        assert!(summary.error.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn success_keyword_matching_is_case_sensitive() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.frontend_success_keyword = "Build completed".into();
        project.frontend_build_command =
            "Write-Output 'build completed'; New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web".into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "failed");
        assert!(summary.built_targets.is_empty());
        let error = summary.error.unwrap();
        assert!(error.contains("frontend："));
        assert!(error.contains("前端构建命令退出成功，但日志未匹配成功关键字：Build completed"));
    }

    #[cfg(windows)]
    #[test]
    fn nonzero_exit_code_fails_even_when_success_keyword_matches() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.frontend_success_keyword = "Build completed".into();
        project.frontend_build_command =
            "Write-Output 'Build completed'; New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web; exit 9".into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "failed");
        assert!(summary.built_targets.is_empty());
        let error = summary.error.unwrap();
        assert!(error.contains("frontend：PowerShell 命令退出码：9"));
        assert!(!error.contains("日志未匹配成功关键字"));
    }

    #[cfg(windows)]
    #[test]
    fn matched_success_keyword_still_requires_valid_artifact() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.frontend_success_keyword = "Build completed".into();
        project.frontend_build_command = "Write-Output 'Build completed'".into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "failed");
        assert!(summary.built_targets.is_empty());
        let error = summary.error.unwrap();
        assert!(error.contains("frontend：前端产物必须是文件夹"));
        assert!(!error.contains("日志未匹配成功关键字"));
    }

    #[cfg(windows)]
    #[test]
    fn unselected_target_success_keyword_is_not_checked() {
        let root = TestDir::new();
        let mut project = keyword_build_project(&root.0);
        project.backend_success_keyword = "BACKEND_DONE".into();
        project.backend_build_command =
            "New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar jar"
                .into();

        let summary = run_keyword_build(project, vec![ReleaseTarget::Frontend]);

        assert_eq!(summary.status, "succeeded");
        assert_eq!(summary.built_targets.len(), 1);
        assert!(summary
            .built_targets
            .iter()
            .all(|target| target.target == ReleaseTarget::Frontend));
        assert!(summary.error.is_none());
    }

    #[cfg(windows)]
    fn run_local_cleanup_warning_case(
        selected_count: usize,
        build_error: Option<&str>,
    ) -> (TestDir, PathBuf, PipelineSummary) {
        let root = TestDir::new();
        let output = root.0.join("output");
        let final_path = output.join("release");
        let backup_path = output.join(".lazycat-release-package-run-local-cleanup.backup");
        let source = root.0.join("dist");
        fs::create_dir_all(&final_path).unwrap();
        fs::write(final_path.join("old.txt"), "old").unwrap();
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("index.html"), "new").unwrap();

        let summary = run_local_archive_pipeline_with_commit(
            &run_identity("run-local-cleanup"),
            BuildSummary {
                status: if build_error.is_some() {
                    "partially_succeeded"
                } else {
                    "succeeded"
                },
                built_targets: vec![BuiltTarget {
                    target: ReleaseTarget::Frontend,
                    source_path: source,
                    artifact_mode: "copy_directory".into(),
                }],
                selected_count,
                error: build_error.map(str::to_owned),
            },
            output,
            "release".into(),
            true,
            CancellationToken::new(),
            Arc::new(Sink),
            move |archive, cancelled| {
                let mut rename_count = 0;
                archive.commit_with_rename(cancelled, |source, target, _| {
                    rename_count += 1;
                    fs::rename(source, target)
                        .map_err(crate::tools::release_package_archive::RenameFailure::Io)?;
                    if rename_count == 2 {
                        fs::remove_dir_all(&backup_path).unwrap();
                        fs::write(&backup_path, "cannot remove as directory").unwrap();
                    }
                    Ok(())
                })
            },
        )
        .unwrap();

        (root, final_path, summary)
    }

    fn consumed_preflight_with_existing(
        expected_existing_targets: Vec<RemoteTarget>,
    ) -> ConsumedPreflight {
        ConsumedPreflight {
            binding: crate::tools::release_package_remote::PreflightBinding {
                environment_id: 7,
                project_id: 7,
                environment: ReleasePackageEnvironmentKind::Test,
                endpoint: crate::tools::release_package_remote::RemoteEndpoint {
                    host: "server.example".into(),
                    port: 22,
                    username: "deploy".into(),
                },
                auth_type: "password".into(),
                vault_entry_id: None,
                private_key_path: String::new(),
                targets: vec![RemoteTarget::Frontend, RemoteTarget::Backend],
                command_retry_token: None,
                frontend_remote_dir: "/srv/app/web".into(),
                backend_remote_path: "/srv/app/app.jar".into(),
            },
            expected_fingerprint: "SHA256:trusted".into(),
            secret: crate::tools::release_package_remote::AuthSecret::Password(
                zeroize::Zeroizing::new("secret".into()),
            ),
            expected_existing_targets,
        }
    }

    #[test]
    fn terminal_result_emits_status_and_one_package_notification() {
        let sink = TerminalSink::default();
        let mut project = project();
        project.id = 42;
        project.project_id = 7;
        project.project_name = "客户门户".into();
        project.environment = ReleasePackageEnvironmentKind::Production;
        emit_terminal_result(
            &sink,
            &run_identity("run-1"),
            &project,
            Ok(PipelineSummary {
                status: "succeeded",
                archive_path: Some(PathBuf::from("D:\\release\\target")),
                manifests: Vec::new(),
                error: None,
                retry_descriptor: None,
                remote_committed: false,
                local_committed: false,
                failed_commands: Vec::new(),
            }),
            true,
        );
        let logs = sink.logs.lock().unwrap();
        assert_eq!(logs.len(), 2);
        assert!(logs.iter().any(|event| {
            event.phase == "frontend" && event.stream == "system" && event.line == "已完成打包"
        }));
        assert!(logs.iter().any(|event| {
            event.phase == "backend" && event.stream == "system" && event.line == "已完成打包"
        }));
        assert!(logs.iter().all(|event| event.environment_id == 42));
        let statuses = sink.statuses.lock().unwrap();
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].environment_id, 42);
        assert_eq!(statuses[0].project_id, 7);
        assert_eq!(
            statuses[0].environment,
            ReleasePackageEnvironmentKind::Production
        );
        assert_eq!(sink.notifications.lock().unwrap().len(), 1);
    }

    #[test]
    fn cancelled_result_emits_status_and_one_notification() {
        let sink = TerminalSink::default();
        emit_terminal_result(
            &sink,
            &run_identity("run-1"),
            &project(),
            Err(PipelineError::Cancelled { phase: "overall" }),
            true,
        );
        assert_eq!(sink.statuses.lock().unwrap()[0].status, "cancelled");
        assert_eq!(sink.notifications.lock().unwrap().len(), 1);
    }

    #[test]
    fn post_upload_commands_run_after_commit_in_target_order() {
        let sink = Arc::new(CollectingSink::default());
        let (remote, calls) = CommandRemote::new([Ok(7), Ok(0)]);
        let commands = vec![
            CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web"),
            CommandSnapshot::new(ReleaseTarget::Backend, "restart-api"),
        ];

        let summary = run_post_upload_commands(
            &run_identity("post-upload-run"),
            succeeded_upload_summary(),
            commands,
            Box::new(remote),
            CancellationToken::new(),
            Duration::from_secs(600),
            sink.clone(),
        );

        assert_eq!(
            *calls.lock().unwrap(),
            vec!["reload-web".to_string(), "restart-api".to_string()]
        );
        assert_eq!(summary.status, "upload_succeeded_command_failed");
        assert!(summary.remote_committed);
        assert!(summary.retry_descriptor.is_none());
        assert_eq!(summary.failed_commands.len(), 1);
        assert_eq!(summary.failed_commands[0].target, ReleaseTarget::Frontend);
        let logs = sink.logs.lock().unwrap();
        assert!(logs.iter().any(|event| event.line.contains("[前端命令]")));
        assert!(logs.iter().any(|event| event.line.contains("[后端命令]")));
        let statuses = sink.statuses.lock().unwrap();
        let command_states = statuses
            .iter()
            .filter_map(|event| {
                Some((
                    event.command_target.as_deref()?.to_string(),
                    event.command_status.as_deref()?.to_string(),
                ))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            command_states,
            vec![
                ("frontend".into(), "running".into()),
                ("frontend".into(), "failed".into()),
                ("backend".into(), "running".into()),
                ("backend".into(), "succeeded".into()),
            ]
        );
        assert!(statuses.iter().any(|event| {
            event.command_target.as_deref() == Some("frontend")
                && event.command_status.as_deref() == Some("failed")
                && event
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("退出码：7"))
        }));
    }

    #[test]
    fn post_upload_command_timeout_keeps_uploaded_files_and_allows_retry() {
        let timeout = Duration::from_secs(42);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let (mut remote, _calls) = CommandRemote::new([Err(DeployError::failed(
            "上传后命令超时（最长运行时间 42 秒），远端进程状态未知",
        ))]);
        remote.record_timeouts(Arc::clone(&observed));

        let summary = run_post_upload_commands(
            &run_identity("post-upload-timeout"),
            succeeded_upload_summary(),
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "slow-deploy")],
            Box::new(remote),
            CancellationToken::new(),
            timeout,
            Arc::new(CollectingSink::default()),
        );

        assert_eq!(*observed.lock().unwrap(), vec![timeout]);
        assert_eq!(summary.status, "upload_succeeded_command_failed");
        assert!(summary.remote_committed);
        assert_eq!(summary.failed_commands.len(), 1);
        assert!(summary
            .error
            .as_deref()
            .is_some_and(|error| error.contains("上传后命令未全部成功")));
    }

    #[test]
    fn committed_cleanup_warning_keeps_control_for_post_upload_commands() {
        let sink = Arc::new(CollectingSink::default());
        let (remote, calls) = CommandRemote::new([Ok(0)]);
        let backup_path = "/srv/app/web.__lazycat_backup_run-1";
        let (summary, control) = resolve_deployment_result(
            succeeded_upload_summary(),
            Ok(DeploymentSuccess {
                control: Box::new(remote),
                warning: Some(DeployError {
                    message: "远端提交成功，但旧版本备份清理失败".into(),
                    cancelled: false,
                    committed: true,
                    recovery_paths: vec![backup_path.into()],
                }),
            }),
        );

        let summary = run_post_upload_commands(
            &run_identity("post-upload-run"),
            summary,
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")],
            control.expect("committed deployment keeps its control connection"),
            CancellationToken::new(),
            Duration::from_secs(600),
            sink,
        );

        assert_eq!(*calls.lock().unwrap(), vec!["reload-web".to_string()]);
        assert!(summary.remote_committed);
        let warning = summary.error.expect("cleanup warning is preserved");
        assert!(warning.contains("旧版本备份清理失败"));
        assert!(warning.contains(backup_path));
    }

    #[test]
    fn post_upload_command_failure_preserves_existing_committed_warning() {
        let (remote, _calls) = CommandRemote::new([Ok(7)]);
        let backup_path = "/srv/app/web.__lazycat_backup_run-1";
        let mut summary = succeeded_upload_summary();
        summary.error = Some(format!(
            "远端提交成功，但旧版本备份清理失败；需人工检查：{backup_path}"
        ));

        let summary = run_post_upload_commands(
            &run_identity("post-upload-run"),
            summary,
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")],
            Box::new(remote),
            CancellationToken::new(),
            Duration::from_secs(600),
            Arc::new(CollectingSink::default()),
        );

        assert_eq!(summary.status, "upload_succeeded_command_failed");
        let error = summary.error.expect("both warnings are preserved");
        assert!(error.contains("旧版本备份清理失败"));
        assert!(error.contains(backup_path));
        assert!(error.contains("上传后命令未全部成功"));
    }

    #[test]
    fn post_upload_commands_skip_when_upload_was_not_committed() {
        let (remote, calls) = CommandRemote::new([Ok(0)]);
        let mut summary = succeeded_upload_summary();
        summary.remote_committed = false;
        summary.status = "package_succeeded_upload_failed";

        let result = run_post_upload_commands(
            &run_identity("post-upload-run"),
            summary,
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")],
            Box::new(remote),
            CancellationToken::new(),
            Duration::from_secs(600),
            Arc::new(CollectingSink::default()),
        );

        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(result.status, "package_succeeded_upload_failed");
    }

    #[test]
    fn post_upload_commands_keep_success_when_no_command_is_configured() {
        let (remote, calls) = CommandRemote::new([]);
        let sink = Arc::new(CollectingSink::default());
        let mut upload = succeeded_upload_summary();
        upload.manifests = [ReleaseTarget::Frontend, ReleaseTarget::Backend]
            .into_iter()
            .map(|target| ArtifactManifest {
                target,
                source_path: PathBuf::new(),
                entries: Vec::new(),
                file_count: 0,
                total_bytes: 0,
            })
            .collect();

        let summary = run_post_upload_commands(
            &run_identity("post-upload-run"),
            upload,
            Vec::new(),
            Box::new(remote),
            CancellationToken::new(),
            Duration::from_secs(600),
            sink.clone(),
        );

        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(summary.status, "succeeded");
        assert!(summary.failed_commands.is_empty());
        let command_states = sink
            .statuses
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| {
                Some((
                    event.command_target.as_deref()?.to_string(),
                    event.command_status.as_deref()?.to_string(),
                ))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            command_states,
            vec![
                ("frontend".to_string(), "skipped".to_string()),
                ("backend".to_string(), "skipped".to_string()),
            ]
        );
    }

    #[test]
    fn post_upload_command_cancellation_stops_later_commands_without_retry_snapshot() {
        let cancelled = CancellationToken::new();
        let (remote, calls) = CommandRemote::cancelling_after([Ok(0), Ok(0)], 1, cancelled.clone());
        let sink = Arc::new(CollectingSink::default());

        let summary = run_post_upload_commands(
            &run_identity("post-upload-run"),
            succeeded_upload_summary(),
            vec![
                CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web"),
                CommandSnapshot::new(ReleaseTarget::Backend, "restart-api"),
            ],
            Box::new(remote),
            cancelled,
            Duration::from_secs(600),
            sink.clone(),
        );

        assert_eq!(*calls.lock().unwrap(), vec!["reload-web".to_string()]);
        assert_eq!(summary.status, "cancelled");
        assert!(summary.remote_committed);
        assert!(summary.failed_commands.is_empty());
        assert!(summary.error.unwrap().contains("服务器文件已上传"));
        let statuses = sink.statuses.lock().unwrap();
        let cancelled_targets = statuses
            .iter()
            .filter(|event| event.command_status.as_deref() == Some("cancelled"))
            .filter_map(|event| event.command_target.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(cancelled_targets, vec!["frontend", "backend"]);
    }
    #[test]
    fn upload_failure_keeps_source_manifests_without_archive_path() {
        let manifest = ArtifactManifest {
            target: ReleaseTarget::Backend,
            source_path: PathBuf::from(r"D:\build\app.jar"),
            entries: Vec::new(),
            file_count: 0,
            total_bytes: 0,
        };
        let summary = combine_package_and_deploy(
            PipelineSummary {
                status: "succeeded",
                archive_path: None,
                manifests: vec![manifest.clone()],
                error: None,
                retry_descriptor: None,
                remote_committed: false,
                local_committed: false,
                failed_commands: Vec::new(),
            },
            Err(DeployError::failed("SFTP 传输中断")),
        );

        assert_eq!(summary.status, "package_succeeded_upload_failed");
        assert!(summary.archive_path.is_none());
        assert_eq!(summary.retry_descriptor.unwrap().manifests, vec![manifest]);
    }

    #[test]
    fn deployment_request_failure_keeps_post_upload_commands_for_retry() {
        let manifest = ArtifactManifest {
            target: ReleaseTarget::Frontend,
            source_path: PathBuf::from(r"D:\build\dist"),
            entries: Vec::new(),
            file_count: 0,
            total_bytes: 0,
        };
        let mut upload_project = project();
        upload_project.frontend_post_upload_command = "reload-web".into();
        let summary = PipelineSummary {
            status: "succeeded",
            archive_path: None,
            manifests: vec![manifest],
            error: None,
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        };

        let result = run_deployment_phase(
            &run_identity("initial-request-failure"),
            &upload_project,
            summary,
            DeployAuthorization {
                consumed: consumed_preflight_with_existing(Vec::new()),
            },
            CancellationToken::new(),
            CancellationToken::new(),
            &Arc::new(SshSocketRegistry::new()),
            Arc::new(Sink),
            noop_remote_log_sink(),
        );

        assert_eq!(result.status, "package_succeeded_upload_failed");
        assert_eq!(
            result.retry_descriptor.unwrap().commands,
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")]
        );
    }

    #[test]
    fn committed_cleanup_warning_survives_terminal_result_without_retry_token() {
        let backup_path = "/srv/app/app.jar.__lazycat_backup_run-1";
        let summary = combine_package_and_deploy(
            PipelineSummary {
                status: "succeeded",
                archive_path: None,
                manifests: Vec::new(),
                error: None,
                retry_descriptor: None,
                remote_committed: false,
                local_committed: false,
                failed_commands: Vec::new(),
            },
            Err(DeployError {
                message: "远端提交成功，但旧版本备份清理失败".into(),
                cancelled: false,
                committed: true,
                recovery_paths: vec![backup_path.into()],
            }),
        );
        let mut upload_project = project();
        upload_project.package_type = ReleasePackageType::ServerUpload;
        let sink = TerminalSink::default();
        emit_terminal_result(
            &sink,
            &run_identity("run-upload-cleanup"),
            &upload_project,
            Ok(summary),
            false,
        );

        let status = &sink.statuses.lock().unwrap()[0];
        assert_eq!(status.status, "succeeded");
        assert!(status.archive_path.is_none());
        assert!(status.retry_token.is_none());
        let error = status.error.as_ref().unwrap();
        assert!(error.contains("旧版本备份清理失败"));
        assert!(error.contains(backup_path));
        assert_eq!(sink.notifications.lock().unwrap().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn local_committed_cleanup_warning_preserves_success_summary() {
        let (_root, final_path, summary) = run_local_cleanup_warning_case(1, None);

        assert_eq!(summary.status, "succeeded");
        assert_eq!(summary.archive_path.as_deref(), Some(final_path.as_path()));
        assert!(summary.retry_descriptor.is_none());
        let error = summary.error.unwrap();
        assert!(error.contains("清理旧归档备份"));
        assert!(error.contains("run-local-cleanup.backup"));
    }

    #[cfg(windows)]
    #[test]
    fn local_committed_cleanup_warning_preserves_partial_summary() {
        let (_root, final_path, summary) =
            run_local_cleanup_warning_case(2, Some("backend：构建失败"));

        assert_eq!(summary.status, "partially_succeeded");
        assert_eq!(summary.archive_path.as_deref(), Some(final_path.as_path()));
        assert!(summary.retry_descriptor.is_none());
        let error = summary.error.unwrap();
        assert!(error.contains("backend：构建失败"));
        assert!(error.contains("清理旧归档备份"));
        assert!(error.contains("run-local-cleanup.backup"));
    }

    #[cfg(windows)]
    #[test]
    fn late_cancellation_does_not_override_local_committed_cleanup_warning() {
        let (_root, final_path, summary) = run_local_cleanup_warning_case(1, None);
        let cancelled = cancelled_token();
        let finished = CancellationToken::new();
        let cancel_won = CancellationToken::new();

        let result = claim_pipeline_result(
            Ok(summary),
            &cancelled,
            &finished,
            &cancel_won,
            &Mutex::new(()),
        )
        .unwrap();

        assert_eq!(result.status, "succeeded");
        assert_eq!(result.archive_path.as_deref(), Some(final_path.as_path()));
        assert!(result
            .error
            .as_deref()
            .is_some_and(|error| error.contains("清理旧归档备份")));
        assert!(!cancel_won.is_cancelled());
    }

    #[test]
    fn upload_failure_status_contains_a_session_retry_token() {
        let sink = TerminalSink::default();
        let package = PipelineSummary {
            status: "succeeded",
            archive_path: None,
            manifests: vec![ArtifactManifest {
                target: ReleaseTarget::Backend,
                source_path: PathBuf::from(r"D:\build\app.jar"),
                entries: Vec::new(),
                file_count: 0,
                total_bytes: 0,
            }],
            error: None,
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        };

        emit_terminal_result(
            &sink,
            &run_identity("run-upload-failed"),
            &project(),
            Ok(combine_package_and_deploy(
                package,
                Err(DeployError::failed("SFTP 传输中断")),
            )),
            true,
        );

        let statuses = sink.statuses.lock().unwrap();
        assert_eq!(statuses[0].status, "package_succeeded_upload_failed");
        assert!(statuses[0].retry_token.is_some());
    }

    #[test]
    fn retry_terminal_result_does_not_emit_package_completion_logs() {
        let sink = TerminalSink::default();
        emit_terminal_result(
            &sink,
            &run_identity("retry-run"),
            &project(),
            Ok(PipelineSummary {
                status: "succeeded",
                archive_path: None,
                manifests: Vec::new(),
                error: None,
                retry_descriptor: None,
                remote_committed: true,
                local_committed: false,
                failed_commands: Vec::new(),
            }),
            false,
        );

        assert!(sink.logs.lock().unwrap().is_empty());
    }

    #[test]
    fn partial_package_result_is_not_eligible_for_upload() {
        let summary = PipelineSummary {
            status: "partially_succeeded",
            archive_path: Some(PathBuf::from(r"D:\release\portal")),
            manifests: Vec::new(),
            error: Some("frontend failed".into()),
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        };

        assert!(!package_can_upload(&summary));
    }

    #[test]
    fn upload_cancellation_has_no_archive_path() {
        let summary = combine_package_and_deploy(
            PipelineSummary {
                status: "succeeded",
                archive_path: None,
                manifests: Vec::new(),
                error: None,
                retry_descriptor: None,
                remote_committed: false,
                local_committed: false,
                failed_commands: Vec::new(),
            },
            Err(DeployError::cancelled()),
        );
        let result = claim_pipeline_result(
            Ok(summary),
            &cancelled_token(),
            &CancellationToken::new(),
            &CancellationToken::new(),
            &Mutex::new(()),
        );

        assert!(matches!(
            result,
            Err(PipelineError::Cancelled { phase: "overall" })
        ));
    }

    /// 兄弟目标失败只置位上传停止闸门，不把这次运行判成用户中止。
    ///
    /// 闸门本身由 `deploy_parallel` 在生产路径上置位（`release_package_deploy.rs`
    /// 的 `parallel_deploy_stops_sibling_after_upload_failure` 锁定），这里锁定的是它的
    /// 下游后果：终态认领只看中止请求，因此结果必须落在"打包成功但上传失败"上，
    /// 而不是被折叠成「已中止」。
    #[test]
    fn sibling_upload_failure_is_not_claimed_as_user_cancellation() {
        let cancelled = CancellationToken::new();
        let finished = CancellationToken::new();
        let cancel_won = CancellationToken::new();
        let result = claim_pipeline_result(
            Ok(combine_package_and_deploy(
                PipelineSummary {
                    status: "succeeded",
                    archive_path: None,
                    manifests: Vec::new(),
                    error: None,
                    retry_descriptor: None,
                    remote_committed: false,
                    local_committed: false,
                    failed_commands: Vec::new(),
                },
                Err(DeployError::failed("并行上传因其他目标失败而停止")),
            )),
            &cancelled,
            &finished,
            &cancel_won,
            &Mutex::new(()),
        )
        .unwrap();

        assert_eq!(result.status, "package_succeeded_upload_failed");
        assert_eq!(
            result.error.as_deref(),
            Some("并行上传因其他目标失败而停止")
        );
        assert!(!cancelled.is_cancelled());
        assert!(!cancel_won.is_cancelled());
    }

    #[test]
    fn start_rejects_remote_overwrite_not_confirmed_by_preflight() {
        let consumed = consumed_preflight_with_existing(vec![RemoteTarget::Frontend]);

        assert!(validate_remote_overwrite(&consumed, &[]).is_err());
        assert!(validate_remote_overwrite(&consumed, &[ReleaseTarget::Frontend]).is_ok());
        assert!(validate_remote_overwrite(
            &consumed_preflight_with_existing(Vec::new()),
            &[ReleaseTarget::Frontend]
        )
        .is_err());
    }

    #[test]
    fn pipeline_cancellation_reports_the_active_phase() {
        let result = run_build_pipeline(
            &run_identity("run-phase"),
            project(),
            vec![ReleaseTarget::Frontend],
            cancelled_token(),
            ProcessSlots::new(),
            Arc::new(Sink),
        );
        assert!(matches!(
            result,
            Err(PipelineError::Cancelled { phase: "overall" })
        ));
    }

    #[test]
    fn completed_run_rejects_late_cancellation() {
        let cancelled = CancellationToken::new();
        let upload_stop = CancellationToken::new();
        let finished = CancellationToken::new();
        let claim_lock = Arc::new(Mutex::new(()));
        {
            let _guard = claim_lock.lock().unwrap();
            finished.cancel();
        }
        let active = ActiveRun {
            run_id: "finished".into(),
            cancelled: cancelled.clone(),
            upload_stop: upload_stop.clone(),
            process_slots: ProcessSlots::new(),
            ssh_sockets: Arc::new(SshSocketRegistry::new()),
            finished,
            claim_lock,
        };
        assert!(!request_cancel(&active));
        assert!(!cancelled.is_cancelled());
        assert!(!upload_stop.is_cancelled());
    }

    #[test]
    fn cancellation_closes_the_active_ssh_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let first = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let second = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut first_server, _) = listener.accept().unwrap();
        let (mut second_server, _) = listener.accept().unwrap();
        let ssh_sockets = Arc::new(SshSocketRegistry::new());
        ssh_sockets.register(first).unwrap();
        ssh_sockets.register(second).unwrap();
        let cancelled = CancellationToken::new();
        let upload_stop = CancellationToken::new();
        let active = ActiveRun {
            run_id: "uploading".into(),
            cancelled: cancelled.clone(),
            upload_stop: upload_stop.clone(),
            process_slots: ProcessSlots::new(),
            ssh_sockets: ssh_sockets.clone(),
            finished: CancellationToken::new(),
            claim_lock: Arc::new(Mutex::new(())),
        };

        assert!(request_cancel(&active));
        assert!(cancelled.is_cancelled());
        assert!(upload_stop.is_cancelled());
        assert_eq!(ssh_sockets.len_for_test(), 0);
        let mut byte = [0_u8; 1];
        assert_eq!(first_server.read(&mut byte).unwrap(), 0);
        assert_eq!(second_server.read(&mut byte).unwrap(), 0);
    }

    #[test]
    fn cancellation_before_terminal_claim_wins_with_archive_phase() {
        let cancelled = cancelled_token();
        let finished = CancellationToken::new();
        let cancel_won = CancellationToken::new();
        let result = claim_pipeline_result(
            Ok(PipelineSummary {
                status: "succeeded",
                archive_path: Some(PathBuf::from("archive")),
                manifests: Vec::new(),
                error: None,
                retry_descriptor: None,
                remote_committed: false,
                local_committed: false,
                failed_commands: Vec::new(),
            }),
            &cancelled,
            &finished,
            &cancel_won,
            &Mutex::new(()),
        );
        assert!(matches!(
            result,
            Err(PipelineError::Cancelled { phase: "overall" })
        ));
        assert!(finished.is_cancelled());
        assert!(cancel_won.is_cancelled());
    }

    #[test]
    fn late_cancellation_does_not_override_a_committed_upload() {
        let cancelled = cancelled_token();
        let finished = CancellationToken::new();
        let cancel_won = CancellationToken::new();
        let package = PipelineSummary {
            status: "succeeded",
            archive_path: Some(PathBuf::from("archive")),
            manifests: Vec::new(),
            error: None,
            retry_descriptor: None,
            remote_committed: false,
            local_committed: false,
            failed_commands: Vec::new(),
        };
        let result = claim_pipeline_result(
            Ok(combine_package_and_deploy(package, Ok(()))),
            &cancelled,
            &finished,
            &cancel_won,
            &Mutex::new(()),
        )
        .unwrap();

        assert_eq!(result.status, "succeeded");
        assert!(!cancel_won.is_cancelled());
    }

    #[cfg(windows)]
    #[test]
    fn upload_summary_uses_built_sources_without_archive_path() {
        let root = TestDir::new();
        let source = root.0.join("dist");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("index.html"), "web").unwrap();
        let built = BuildSummary {
            status: "succeeded",
            built_targets: vec![BuiltTarget {
                target: ReleaseTarget::Frontend,
                source_path: source.clone(),
                artifact_mode: "zip_directory".into(),
            }],
            selected_count: 1,
            error: None,
        };

        let summary = build_upload_summary(built).unwrap();

        assert!(summary.archive_path.is_none());
        assert_eq!(summary.manifests[0].source_path, source);
        assert_eq!(summary.manifests[0].entries[0].relative_path, "index.html");
        assert!(!summary.manifests[0].entries[0]
            .relative_path
            .starts_with("dist/"));
    }

    #[cfg(windows)]
    #[test]
    fn retry_rejects_changed_live_artifacts() {
        let root = TestDir::new();
        let source = root.0.join("dist");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("index.html"), "v1").unwrap();
        let manifest = ArtifactManifest::from_directory(ReleaseTarget::Frontend, &source).unwrap();
        fs::write(source.join("index.html"), "changed-size").unwrap();
        let retry = RetryJob::from_manifests(7, vec![manifest]);
        let mut consumed = consumed_preflight_with_existing(Vec::new());
        consumed.binding.targets = vec![RemoteTarget::Frontend];

        let error = build_retry_deployment_request("retry", &retry, &consumed)
            .err()
            .unwrap();

        assert_eq!(error.message, "部署产物在打包后发生变化，请重新打包");
    }

    #[cfg(windows)]
    #[test]
    fn retry_recreates_a_fresh_frontend_transfer_archive() {
        let root = TestDir::new();
        let source = root.0.join("dist");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("index.html"), "v1").unwrap();
        let manifest = ArtifactManifest::from_directory(ReleaseTarget::Frontend, &source).unwrap();
        let retry = RetryJob::from_manifests(7, vec![manifest]);
        let mut consumed = consumed_preflight_with_existing(Vec::new());
        consumed.binding.targets = vec![RemoteTarget::Frontend];
        consumed.binding.frontend_remote_dir = "/srv/app/web".into();
        let cancelled = CancellationToken::new();
        let sink = Sink;

        let mut first = build_retry_deployment_request("retry-1", &retry, &consumed).unwrap();
        prepare_frontend_transfers(&run_identity("retry-1"), &mut first, &cancelled, &sink)
            .unwrap();
        let first_path = first.targets[0]
            .frontend_archive
            .as_ref()
            .unwrap()
            .path()
            .to_path_buf();

        let mut second = build_retry_deployment_request("retry-2", &retry, &consumed).unwrap();
        prepare_frontend_transfers(&run_identity("retry-2"), &mut second, &cancelled, &sink)
            .unwrap();
        let second_path = second.targets[0]
            .frontend_archive
            .as_ref()
            .unwrap()
            .path()
            .to_path_buf();

        assert_ne!(first_path, second_path);
        assert!(first_path.is_file());
        assert!(second_path.is_file());
        drop(first);
        assert!(!first_path.exists());
        assert!(second_path.is_file());
    }

    #[cfg(windows)]
    #[test]
    fn retry_request_failure_keeps_post_upload_commands_for_next_retry() {
        let root = TestDir::new();
        let source = root.0.join("app.jar");
        fs::write(&source, "v1").unwrap();
        let manifest = ArtifactManifest::from_file(ReleaseTarget::Backend, &source).unwrap();
        fs::write(&source, "changed-size").unwrap();
        let retry = RetryJob {
            environment_id: 7,
            source_run_id: "source-run".into(),
            descriptor: RetryDescriptor {
                manifests: vec![manifest],
                commands: vec![CommandSnapshot::new(ReleaseTarget::Backend, "restart-api")],
            },
        };
        let mut consumed = consumed_preflight_with_existing(Vec::new());
        consumed.binding.targets = vec![RemoteTarget::Backend];
        let project = project();

        let result = run_retry_deployment_phase(
            &run_identity("retry-request-failure"),
            &project,
            retry,
            DeployAuthorization { consumed },
            CancellationToken::new(),
            CancellationToken::new(),
            &Arc::new(SshSocketRegistry::new()),
            Arc::new(Sink),
            noop_remote_log_sink(),
        );

        assert_eq!(result.status, "package_succeeded_upload_failed");
        assert_eq!(
            result.retry_descriptor.unwrap().commands,
            vec![CommandSnapshot::new(ReleaseTarget::Backend, "restart-api")]
        );
    }

    #[test]
    fn retry_tokens_are_consumed_once_and_bound_to_the_environment() {
        let descriptor = RetryDescriptor {
            manifests: Vec::new(),
            commands: Vec::new(),
        };
        let token = issue_retry(7, "source-run", descriptor).unwrap();

        assert!(consume_retry(&token, 8).is_err());
        let retry = consume_retry(&token, 7).unwrap();
        assert_eq!(retry.environment_id, 7);
        assert!(consume_retry(&token, 7).is_err());
    }

    #[test]
    fn command_retry_contains_only_failed_commands_and_rotates_after_failure() {
        let binding = CommandAuthBinding {
            environment_id: 7,
            endpoint: RemoteEndpoint {
                host: "deploy.example.internal".into(),
                port: 22,
                username: "deploy".into(),
            },
            auth_type: "private_key".into(),
            vault_entry_id: None,
            private_key_path: r"C:\Users\tester\.ssh\deploy".into(),
            fingerprint_sha256: "SHA256:trusted".into(),
        };
        let failed = vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")];
        let first = issue_command_retry(7, "source-run", binding.clone(), failed.clone()).unwrap();

        let prepared = prepare_command_retry(&first, 7).unwrap();
        assert_eq!(prepared.targets, vec![ReleaseTarget::Frontend]);
        assert_eq!(prepared.binding, binding);
        assert_eq!(prepared.failed_commands, failed);

        let job = consume_command_retry(&first, 7).unwrap();
        assert!(consume_command_retry(&first, 7).is_err());
        assert!(prepare_command_retry(&first, 7).is_err());

        let second = finish_command_retry(
            job,
            "retry-run",
            vec![CommandSnapshot::new(ReleaseTarget::Frontend, "reload-web")],
        )
        .unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn command_retry_token_requires_its_binding_environment() {
        let error = issue_command_retry(
            8,
            "source-run",
            CommandAuthBinding {
                environment_id: 7,
                endpoint: RemoteEndpoint {
                    host: "deploy.example.internal".into(),
                    port: 22,
                    username: "deploy".into(),
                },
                auth_type: "password".into(),
                vault_entry_id: Some(9),
                private_key_path: String::new(),
                fingerprint_sha256: "SHA256:trusted".into(),
            },
            vec![CommandSnapshot::new(ReleaseTarget::Backend, "restart-api")],
        )
        .unwrap_err();

        assert_eq!(error, "命令重试令牌与环境快照不匹配");
    }

    #[test]
    fn command_retry_rejects_a_different_project_without_consuming_the_job() {
        let token = issue_command_retry(
            7,
            "source-run",
            CommandAuthBinding {
                environment_id: 7,
                endpoint: RemoteEndpoint {
                    host: "deploy.example.internal".into(),
                    port: 22,
                    username: "deploy".into(),
                },
                auth_type: "password".into(),
                vault_entry_id: Some(9),
                private_key_path: String::new(),
                fingerprint_sha256: "SHA256:trusted".into(),
            },
            vec![CommandSnapshot::new(ReleaseTarget::Backend, "restart-api")],
        )
        .unwrap();

        assert!(prepare_command_retry(&token, 8).is_err());
        assert!(consume_command_retry(&token, 8).is_err());
        assert!(prepare_command_retry(&token, 7).is_ok());
    }
    #[cfg(windows)]
    #[test]
    fn build_targets_returns_sources_without_archiving() {
        let root = TestDir::new();
        let frontend_project = root.0.join("web");
        let backend_project = root.0.join("server");
        let output_root = root.0.join("output");
        fs::create_dir_all(&frontend_project).unwrap();
        fs::create_dir_all(&backend_project).unwrap();
        let project = ReleasePackageEnvironmentConfig {
            id: 1,
            project_id: 1,
            project_name: "构建项目".into(),
            environment: ReleasePackageEnvironmentKind::Test,
            configured: true,
            output_root: output_root.to_string_lossy().into_owned(),
            package_type: ReleasePackageType::LocalArchive,
            frontend_project_path: frontend_project.to_string_lossy().into_owned(),
            frontend_expected_branch: "master".into(),
            frontend_build_command: "New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web".into(),
            frontend_success_keyword: String::new(),
            frontend_post_upload_command: String::new(),
            frontend_artifact_path: "dist".into(),
            frontend_artifact_mode: "copy_directory".into(),
            backend_project_path: backend_project.to_string_lossy().into_owned(),
            backend_expected_branch: "master".into(),
            backend_build_command: "New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar jar".into(),
            backend_success_keyword: String::new(),
            backend_post_upload_command: String::new(),
            backend_artifact_path: "target/app.jar".into(),
            ssh_host: String::new(),
            ssh_port: 22,
            ssh_username: String::new(),
            ssh_auth_type: "password".into(),
            vault_entry_id: None,
            ssh_private_key_path: String::new(),
            frontend_remote_dir: String::new(),
            backend_remote_path: String::new(),
            backend_log_path: String::new(),
            health_check_enabled: false,
            health_check_url: String::new(),
            health_check_max_retries: 6,
            post_upload_command_timeout_seconds: 600,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let summary = run_build_pipeline(
            &run_identity("build-run"),
            project,
            vec![ReleaseTarget::Frontend, ReleaseTarget::Backend],
            CancellationToken::new(),
            ProcessSlots::new(),
            Arc::new(CollectingSink::default()),
        )
        .unwrap();

        assert_eq!(summary.built_targets.len(), 2);
        assert!(summary.built_targets.iter().any(|target| {
            target.target == ReleaseTarget::Frontend
                && target.source_path == frontend_project.join("dist")
        }));
        assert!(summary.built_targets.iter().any(|target| {
            target.target == ReleaseTarget::Backend
                && target.source_path == backend_project.join("target/app.jar")
        }));
        assert!(!output_root.exists());
    }

    #[cfg(windows)]
    #[test]
    fn local_archive_failure_overrides_the_build_target_status() {
        let root = TestDir::new();
        let output_root = root.0.join("output");
        fs::create_dir(&output_root).unwrap();
        let project = frontend_build_project(&root.0, "invalid_mode");
        let sink = Arc::new(CollectingSink::default());
        let cancelled = CancellationToken::new();
        let build = run_build_pipeline(
            &run_identity("archive-failed"),
            project.clone(),
            vec![ReleaseTarget::Frontend],
            cancelled.clone(),
            ProcessSlots::new(),
            sink.clone(),
        )
        .unwrap();

        let summary = run_local_archive_pipeline(
            &run_identity("archive-failed"),
            build,
            output_root,
            "release".into(),
            false,
            cancelled,
            sink.clone(),
        )
        .unwrap();

        assert_eq!(summary.status, "failed");
        assert_eq!(sink.last_status("frontend").as_deref(), Some("failed"));
    }

    #[cfg(windows)]
    #[test]
    fn local_archive_setup_failure_preserves_the_build_error() {
        let root = TestDir::new();
        let backend = root.0.join("app.jar");
        fs::write(&backend, "jar").unwrap();
        let build = BuildSummary {
            status: "partially_succeeded",
            built_targets: vec![BuiltTarget {
                target: ReleaseTarget::Backend,
                source_path: backend,
                artifact_mode: "file".into(),
            }],
            selected_count: 2,
            error: Some("frontend：PowerShell 命令退出码：9".into()),
        };
        let sink = Arc::new(CollectingSink::default());

        let error = run_local_archive_pipeline(
            &run_identity("archive-setup-failed"),
            build,
            root.0.join("missing-output"),
            "release".into(),
            false,
            CancellationToken::new(),
            sink.clone(),
        )
        .unwrap_err();

        let PipelineError::Failed { message } = error else {
            panic!("expected archive failure");
        };
        assert!(message.contains("frontend：PowerShell 命令退出码：9"));
        assert!(message.contains("全局归档根目录不存在"));
        let backend_error = sink.last_error("backend").unwrap();
        assert!(backend_error.contains("全局归档根目录不存在"));
        assert!(!backend_error.contains("frontend：PowerShell 命令退出码：9"));
    }

    #[cfg(windows)]
    #[test]
    fn local_zip_archive_contains_the_frontend_directory() {
        let root = TestDir::new();
        let output_root = root.0.join("output");
        fs::create_dir(&output_root).unwrap();
        let project = frontend_build_project(&root.0, "zip_directory");
        let cancelled = CancellationToken::new();
        let build = run_build_pipeline(
            &run_identity("zip-run"),
            project.clone(),
            vec![ReleaseTarget::Frontend],
            cancelled.clone(),
            ProcessSlots::new(),
            Arc::new(Sink),
        )
        .unwrap();
        let summary = run_local_archive_pipeline(
            &run_identity("zip-run"),
            build,
            output_root,
            "release".into(),
            false,
            cancelled,
            Arc::new(Sink),
        )
        .unwrap();

        let archive_path = summary.archive_path.unwrap();
        let zip = fs::File::open(archive_path.join("dist.zip")).unwrap();
        let mut zip = zip::ZipArchive::new(zip).unwrap();
        assert!(zip.by_name("dist/index.html").is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn local_archive_overwrite_replaces_the_existing_directory() {
        let root = TestDir::new();
        let output_root = root.0.join("output");
        let existing = output_root.join("release");
        fs::create_dir_all(&existing).unwrap();
        fs::write(existing.join("stale.txt"), "stale").unwrap();
        let project = frontend_build_project(&root.0, "copy_directory");
        let cancelled = CancellationToken::new();
        let build = run_build_pipeline(
            &run_identity("overwrite-run"),
            project.clone(),
            vec![ReleaseTarget::Frontend],
            cancelled.clone(),
            ProcessSlots::new(),
            Arc::new(Sink),
        )
        .unwrap();
        let summary = run_local_archive_pipeline(
            &run_identity("overwrite-run"),
            build,
            output_root,
            "release".into(),
            true,
            cancelled,
            Arc::new(Sink),
        )
        .unwrap();

        let archive_path = summary.archive_path.unwrap();
        assert!(archive_path.join("dist/index.html").is_file());
        assert!(!archive_path.join("stale.txt").exists());
    }

    #[cfg(windows)]
    #[test]
    fn local_archive_cancellation_does_not_commit_and_marks_the_target_cancelled() {
        let root = TestDir::new();
        let output_root = root.0.join("output");
        fs::create_dir(&output_root).unwrap();
        let project = frontend_build_project(&root.0, "copy_directory");
        let cancelled = CancellationToken::new();
        let sink = Arc::new(CollectingSink::cancelling_during_archive(cancelled.clone()));
        let build = run_build_pipeline(
            &run_identity("cancel-archive"),
            project.clone(),
            vec![ReleaseTarget::Frontend],
            cancelled.clone(),
            ProcessSlots::new(),
            sink.clone(),
        )
        .unwrap();

        let result = run_local_archive_pipeline(
            &run_identity("cancel-archive"),
            build,
            output_root.clone(),
            "release".into(),
            false,
            cancelled,
            sink.clone(),
        );

        assert!(matches!(
            result,
            Err(PipelineError::Cancelled { phase: "overall" })
        ));
        assert!(!output_root.join("release").exists());
        assert_eq!(sink.last_status("frontend").as_deref(), Some("cancelled"));
    }

    #[cfg(windows)]
    #[test]
    fn mid_run_cancellation_keeps_the_whole_status_sequence_with_a_cancelled_terminal() {
        let root = TestDir::new();
        let output_root = root.0.join("output");
        fs::create_dir(&output_root).unwrap();
        let project = frontend_build_project(&root.0, "copy_directory");
        let identity = run_identity("cancel-sequence");
        let cancelled = CancellationToken::new();
        // 归档开始后置位中止请求，复现"构建成功、归档途中被中止"的真实时序。
        let sink = Arc::new(CollectingSink::cancelling_during_archive(cancelled.clone()));
        let build = run_build_pipeline(
            &identity,
            project.clone(),
            vec![ReleaseTarget::Frontend],
            cancelled.clone(),
            ProcessSlots::new(),
            sink.clone(),
        )
        .unwrap();
        let result = run_local_archive_pipeline(
            &identity,
            build,
            output_root,
            "release".into(),
            false,
            cancelled.clone(),
            sink.clone(),
        );
        // 中止请求必须走终态认领，才能得到整体「已中止」而不是把中止当成普通失败。
        let result = claim_pipeline_result(
            result,
            &cancelled,
            &CancellationToken::new(),
            &CancellationToken::new(),
            &Mutex::new(()),
        );
        emit_terminal_result(sink.as_ref(), &identity, &project, result, false);

        let sequence: Vec<(String, String)> = sink
            .statuses
            .lock()
            .unwrap()
            .iter()
            .map(|event| (event.phase.clone(), event.status.clone()))
            .collect();
        assert_eq!(
            sequence,
            vec![
                ("frontend".into(), "running".into()),
                ("frontend".into(), "succeeded".into()),
                ("frontend".into(), "cancelled".into()),
                ("overall".into(), "cancelled".into()),
            ]
        );
        assert_eq!(sequence.last().unwrap().0, "overall");
    }

    #[cfg(windows)]
    #[test]
    fn pipeline_builds_frontend_then_backend_and_archives_both() {
        let root = TestDir::new();
        let frontend_project = root.0.join("web");
        let backend_project = root.0.join("server");
        let output_root = root.0.join("output");
        fs::create_dir_all(&frontend_project).unwrap();
        fs::create_dir_all(&backend_project).unwrap();
        fs::create_dir_all(&output_root).unwrap();
        let project = ReleasePackageEnvironmentConfig {
            id: 1,
            project_id: 1,
            project_name: "冒烟项目".into(),
            environment: ReleasePackageEnvironmentKind::Test,
            configured: true,
            output_root: output_root.to_string_lossy().into_owned(),
            package_type: ReleasePackageType::LocalArchive,
            frontend_project_path: frontend_project.to_string_lossy().into_owned(),
            frontend_expected_branch: "master".into(),
            frontend_build_command: "New-Item -ItemType Directory -Force dist | Out-Null; Set-Content dist/index.html web".into(),
            frontend_success_keyword: String::new(),
            frontend_post_upload_command: String::new(),
            frontend_artifact_path: "dist".into(),
            frontend_artifact_mode: "copy_directory".into(),
            backend_project_path: backend_project.to_string_lossy().into_owned(),
            backend_expected_branch: "master".into(),
            backend_build_command: "New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar jar".into(),
            backend_success_keyword: String::new(),
            backend_post_upload_command: String::new(),
            backend_artifact_path: "target/app.jar".into(),
            ssh_host: String::new(),
            ssh_port: 22,
            ssh_username: String::new(),
            ssh_auth_type: "password".into(),
            vault_entry_id: None,
            ssh_private_key_path: String::new(),
            frontend_remote_dir: String::new(),
            backend_remote_path: String::new(),
            backend_log_path: String::new(),
            health_check_enabled: false,
            health_check_url: String::new(),
            health_check_max_retries: 6,
            post_upload_command_timeout_seconds: 600,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let sink = Arc::new(CollectingSink::default());
        let build = run_build_pipeline(
            &run_identity("smoke-run"),
            project.clone(),
            vec![ReleaseTarget::Frontend, ReleaseTarget::Backend],
            CancellationToken::new(),
            ProcessSlots::new(),
            sink.clone(),
        )
        .unwrap();
        let result = run_local_archive_pipeline(
            &run_identity("smoke-run"),
            build,
            output_root,
            "20260723-冒烟项目".into(),
            false,
            CancellationToken::new(),
            sink.clone(),
        )
        .unwrap();
        let archive_path = result.archive_path.unwrap();
        assert!(archive_path.join("dist/index.html").is_file());
        assert!(archive_path.join("app.jar").is_file());
        let phases = sink.phases();
        assert!(phases.contains(&"frontend".into()));
        assert!(phases.contains(&"backend".into()));
    }

    #[cfg(windows)]
    #[test]
    fn failed_frontend_does_not_stop_backend_and_commits_backend_artifact() {
        let root = TestDir::new();
        let frontend_project = root.0.join("web");
        let backend_project = root.0.join("server");
        let output_root = root.0.join("output");
        fs::create_dir_all(&frontend_project).unwrap();
        fs::create_dir_all(&backend_project).unwrap();
        fs::create_dir_all(&output_root).unwrap();
        let project = ReleasePackageEnvironmentConfig {
            id: 2,
            project_id: 2,
            project_name: "冒烟项目".into(),
            environment: ReleasePackageEnvironmentKind::Test,
            configured: true,
            output_root: output_root.to_string_lossy().into_owned(),
            package_type: ReleasePackageType::LocalArchive,
            frontend_project_path: frontend_project.to_string_lossy().into_owned(),
            frontend_expected_branch: "master".into(),
            frontend_build_command: "exit 9".into(),
            frontend_success_keyword: String::new(),
            frontend_post_upload_command: String::new(),
            frontend_artifact_path: "dist".into(),
            frontend_artifact_mode: "copy_directory".into(),
            backend_project_path: backend_project.to_string_lossy().into_owned(),
            backend_expected_branch: "master".into(),
            backend_build_command: "New-Item -ItemType Directory -Force target | Out-Null; Set-Content target/app.jar backend-ok".into(),
            backend_success_keyword: String::new(),
            backend_post_upload_command: String::new(),
            backend_artifact_path: "target/app.jar".into(),
            ssh_host: String::new(),
            ssh_port: 22,
            ssh_username: String::new(),
            ssh_auth_type: "password".into(),
            vault_entry_id: None,
            ssh_private_key_path: String::new(),
            frontend_remote_dir: String::new(),
            backend_remote_path: String::new(),
            backend_log_path: String::new(),
            health_check_enabled: false,
            health_check_url: String::new(),
            health_check_max_retries: 6,
            post_upload_command_timeout_seconds: 600,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let build = run_build_pipeline(
            &run_identity("failed-run"),
            project.clone(),
            vec![ReleaseTarget::Frontend, ReleaseTarget::Backend],
            CancellationToken::new(),
            ProcessSlots::new(),
            Arc::new(CollectingSink::default()),
        )
        .unwrap();
        let summary = run_local_archive_pipeline(
            &run_identity("failed-run"),
            build,
            output_root.clone(),
            "20260723-冒烟项目".into(),
            false,
            CancellationToken::new(),
            Arc::new(CollectingSink::default()),
        )
        .unwrap();
        assert_eq!(summary.status, "partially_succeeded");
        assert!(backend_project.join("target/app.jar").is_file());
        assert!(summary.archive_path.unwrap().join("app.jar").is_file());
    }
}
