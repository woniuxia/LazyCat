// 本文件被 src-tauri 契约对账测试解析。
// CHANNEL_MAP 的键、domain 和 action 使用稳定字符串格式；对象可按格式化工具换行。
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AccessPathDiagnosisCancelResponse,
  AccessPathDiagnosisRunSnapshot,
  AccessPathDiagnosisSnapshotEvent,
  AccessPathDiagnosisStartRequest,
  AccessPathDiagnosisStartResponse,
} from "../types/access-path-diagnostics";
import { APP_EVENTS } from "./events";

export const ACCESS_PATH_DIAGNOSIS_SNAPSHOT_EVENT = APP_EVENTS.ACCESS_PATH_DIAGNOSIS_SNAPSHOT;

export interface ToolRequest {
  request_id: string;
  domain: string;
  action: string;
  payload: Record<string, unknown>;
}

export interface ToolResponse {
  request_id: string;
  ok: boolean;
  data?: unknown;
  error?: { code: string; message: string; details?: unknown };
  meta?: { duration_ms: number; warnings?: string[] };
}

export interface ReferenceCardShowResult {
  outcome: "created" | "focused";
  windowLabel: string;
}

export async function registerHotkey(shortcut: string): Promise<void> {
  await invoke("register_hotkey", { shortcut });
}

export async function unregisterHotkey(): Promise<void> {
  await invoke("unregister_hotkey");
}

export async function registerNamedHotkey(name: string, shortcut: string): Promise<void> {
  await invoke("register_named_hotkey", { name, shortcut });
}

export async function unregisterNamedHotkey(name: string): Promise<void> {
  await invoke("unregister_named_hotkey", { name });
}

export async function pauseAllShortcuts(): Promise<void> {
  await invoke("pause_all_shortcuts");
}

export async function resumeAllShortcuts(): Promise<void> {
  await invoke("resume_all_shortcuts");
}

export async function suppressClipboardCapture(content: string): Promise<void> {
  await invoke("suppress_clipboard_capture", { content });
}

export async function showReferenceCard(text: string): Promise<ReferenceCardShowResult> {
  return invoke<ReferenceCardShowResult>("reference_card_show", { text });
}

export async function referenceCardReady(): Promise<void> {
  await invoke("reference_card_ready");
}

export async function diagnosisStart(
  request: AccessPathDiagnosisStartRequest,
): Promise<AccessPathDiagnosisStartResponse> {
  return invoke<AccessPathDiagnosisStartResponse>("diagnosis_start", { request });
}

export async function diagnosisGet(runId: string): Promise<AccessPathDiagnosisRunSnapshot> {
  return invoke<AccessPathDiagnosisRunSnapshot>("diagnosis_get", { runId });
}

export async function diagnosisCancel(runId: string): Promise<AccessPathDiagnosisCancelResponse> {
  return invoke<AccessPathDiagnosisCancelResponse>("diagnosis_cancel", { runId });
}

export function onAccessPathDiagnosisSnapshot(
  handler: (event: AccessPathDiagnosisSnapshotEvent) => void,
): Promise<UnlistenFn> {
  return listen<AccessPathDiagnosisSnapshotEvent>(ACCESS_PATH_DIAGNOSIS_SNAPSHOT_EVENT, (event) => {
    handler(event.payload);
  });
}

const CHANNEL_MAP: Record<string, { domain: string; action: string }> = {
  "tool:encode:base64-encode": { domain: "encode", action: "base64_encode" },
  "tool:encode:base64-decode": { domain: "encode", action: "base64_decode" },
  "tool:encode:base64-url-encode": { domain: "encode", action: "base64_url_encode" },
  "tool:encode:base64-url-decode": { domain: "encode", action: "base64_url_decode" },
  "tool:encode:url-encode": { domain: "encode", action: "url_encode" },
  "tool:encode:url-decode": { domain: "encode", action: "url_decode" },
  "tool:encode:md5": { domain: "encode", action: "md5" },
  "tool:encode:sha1": { domain: "encode", action: "sha1" },
  "tool:encode:sha256": { domain: "encode", action: "sha256" },
  "tool:encode:sha512": { domain: "encode", action: "sha512" },
  "tool:encode:hmac-sha256": { domain: "encode", action: "hmac_sha256" },
  "tool:encode:qr": { domain: "encode", action: "qr_generate" },
  "tool:convert:json-to-xml": { domain: "convert", action: "json_to_xml" },
  "tool:convert:xml-to-json": { domain: "convert", action: "xml_to_json" },
  "tool:convert:json-to-yaml": { domain: "convert", action: "json_to_yaml" },
  "tool:convert:csv-to-json": { domain: "convert", action: "csv_to_json" },
  "tool:convert:csv-read-file": { domain: "convert", action: "csv_read_file" },
  "tool:convert:java-bean-to-json": { domain: "convert", action: "java_bean_to_json" },
  "tool:convert:json-to-js-object": { domain: "convert", action: "json_to_js_object" },
  "tool:convert:java-bean-to-js-object": { domain: "convert", action: "java_bean_to_js_object" },
  "tool:convert:config-convert": { domain: "convert", action: "config_convert" },
  "tool:convert:yaml-validate": { domain: "convert", action: "yaml_validate" },
  "tool:convert:yaml-format": { domain: "convert", action: "yaml_format" },
  "tool:convert:sql-to-entity": { domain: "convert", action: "sql_to_entity" },
  "tool:sql-entity:base-class-list": { domain: "sql_entity", action: "base_class_list" },
  "tool:sql-entity:base-class-create": { domain: "sql_entity", action: "base_class_create" },
  "tool:sql-entity:base-class-update": { domain: "sql_entity", action: "base_class_update" },
  "tool:sql-entity:base-class-delete": { domain: "sql_entity", action: "base_class_delete" },
  "tool:text:process": { domain: "text", action: "process" },
  "tool:text:presets": { domain: "text", action: "presets" },
  "tool:text:naming-convert": { domain: "text", action: "naming_convert" },
  "tool:time:timestamp-to-date": { domain: "time", action: "timestamp_to_date" },
  "tool:time:date-to-timestamp": { domain: "time", action: "date_to_timestamp" },
  "tool:time:date-diff": { domain: "time", action: "date_diff" },
  "tool:time:date-add": { domain: "time", action: "date_add" },
  "tool:gen:uuid": { domain: "gen", action: "uuid" },
  "tool:gen:uuid-simple": { domain: "gen", action: "uuid_simple" },
  "tool:gen:guid": { domain: "gen", action: "guid" },
  "tool:gen:snowflake": { domain: "gen", action: "snowflake" },
  "tool:gen:password": { domain: "gen", action: "password" },
  "tool:gen:password-strength": { domain: "gen", action: "password_strength" },
  "tool:regex:test": { domain: "regex", action: "test" },
  "tool:regex:generate": { domain: "regex", action: "generate" },
  "tool:regex:templates": { domain: "regex", action: "templates" },
  "tool:regex:replace": { domain: "regex", action: "replace" },
  "tool:cron:generate": { domain: "cron", action: "generate" },
  "tool:cron:preview": { domain: "cron", action: "preview" },
  "tool:cron:preview-v2": { domain: "cron", action: "preview_v2" },
  "tool:cron:parse": { domain: "cron", action: "parse" },
  "tool:cron:normalize": { domain: "cron", action: "normalize" },
  "tool:cron:describe": { domain: "cron", action: "describe" },
  "tool:crypto:rsa-encrypt": { domain: "crypto", action: "rsa_encrypt" },
  "tool:crypto:rsa-decrypt": { domain: "crypto", action: "rsa_decrypt" },
  "tool:crypto:aes-encrypt": { domain: "crypto", action: "aes_encrypt" },
  "tool:crypto:aes-decrypt": { domain: "crypto", action: "aes_decrypt" },
  "tool:crypto:des-encrypt": { domain: "crypto", action: "des_encrypt" },
  "tool:crypto:des-decrypt": { domain: "crypto", action: "des_decrypt" },
  "tool:crypto:bcrypt-hash": { domain: "crypto", action: "bcrypt_hash" },
  "tool:crypto:bcrypt-verify": { domain: "crypto", action: "bcrypt_verify" },
  "tool:format:json": { domain: "format", action: "json" },
  "tool:format:xml": { domain: "format", action: "xml" },
  "tool:format:html": { domain: "format", action: "html" },
  "tool:format:java": { domain: "format", action: "java" },
  "tool:format:sql": { domain: "format", action: "sql" },
  "tool:network:tcp-test": { domain: "network", action: "tcp_test" },
  "tool:network:udp-test": { domain: "network", action: "udp_test" },
  "tool:network:ping-test": { domain: "network", action: "ping_test" },
  "tool:network:http-test": { domain: "network", action: "http_test" },
  "tool:network:http-status-list": { domain: "network", action: "http_status_list" },
  "tool:network:http-status-lookup": { domain: "network", action: "http_status_lookup" },
  "tool:network:chmod-calc": { domain: "network", action: "chmod_calc" },
  "tool:request-forward:list": { domain: "request_forward", action: "list" },
  "tool:request-forward:preflight": { domain: "request_forward", action: "preflight" },
  "tool:request-forward:bundle-export": { domain: "request_forward", action: "bundle_export" },
  "tool:request-forward:bundle-import": { domain: "request_forward", action: "bundle_import" },
  "tool:request-forward:get": { domain: "request_forward", action: "get" },
  "tool:request-forward:create": { domain: "request_forward", action: "create" },
  "tool:request-forward:update": { domain: "request_forward", action: "update" },
  "tool:request-forward:delete": { domain: "request_forward", action: "delete" },
  "tool:request-forward:start": { domain: "request_forward", action: "start" },
  "tool:request-forward:stop": { domain: "request_forward", action: "stop" },
  "tool:request-forward:start-all": { domain: "request_forward", action: "start_all" },
  "tool:request-forward:stop-all": { domain: "request_forward", action: "stop_all" },
  "tool:request-forward:auto-start-update": {
    domain: "request_forward",
    action: "auto_start_update",
  },
  "tool:request-forward:status": { domain: "request_forward", action: "status" },
  "tool:request-forward:log-capture-update": {
    domain: "request_forward",
    action: "log_capture_update",
  },
  "tool:request-forward:log-list": { domain: "request_forward", action: "log_list" },
  "tool:request-forward:log-clear": { domain: "request_forward", action: "log_clear" },
  "tool:request-forward:stats-get": { domain: "request_forward", action: "stats_get" },
  "tool:request-forward:stats-reset": { domain: "request_forward", action: "stats_reset" },
  "tool:api-mock:project-list": { domain: "api_mock", action: "project_list" },
  "tool:api-mock:project-create": { domain: "api_mock", action: "project_create" },
  "tool:api-mock:project-update": { domain: "api_mock", action: "project_update" },
  "tool:api-mock:project-delete": { domain: "api_mock", action: "project_delete" },
  "tool:api-mock:project-reorder": { domain: "api_mock", action: "project_reorder" },
  "tool:release-package:project-list": { domain: "release_package", action: "project_list" },
  "tool:release-package:project-record-open": {
    domain: "release_package",
    action: "project_record_open",
  },
  "tool:release-package:project-create": { domain: "release_package", action: "project_create" },
  "tool:release-package:project-update": { domain: "release_package", action: "project_update" },
  "tool:release-package:project-delete-scope": {
    domain: "release_package",
    action: "project_delete_scope",
  },
  "tool:release-package:project-delete": { domain: "release_package", action: "project_delete" },
  "tool:release-package:prepare": { domain: "release_package", action: "prepare" },
  "tool:release-package:branch-check": { domain: "release_package", action: "branch_check" },
  "tool:release-package:target-check": { domain: "release_package", action: "target_check" },
  "tool:release-package:remote-probe": { domain: "release_package", action: "remote_probe" },
  "tool:release-package:host-trust": { domain: "release_package", action: "host_trust" },
  "tool:release-package:remote-preflight": {
    domain: "release_package",
    action: "remote_preflight",
  },
  "tool:release-package:remote-discard": { domain: "release_package", action: "remote_discard" },
  "tool:release-package:start": { domain: "release_package", action: "start" },
  "tool:release-package:upload-retry": { domain: "release_package", action: "upload_retry" },
  "tool:release-package:command-retry-prepare": {
    domain: "release_package",
    action: "command_retry_prepare",
  },
  "tool:release-package:command-retry-preflight": {
    domain: "release_package",
    action: "command_retry_preflight",
  },
  "tool:release-package:command-retry-start": {
    domain: "release_package",
    action: "command_retry_start",
  },
  "tool:release-package:cancel": { domain: "release_package", action: "cancel" },
  "tool:release-package:log-view-preflight": {
    domain: "release_package",
    action: "log_view_preflight",
  },
  "tool:release-package:log-view-start": {
    domain: "release_package",
    action: "log_view_start",
  },
  "tool:release-package:log-view-cancel": {
    domain: "release_package",
    action: "log_view_cancel",
  },
  "tool:release-package:log-view-touch": {
    domain: "release_package",
    action: "log_view_touch",
  },
  "tool:release-package:log-view-buffer": {
    domain: "release_package",
    action: "log_view_buffer",
  },
  "tool:action-center:definition-list": { domain: "action_center", action: "definition_list" },
  "tool:action-center:target-list": { domain: "action_center", action: "target_list" },
  "tool:action-center:binding-get": { domain: "action_center", action: "binding_get" },
  "tool:action-center:dispatch": { domain: "action_center", action: "dispatch" },
  "tool:action-center:dispatch-cancel": { domain: "action_center", action: "dispatch_cancel" },
  "tool:action-center:dispatch-latest": { domain: "action_center", action: "dispatch_latest" },
  "tool:action-center:combination-definition-list": {
    domain: "action_center",
    action: "combination_definition_list",
  },
  "tool:action-center:combination-target-list": {
    domain: "action_center",
    action: "combination_target_list",
  },
  "tool:action-center:combination-list": { domain: "action_center", action: "combination_list" },
  "tool:action-center:combination-get": { domain: "action_center", action: "combination_get" },
  "tool:action-center:combination-save": { domain: "action_center", action: "combination_save" },
  "tool:action-center:combination-delete": {
    domain: "action_center",
    action: "combination_delete",
  },
  "tool:action-center:combination-run": { domain: "action_center", action: "combination_run" },
  "tool:action-center:combination-run-get": {
    domain: "action_center",
    action: "combination_run_get",
  },
  "tool:action-center:combination-run-list": {
    domain: "action_center",
    action: "combination_run_list",
  },
  "tool:api-mock:route-list": { domain: "api_mock", action: "route_list" },
  "tool:api-mock:route-get": { domain: "api_mock", action: "route_get" },
  "tool:api-mock:route-save": { domain: "api_mock", action: "route_save" },
  "tool:api-mock:route-toggle": { domain: "api_mock", action: "route_toggle" },
  "tool:api-mock:route-delete": { domain: "api_mock", action: "route_delete" },
  "tool:api-mock:route-reorder": { domain: "api_mock", action: "route_reorder" },
  "tool:api-mock:file-import": { domain: "api_mock", action: "file_import" },
  "tool:api-mock:service-start": { domain: "api_mock", action: "service_start" },
  "tool:api-mock:service-stop": { domain: "api_mock", action: "service_stop" },
  "tool:api-mock:service-status": { domain: "api_mock", action: "service_status" },
  "tool:api-mock:request-logs": { domain: "api_mock", action: "request_logs" },
  "tool:api-mock:request-logs-clear": { domain: "api_mock", action: "request_logs_clear" },
  "tool:dns:resolve": { domain: "dns", action: "resolve" },
  "tool:dns:system-dns": { domain: "dns", action: "system_dns" },
  "tool:dns:compare": { domain: "dns", action: "compare" },
  "tool:env:detect": { domain: "env", action: "detect" },
  "tool:port:usage": { domain: "port", action: "usage" },
  "tool:port:process-detail": { domain: "port", action: "process_detail" },
  "tool:port:kill": { domain: "port", action: "kill" },
  "tool:file-lock:inspect": { domain: "file_lock", action: "inspect" },
  "tool:file:split": { domain: "file", action: "split" },
  "tool:file:merge": { domain: "file", action: "merge" },
  "tool:file:read-text": { domain: "file", action: "read_text" },
  "tool:file:write-text": { domain: "file", action: "write_text" },
  "tool:image:convert": { domain: "image", action: "convert" },
  "tool:image:compress": { domain: "image", action: "compress" },
  "tool:image:info": { domain: "image", action: "info" },
  "tool:hosts:save": { domain: "hosts", action: "save" },
  "tool:hosts:list": { domain: "hosts", action: "list" },
  "tool:hosts:delete": { domain: "hosts", action: "delete" },
  "tool:hosts:activate": { domain: "hosts", action: "activate" },
  "tool:hosts:reorder": { domain: "hosts", action: "reorder" },
  "tool:hosts:read-system": { domain: "hosts", action: "read_system" },
  "tool:hosts:admin-check": { domain: "hosts", action: "admin_check" },
  "tool:hosts:backup-list": { domain: "hosts", action: "backup_list" },
  "tool:hosts:backup-restore": { domain: "hosts", action: "backup_restore" },
  "tool:hosts:backup-delete": { domain: "hosts", action: "backup_delete" },
  "tool:manuals:list": { domain: "manuals", action: "list" },
  "tool:settings:get": { domain: "settings", action: "get" },
  "tool:settings:set": { domain: "settings", action: "set" },
  "tool:settings:get-all": { domain: "settings", action: "get_all" },
  "tool:settings:export": { domain: "settings", action: "export" },
  "tool:settings:import": { domain: "settings", action: "import" },
  "tool:settings:export-to-file": { domain: "settings", action: "export_to_file" },
  "tool:settings:import-from-file": { domain: "settings", action: "import_from_file" },
  "tool:settings:get-data-dir": { domain: "settings", action: "get_data_dir" },
  "tool:settings:set-data-dir": { domain: "settings", action: "set_data_dir" },
  "tool:settings:reset-data-dir": { domain: "settings", action: "reset_data_dir" },
  "tool:settings:enable-autostart": { domain: "settings", action: "enable_autostart" },
  "tool:settings:disable-autostart": { domain: "settings", action: "disable_autostart" },
  "tool:settings:is-autostart-enabled": { domain: "settings", action: "is_autostart_enabled" },
  "tool:pomodoro:get-state": { domain: "pomodoro", action: "get_state" },
  "tool:pomodoro:set-enabled": { domain: "pomodoro", action: "set_enabled" },
  "tool:pomodoro:start-today": { domain: "pomodoro", action: "start_today" },
  "tool:pomodoro:skip-today": { domain: "pomodoro", action: "skip_today" },
  "tool:pomodoro:stop-today": { domain: "pomodoro", action: "stop_today" },
  "tool:jwt:decode": { domain: "jwt", action: "decode" },
  "tool:data-dictionary:list": { domain: "data_dictionary", action: "list" },
  "tool:data-dictionary:get": { domain: "data_dictionary", action: "get" },
  "tool:data-dictionary:import-preview": { domain: "data_dictionary", action: "import_preview" },
  "tool:data-dictionary:create": { domain: "data_dictionary", action: "create" },
  "tool:data-dictionary:rename": { domain: "data_dictionary", action: "rename" },
  "tool:data-dictionary:replace-records": { domain: "data_dictionary", action: "replace_records" },
  "tool:data-dictionary:update-fields": { domain: "data_dictionary", action: "update_fields" },
  "tool:data-dictionary:reorder": { domain: "data_dictionary", action: "reorder" },
  "tool:data-dictionary:search": { domain: "data_dictionary", action: "search" },
  "tool:data-dictionary:popular-records": { domain: "data_dictionary", action: "popular_records" },
  "tool:data-dictionary:mark-record-used": {
    domain: "data_dictionary",
    action: "mark_record_used",
  },
  "tool:data-dictionary:record-detail": { domain: "data_dictionary", action: "record_detail" },
  "tool:data-dictionary:rebuild-indexes": { domain: "data_dictionary", action: "rebuild_indexes" },
  "tool:data-dictionary:delete": { domain: "data_dictionary", action: "delete" },
  "tool:hotkey:check": { domain: "hotkey", action: "check" },
  "tool:hotkey:scan": { domain: "hotkey", action: "scan" },
  "tool:hotkey:mappings": { domain: "hotkey", action: "mappings" },
  "tool:hotkey:detect-owner": { domain: "hotkey", action: "detect_owner" },
  "tool:schema:validate": { domain: "schema", action: "validate" },
  "tool:schema:generate-example": { domain: "schema", action: "generate_example" },
  "tool:mybatis:render": { domain: "mybatis", action: "render" },
  "tool:mybatis:lint": { domain: "mybatis", action: "lint" },
  "tool:mybatis:extract-params": { domain: "mybatis", action: "extract_params" },
  "tool:nginx:generate": { domain: "nginx", action: "generate" },
  "tool:nginx:lint": { domain: "nginx", action: "lint" },
  "tool:snippets:v2:list": { domain: "snippets", action: "v2_list" },
  "tool:snippets:v2:get": { domain: "snippets", action: "v2_get" },
  "tool:snippets:v2:create": { domain: "snippets", action: "v2_create" },
  "tool:snippets:v2:update": { domain: "snippets", action: "v2_update" },
  "tool:snippets:v2:delete": { domain: "snippets", action: "v2_delete" },
  "tool:snippets:v2:search": { domain: "snippets", action: "v2_search" },
  "tool:snippets:v2:mark-used": { domain: "snippets", action: "v2_mark_used" },
  "tool:snippets:v2:tag-stats": { domain: "snippets", action: "v2_tag_stats" },
  "tool:snippets:v2:folder-list": { domain: "snippets", action: "v2_folder_list" },
  "tool:snippets:v2:folder-create": { domain: "snippets", action: "v2_folder_create" },
  "tool:snippets:v2:folder-update": { domain: "snippets", action: "v2_folder_update" },
  "tool:snippets:v2:folder-delete": { domain: "snippets", action: "v2_folder_delete" },
  "tool:pdf:info": { domain: "pdf", action: "info" },
  "tool:pdf:split": { domain: "pdf", action: "split" },
  "tool:pdf:merge": { domain: "pdf", action: "merge" },
  "tool:vault:status": { domain: "vault", action: "status" },
  "tool:vault:setup": { domain: "vault", action: "setup" },
  "tool:vault:unlock": { domain: "vault", action: "unlock" },
  "tool:vault:touch": { domain: "vault", action: "touch" },
  "tool:vault:lock": { domain: "vault", action: "lock" },
  "tool:vault:change-password": { domain: "vault", action: "change_password" },
  "tool:vault:list": { domain: "vault", action: "list" },
  "tool:vault:meta-list": { domain: "vault", action: "meta_list" },
  "tool:vault:get": { domain: "vault", action: "get" },
  "tool:vault:reveal-one": { domain: "vault", action: "reveal_one" },
  "tool:vault:create": { domain: "vault", action: "create" },
  "tool:vault:update": { domain: "vault", action: "update" },
  "tool:vault:delete": { domain: "vault", action: "delete" },
  "tool:vault:open-url": { domain: "vault", action: "open_url" },
  "tool:vault:tag-stats": { domain: "vault", action: "tag_stats" },
  "tool:vault:rename-tag": { domain: "vault", action: "rename_tag" },
  "tool:vault:delete-tag": { domain: "vault", action: "delete_tag" },
  "tool:vault:record-usage": { domain: "vault", action: "record_usage" },
  "tool:launcher:scan": { domain: "launcher", action: "scan" },
  "tool:launcher:list": { domain: "launcher", action: "list" },
  "tool:launcher:spotlight-list": { domain: "launcher", action: "spotlight_list" },
  "tool:launcher:add": { domain: "launcher", action: "add" },
  "tool:launcher:add-manual": { domain: "launcher", action: "add_manual" },
  "tool:launcher:update": { domain: "launcher", action: "update" },
  "tool:launcher:remove": { domain: "launcher", action: "remove" },
  "tool:launcher:reorder": { domain: "launcher", action: "reorder" },
  "tool:launcher:launch": { domain: "launcher", action: "launch" },
  "tool:launcher:open-folder": { domain: "launcher", action: "open_folder" },
  "tool:launcher:list-groups": { domain: "launcher", action: "list_groups" },
  "tool:launcher:create-group": { domain: "launcher", action: "create_group" },
  "tool:launcher:rename-group": { domain: "launcher", action: "rename_group" },
  "tool:launcher:delete-group": { domain: "launcher", action: "delete_group" },
  "tool:browser-profiles:list": { domain: "browser_profiles", action: "list" },
  "tool:browser-profiles:save-alias": { domain: "browser_profiles", action: "save_alias" },
  "tool:browser-profiles:set-hidden": { domain: "browser_profiles", action: "set_hidden" },
  "tool:browser-profiles:set-edge-path": { domain: "browser_profiles", action: "set_edge_path" },
  "tool:browser-profiles:set-chrome-path": {
    domain: "browser_profiles",
    action: "set_chrome_path",
  },
  "tool:browser-profiles:launch": { domain: "browser_profiles", action: "launch" },
  "tool:todo:type-list": { domain: "todo", action: "type_list" },
  "tool:todo:type-upsert": { domain: "todo", action: "type_upsert" },
  "tool:todo:type-delete": { domain: "todo", action: "type_delete" },
  "tool:todo:assignee-list": { domain: "todo", action: "assignee_list" },
  "tool:todo:assignee-upsert": { domain: "todo", action: "assignee_upsert" },
  "tool:todo:assignee-delete": { domain: "todo", action: "assignee_delete" },
  "tool:todo:item-list": { domain: "todo", action: "item_list" },
  "tool:todo:spotlight-list": { domain: "todo", action: "spotlight_list" },
  "tool:todo:item-record-open": { domain: "todo", action: "item_record_open" },
  "tool:todo:item-create": { domain: "todo", action: "item_create" },
  "tool:todo:item-update": { domain: "todo", action: "item_update" },
  "tool:todo:item-upsert": { domain: "todo", action: "item_upsert" },
  "tool:todo:item-change-status": { domain: "todo", action: "item_change_status" },
  "tool:todo:item-snooze": { domain: "todo", action: "item_snooze" },
  "tool:todo:item-toggle-pin": { domain: "todo", action: "item_toggle_pin" },
  "tool:todo:item-toggle-active": { domain: "todo", action: "item_toggle_active" },
  "tool:todo:item-delete": { domain: "todo", action: "item_delete" },
  "tool:todo:reminder-list-unread": { domain: "todo", action: "reminder_list_unread" },
  "tool:todo:reminder-mark-read": { domain: "todo", action: "reminder_mark_read" },
  "tool:todo:open-link": { domain: "todo", action: "open_link" },
  "tool:follow-up:item-list": { domain: "follow_up", action: "item_list" },
  "tool:follow-up:item-get": { domain: "follow_up", action: "item_get" },
  "tool:follow-up:item-create": { domain: "follow_up", action: "item_create" },
  "tool:follow-up:item-update": { domain: "follow_up", action: "item_update" },
  "tool:follow-up:progress-add": { domain: "follow_up", action: "progress_add" },
  "tool:follow-up:continue": { domain: "follow_up", action: "continue_following" },
  "tool:follow-up:confirm-completed": { domain: "follow_up", action: "confirm_completed" },
  "tool:follow-up:confirm-canceled": { domain: "follow_up", action: "confirm_canceled" },
  "tool:follow-up:stop": { domain: "follow_up", action: "stop_following" },
  "tool:follow-up:reopen": { domain: "follow_up", action: "reopen" },
  "tool:follow-up:progress-update": { domain: "follow_up", action: "progress_update" },
  "tool:follow-up:progress-delete": { domain: "follow_up", action: "progress_delete" },
  "tool:follow-up:item-snooze": { domain: "follow_up", action: "item_snooze" },
  "tool:follow-up:item-delete": { domain: "follow_up", action: "item_delete" },
  "tool:usage:tool-summaries": { domain: "usage", action: "tool_summaries" },
  "tool:usage:summaries": { domain: "usage", action: "summaries" },
  "tool:usage:record-tool-open": { domain: "usage", action: "record_tool_open" },
  "tool:maven:locate": { domain: "maven", action: "locate" },
  "tool:maven:open-path": { domain: "maven", action: "open_path" },
  "tool:inbox:list": { domain: "inbox", action: "list" },
  "tool:inbox:get": { domain: "inbox", action: "get" },
  "tool:inbox:search": { domain: "inbox", action: "search" },
  "tool:inbox:promote": { domain: "inbox", action: "promote" },
  "tool:inbox:update-meta": { domain: "inbox", action: "update_meta" },
  "tool:inbox:archive": { domain: "inbox", action: "archive" },
  "tool:inbox:delete": { domain: "inbox", action: "delete" },
  "tool:inbox:cleanup": { domain: "inbox", action: "cleanup" },
  "tool:inbox:capture-status": { domain: "inbox", action: "capture_status" },
  "tool:inbox:capture-pause": { domain: "inbox", action: "capture_pause" },
  "tool:inbox:open-path": { domain: "inbox", action: "open_path" },
  "tool:inbox:copy-image": { domain: "inbox", action: "copy_image" },
  "tool:pm:project-list": { domain: "pm", action: "project_list" },
  "tool:pm:project-create": { domain: "pm", action: "project_create" },
  "tool:pm:project-update": { domain: "pm", action: "project_update" },
  "tool:pm:project-archive": { domain: "pm", action: "project_archive" },
  "tool:pm:project-restore": { domain: "pm", action: "project_restore" },
  "tool:pm:project-delete": { domain: "pm", action: "project_delete" },
  "tool:pm:item-counts": { domain: "pm", action: "item_counts" },
  "tool:pm:item-list": { domain: "pm", action: "item_list" },
  "tool:pm:spotlight-list": { domain: "pm", action: "spotlight_list" },
  "tool:pm:item-record-open": { domain: "pm", action: "item_record_open" },
  "tool:pm:item-create": { domain: "pm", action: "item_create" },
  "tool:pm:item-update": { domain: "pm", action: "item_update" },
  "tool:pm:item-change-status": { domain: "pm", action: "item_change_status" },
  "tool:pm:item-reorder": { domain: "pm", action: "item_reorder" },
  "tool:pm:item-toggle-pin": { domain: "pm", action: "item_toggle_pin" },
  "tool:pm:item-batch-update": { domain: "pm", action: "item_batch_update" },
  "tool:pm:item-delete": { domain: "pm", action: "item_delete" },
  "tool:pm:item-move-project": { domain: "pm", action: "item_move_project" },
  "tool:pm:tag-list": { domain: "pm", action: "tag_list" },
  "tool:pm:weekly-work": { domain: "pm", action: "weekly_work" },
  "tool:pm:siyuan-test": { domain: "pm", action: "siyuan_test" },
  "tool:pm:siyuan-directory": { domain: "pm", action: "siyuan_directory" },
  "tool:pm:siyuan-search-pages": { domain: "pm", action: "siyuan_search_pages" },
  "tool:pm:siyuan-create-page": { domain: "pm", action: "siyuan_create_page" },
  "tool:pm:siyuan-open-page": { domain: "pm", action: "siyuan_open_page" },
  "tool:pm:open-link": { domain: "pm", action: "open_link" },
  "tool:pm:siyuan-check-running": { domain: "pm", action: "siyuan_check_running" },
  "tool:pm:siyuan-launch": { domain: "pm", action: "siyuan_launch" },
  "tool:pm:item-todo-list": { domain: "pm", action: "item_todo_list" },
  "tool:pm:item-todo-link": { domain: "pm", action: "item_todo_link" },
  "tool:pm:item-todo-unlink": { domain: "pm", action: "item_todo_unlink" },
  "tool:pm:item-todo-create": { domain: "pm", action: "item_todo_create" },
  "tool:pm:item-todo-candidates": { domain: "pm", action: "item_todo_candidates" },
  "tool:pm:item-todo-candidates-by-project": {
    domain: "pm",
    action: "item_todo_candidates_by_project",
  },
  "tool:pm:item-today-list": { domain: "pm", action: "item_today_list" },
  "tool:pm:item-today-counts": { domain: "pm", action: "item_today_counts" },
  "tool:pm:item-calendar-range": { domain: "pm", action: "item_calendar_range" },
  "tool:pm:item-matrix-bucket": { domain: "pm", action: "item_matrix_bucket" },
  "tool:pm:item-import-preview": { domain: "pm", action: "item_import_preview" },
  "tool:pm:item-import": { domain: "pm", action: "item_import" },
  "tool:todo:pm-candidates": { domain: "todo", action: "pm_candidates" },
  "tool:todo:item-set-pm-link": { domain: "todo", action: "item_set_pm_link" },
  "tool:attachments:save": { domain: "attachments", action: "save" },
  "tool:attachments:save-from-path": { domain: "attachments", action: "save_from_path" },
  "tool:attachments:list": { domain: "attachments", action: "list" },
  "tool:attachments:remove": { domain: "attachments", action: "remove" },
  "tool:attachments:rebind": { domain: "attachments", action: "rebind" },
  "tool:attachments:cleanup-orphans": { domain: "attachments", action: "cleanup_orphans" },
  "tool:attachments:delete-by-owner": { domain: "attachments", action: "delete_by_owner" },
  "tool:system:get-paths": { domain: "system", action: "get_paths" },
  "tool:system:open-external": { domain: "system", action: "open_external" },
  "tool:system:read-clipboard-files": { domain: "system", action: "read_clipboard_files" },
  "tool:system:open-local-path": { domain: "system", action: "open_local_path" },
  "tool:system:reveal-in-folder": { domain: "system", action: "reveal_in_folder" },
  "tool:system:check-paths-exist": { domain: "system", action: "check_paths_exist" },
  "tool:system:local-ips": { domain: "system", action: "local_ips" },
  "tool:test-email-assistant:inspect-template": {
    domain: "test_email_assistant",
    action: "inspect_template",
  },
  "tool:test-email-assistant:restore-last-word-template": {
    domain: "test_email_assistant",
    action: "restore_last_word_template",
  },
  "tool:test-email-assistant:generate-document": {
    domain: "test_email_assistant",
    action: "generate_document",
  },
  "tool:test-email-assistant:list-email-templates": {
    domain: "test_email_assistant",
    action: "list_email_templates",
  },
  "tool:test-email-assistant:create-email-template": {
    domain: "test_email_assistant",
    action: "create_email_template",
  },
  "tool:test-email-assistant:update-email-template": {
    domain: "test_email_assistant",
    action: "update_email_template",
  },
  "tool:test-email-assistant:delete-email-template": {
    domain: "test_email_assistant",
    action: "delete_email_template",
  },
  "tool:widget:dashboard-data": { domain: "widget", action: "dashboard_data" },
  "tool:widget:apply": { domain: "widget", action: "apply" },
  "tool:widget:pause": { domain: "widget", action: "pause" },
  "tool:widget:resume": { domain: "widget", action: "resume" },
  "tool:widget:status": { domain: "widget", action: "status" },
  "tool:widget:enable": { domain: "widget", action: "enable" },
  "tool:widget:disable": { domain: "widget", action: "disable" },
  "tool:widget:get-config": { domain: "widget", action: "get_config" },
  "tool:widget:set-config": { domain: "widget", action: "set_config" },
  "tool:widget:set-privacy-mask": { domain: "widget", action: "set_privacy_mask" },
  "tool:widget:diagnostics": { domain: "widget", action: "diagnostics" },
  "tool:widget:reposition": { domain: "widget", action: "reposition" },
};

export async function invokeToolByChannel<TResponse = unknown>(
  channel: string,
  payload: Record<string, unknown>,
): Promise<TResponse> {
  const mapping = CHANNEL_MAP[channel];
  if (!mapping) {
    throw new Error(`Unsupported channel: ${channel}`);
  }

  const request: ToolRequest = {
    request_id: `${Date.now()}-${Math.random().toString(16).slice(2)}`,
    domain: mapping.domain,
    action: mapping.action,
    payload,
  };

  try {
    if (typeof invoke !== "function") {
      throw new Error("IPC bridge unavailable");
    }
    if (channel === "tool:request-forward:preflight") {
      return (await invoke<unknown>("request_forward_preflight", { payload })) as TResponse;
    }
    const response = await invoke<ToolResponse>("tool_execute", { request });
    if (!response.ok) {
      throw new Error(response.error?.message ?? "调用失败");
    }
    return response.data as TResponse;
  } catch (error) {
    const rawMessage =
      error instanceof Error
        ? error.message
        : error && typeof error === "object" && "message" in error
          ? (error as { message?: unknown }).message
          : "";
    const message = typeof rawMessage === "string" ? rawMessage : "";
    if (
      message.includes("unknown IPC") ||
      message.includes("failed to fetch") ||
      message.includes("IPC bridge unavailable") ||
      message.includes("reading 'invoke'")
    ) {
      throw new Error(
        "IPC bridge 未加载，请在 Tauri 环境运行。请使用 `pnpm dev` 或 `pnpm --filter @lazycat/desktop dev` 启动。",
        { cause: error },
      );
    }
    if (channel === "tool:request-forward:preflight" && message) {
      throw new Error(message, { cause: error });
    }
    throw error;
  }
}
