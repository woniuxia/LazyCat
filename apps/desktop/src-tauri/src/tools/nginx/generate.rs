use serde_json::{json, Value};

use super::lint;
use super::model::{NginxModel, NginxRoute, UpstreamGroup};

const HTTP_CONTEXT_NOTE: &str = "# 以下 upstream / log_format 需位于 http 上下文（conf.d/*.conf 默认满足）";

pub fn generate(payload: &Value) -> Result<Value, String> {
    let model: NginxModel = serde_json::from_value(payload.clone())
        .map_err(|error| format!("nginx 配置模型不合法: {error}"))?;
    model.validate()?;
    let config = render(&model);
    let issues = lint::collect(&config);
    Ok(json!({
        "config": config,
        "hints": hints(&model),
        "issues": issues,
    }))
}

fn render(model: &NginxModel) -> String {
    let mut sections: Vec<String> = Vec::new();
    let mut http_level: Vec<String> = Vec::new();

    for group in model.emitted_upstreams() {
        http_level.push(render_upstream(group));
    }
    if model.access_log.enabled && model.access_log.format.trim().eq_ignore_ascii_case("json") {
        http_level.push(json_log_format());
    }

    if !http_level.is_empty() {
        sections.push(HTTP_CONTEXT_NOTE.to_string());
        sections.extend(http_level);
    }
    sections.push(render_server(model));

    let mut config = sections.join("\n\n");
    config.push('\n');
    config
}

fn render_upstream(group: &UpstreamGroup) -> String {
    let mut lines = vec![format!("upstream {} {{", group.name.trim())];
    if let Some(directive) = group.method_directive() {
        lines.push(format!("  {directive}"));
    }
    for server in &group.servers {
        lines.push(format!(
            "  server {} weight={};",
            server.address.trim(),
            server.weight
        ));
    }
    if group.keepalive > 0 {
        lines.push(format!("  keepalive {};", group.keepalive));
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn json_log_format() -> String {
    "log_format json escape=json '{\"time\":\"$time_iso8601\",\"remote_addr\":\"$remote_addr\",\"method\":\"$request_method\",\"uri\":\"$request_uri\",\"status\":$status,\"request_time\":$request_time,\"upstream\":\"$upstream_addr\"}';".to_string()
}

fn render_server(model: &NginxModel) -> String {
    let mut sections: Vec<String> = Vec::new();
    sections.push(format!(
        "  listen {};\n  server_name {};",
        model.listen,
        model.server_name.trim()
    ));

    let mut base: Vec<String> = Vec::new();
    if model.static_enabled() {
        base.push(format!("  root {};", model.root.trim()));
        base.push(format!("  index {};", model.index.trim()));
    }
    base.push(format!(
        "  client_max_body_size {};",
        model.client_max_body_size.trim()
    ));
    sections.push(base.join("\n"));

    if model.static_enabled() {
        sections.push(render_root_location(model));
    }
    for route in model.emitted_routes() {
        let uses_group = model
            .upstreams
            .iter()
            .any(|group| group.name.trim() == route.upstream.trim());
        sections.push(render_route(route, uses_group));
    }
    if model.static_enabled() && model.static_cache {
        sections.push(render_static_cache_location());
    }
    if model.gzip {
        sections.push(render_gzip());
    }
    sections.push(render_logs(model));

    format!("server {{\n{}\n}}", sections.join("\n\n"))
}

fn render_root_location(model: &NginxModel) -> String {
    let try_files = if model.spa_fallback {
        "$uri $uri/ /index.html"
    } else {
        "$uri $uri/ =404"
    };
    format!("  location / {{\n    try_files {try_files};\n  }}")
}

fn render_route(route: &NginxRoute, uses_group: bool) -> String {
    let prefix = route.normalized_prefix();
    let mut lines = vec![format!("  location {prefix} {{")];
    if route.strip_prefix && prefix != "/" {
        lines.push(format!("    rewrite ^{}(.*)$ /$1 break;", prefix));
    }
    lines.push(format!("    proxy_pass {};", route.upstream.trim()));
    lines.push("    proxy_http_version 1.1;".to_string());
    lines.push("    proxy_set_header Host $host;".to_string());
    lines.push("    proxy_set_header X-Real-IP $remote_addr;".to_string());
    lines.push("    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;".to_string());
    lines.push("    proxy_set_header X-Forwarded-Proto $scheme;".to_string());
    lines.push("    proxy_set_header X-Forwarded-Port $server_port;".to_string());
    if uses_group {
        lines.push("    proxy_set_header Connection \"\";".to_string());
    }
    lines.push("    proxy_connect_timeout 5s;".to_string());
    lines.push(format!("    proxy_read_timeout {}s;", route.timeout_seconds));
    lines.push(format!("    proxy_send_timeout {}s;", route.timeout_seconds));
    if !route.body_buffering {
        lines.push("    proxy_request_buffering off;".to_string());
    }
    if route.cors {
        lines.extend(render_cors(route.cors_origins.trim()));
    }
    lines.push("  }".to_string());
    lines.join("\n")
}

fn render_cors(origins: &str) -> Vec<String> {
    let methods = "GET, POST, PUT, PATCH, DELETE, OPTIONS";
    let headers = "Authorization, Content-Type";
    let mut lines = vec!["    if ($request_method = OPTIONS) {".to_string()];
    lines.push(format!(
        "      add_header Access-Control-Allow-Origin \"{origins}\" always;"
    ));
    lines.push(format!(
        "      add_header Access-Control-Allow-Methods \"{methods}\" always;"
    ));
    lines.push(format!(
        "      add_header Access-Control-Allow-Headers \"{headers}\" always;"
    ));
    lines.push("      add_header Access-Control-Max-Age 86400 always;".to_string());
    lines.push("      return 204;".to_string());
    lines.push("    }".to_string());
    lines.push(format!(
        "    add_header Access-Control-Allow-Origin \"{origins}\" always;"
    ));
    lines.push(format!(
        "    add_header Access-Control-Allow-Methods \"{methods}\" always;"
    ));
    lines.push(format!(
        "    add_header Access-Control-Allow-Headers \"{headers}\" always;"
    ));
    lines
}

fn render_static_cache_location() -> String {
    [
        "  location ~* ^/(?:assets|static|fonts|img)/.*\\.(?:css|js|mjs|json|png|jpe?g|gif|svg|webp|avif|ico|woff2?|ttf|otf|wasm)$ {",
        "    add_header Cache-Control \"public, max-age=2592000, immutable\";",
        "  }",
    ]
    .join("\n")
}

fn render_gzip() -> String {
    [
        "  gzip on;",
        "  gzip_min_length 1k;",
        "  gzip_comp_level 5;",
        "  gzip_vary on;",
        "  gzip_types text/plain text/css text/javascript application/javascript application/json application/xml application/xml+rss image/svg+xml application/wasm font/woff font/woff2;",
    ]
    .join("\n")
}

fn render_logs(model: &NginxModel) -> String {
    let mut lines: Vec<String> = Vec::new();
    if model.access_log.enabled {
        lines.push(format!(
            "  access_log {} {};",
            model.access_log.path.trim(),
            model.access_log.format.trim()
        ));
    } else {
        lines.push("  access_log off;".to_string());
    }
    if model.error_log.enabled {
        lines.push(format!(
            "  error_log {} {};",
            model.error_log.path.trim(),
            model.error_log.level.trim()
        ));
    }
    lines.join("\n")
}

fn hints(model: &NginxModel) -> Vec<String> {
    let mut hints = vec!["预览只做本地结构校验，部署前请在目标机执行 nginx -t。".to_string()];
    let routes = model.emitted_routes();

    if routes.iter().any(|route| is_local_upstream(&route.upstream)) {
        hints.push(
            "上游使用 127.0.0.1 或 localhost 时指 nginx 所在机器，后端在其他机器请改成可达地址。"
                .to_string(),
        );
    }
    if !model.emitted_upstreams().is_empty() {
        hints.push(
            "上游组启用了长连接，路由已自动带上 proxy_set_header Connection \"\"。".to_string(),
        );
    }
    if routes.iter().any(|route| route.cors) {
        hints.push(
            "CORS 允许来源为 * 时不要同时携带凭证；本工具不生成 Access-Control-Allow-Credentials。"
                .to_string(),
        );
    }
    if model.static_enabled() && model.static_cache {
        hints.push(
            "静态缓存假设文件名带内容哈希；未带版本的资源请缩短缓存时间。".to_string(),
        );
    }
    if model.proxy_type.emits_routes() {
        let hidden_routes = model.routes.len().saturating_sub(routes.len());
        if hidden_routes > 0 {
            hints.push(format!(
                "当前类型只生成前 {} 条路由，另有 {} 条路由未参与生成。",
                routes.len(),
                hidden_routes
            ));
        }
    }
    if !model.proxy_type.has_static_block() && !model.root.trim().is_empty() {
        hints.push("当前类型不生成静态目录配置，已填写的静态根目录不会参与生成。".to_string());
    }
    if !model.proxy_type.emits_upstreams() && !model.upstreams.is_empty() {
        hints.push("当前类型不生成上游组，已填写的上游组不会参与生成。".to_string());
    }
    hints
}

fn is_local_upstream(upstream: &str) -> bool {
    let value = upstream.trim();
    let authority = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
        .unwrap_or(value);
    let host = authority.split('/').next().unwrap_or(authority);
    let host = host.rsplit_once(':').map(|(host, _)| host).unwrap_or(host);
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn pure_proxy_omits_static_block() {
        let payload = json!({
            "type": "pure_proxy",
            "serverName": "api.example.com",
            "listen": 80,
            "root": "/var/www/ignored",
            "routes": [
                { "prefix": "/", "upstream": "http://10.0.0.8:9000" }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("server_name api.example.com;"));
        assert!(config.contains("location / {"));
        assert!(config.contains("proxy_pass http://10.0.0.8:9000;"));
        assert!(!config.contains("root "));
        assert!(!config.contains("try_files"));
        assert!(!config.contains("upstream "));
    }

    #[test]
    fn static_api_uses_first_route_only() {
        let payload = json!({
            "type": "static_api",
            "serverName": "example.com",
            "root": "/var/www/app/dist",
            "routes": [
                { "prefix": "api", "upstream": "http://127.0.0.1:8080" },
                { "prefix": "/files/", "upstream": "http://127.0.0.1:8081" }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("root /var/www/app/dist;"));
        assert!(config.contains("location /api/ {"));
        assert!(config.contains("try_files $uri $uri/ /index.html;"));
        assert!(!config.contains("location /files/ {"));
        let hints = out["hints"].as_array().cloned().unwrap_or_default();
        assert!(hints
            .iter()
            .any(|hint| hint.as_str().unwrap_or_default().contains("未参与生成")));
    }

    #[test]
    fn multi_route_emits_upstream_group_with_keepalive() {
        let payload = json!({
            "type": "multi_route",
            "serverName": "app.example.com",
            "root": "/var/www/app/dist",
            "routes": [
                { "prefix": "/api/", "upstream": "backend" },
                { "prefix": "/files/", "upstream": "http://127.0.0.1:8081" }
            ],
            "upstreams": [
                {
                    "name": "backend",
                    "method": "least_conn",
                    "keepalive": 32,
                    "servers": [
                        { "address": "127.0.0.1:8080", "weight": 1 },
                        { "address": "127.0.0.1:8082", "weight": 2 }
                    ]
                }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.starts_with("# 以下 upstream"));
        assert!(config.contains("upstream backend {"));
        assert!(config.contains("  least_conn;"));
        assert!(config.contains("  keepalive 32;"));
        assert!(config.contains("  server 127.0.0.1:8082 weight=2;"));
        assert!(config.contains("proxy_set_header Connection \"\";"));
    }

    #[test]
    fn load_balance_emits_all_nodes() {
        let payload = json!({
            "type": "load_balance",
            "serverName": "lb.example.com",
            "routes": [{ "prefix": "/", "upstream": "backend" }],
            "upstreams": [
                {
                    "name": "backend",
                    "method": "round_robin",
                    "keepalive": 16,
                    "servers": [
                        { "address": "127.0.0.1:8080" },
                        { "address": "127.0.0.1:8081" }
                    ]
                }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("upstream backend {"));
        assert!(config.contains("  server 127.0.0.1:8080 weight=1;"));
        assert!(config.contains("  keepalive 16;"));
        assert!(!config.contains("least_conn"));
    }

    #[test]
    fn static_only_emits_no_proxy() {
        let payload = json!({
            "type": "static_only",
            "serverName": "www.example.com",
            "root": "/var/www/site"
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("root /var/www/site;"));
        assert!(!config.contains("proxy_pass"));
        assert!(!config.contains("upstream "));
    }

    #[test]
    fn cors_emits_preflight_and_headers() {
        let payload = json!({
            "type": "pure_proxy",
            "serverName": "api.example.com",
            "routes": [
                { "prefix": "/api/", "upstream": "http://127.0.0.1:8080", "cors": true, "corsOrigins": "https://app.example.com" }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("if ($request_method = OPTIONS) {"));
        assert!(config.contains("return 204;"));
        assert!(config.contains("Access-Control-Allow-Origin \"https://app.example.com\""));
        assert!(!config.contains("Access-Control-Allow-Credentials"));
    }

    #[test]
    fn strip_prefix_and_buffering_off_are_rendered() {
        let payload = json!({
            "type": "pure_proxy",
            "serverName": "api.example.com",
            "routes": [
                {
                    "prefix": "/app/",
                    "upstream": "http://127.0.0.1:8080",
                    "stripPrefix": true,
                    "bodyBuffering": false,
                    "timeoutSeconds": 120
                }
            ]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("rewrite ^/app/(.*)$ /$1 break;"));
        assert!(config.contains("proxy_read_timeout 120s;"));
        assert!(config.contains("proxy_send_timeout 120s;"));
        assert!(config.contains("proxy_request_buffering off;"));
    }

    #[test]
    fn static_cache_and_gzip_extend_types() {
        let payload = json!({
            "type": "static_api",
            "serverName": "example.com",
            "root": "/var/www/app/dist",
            "staticCache": true,
            "routes": [{ "prefix": "/api/", "upstream": "http://127.0.0.1:8080" }]
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("Cache-Control \"public, max-age=2592000, immutable\""));
        assert!(config.contains("location ~* ^/(?:assets|static|fonts|img)/"));
        assert!(!config.contains("expires "));
        assert!(config.contains("image/svg+xml"));
        assert!(config.contains("application/wasm"));
    }

    #[test]
    fn json_access_log_defines_log_format() {
        let payload = json!({
            "type": "static_only",
            "serverName": "example.com",
            "root": "/var/www/site",
            "accessLog": { "enabled": true, "format": "json", "path": "/var/log/nginx/access.log" }
        });
        let out = super::super::execute("generate", &payload).expect("generate");
        let config = out["config"].as_str().unwrap_or_default();
        assert!(config.contains("log_format json escape=json"));
        assert!(config.contains("access_log /var/log/nginx/access.log json;"));
        assert!(config.starts_with("# 以下 upstream / log_format"));
    }

    #[test]
    fn generated_presets_have_no_lint_errors() {
        let presets = [
            json!({
                "type": "pure_proxy",
                "serverName": "api.example.com",
                "routes": [{ "prefix": "/", "upstream": "http://127.0.0.1:8080" }]
            }),
            json!({
                "type": "static_api",
                "serverName": "example.com",
                "root": "/var/www/app/dist",
                "routes": [{ "prefix": "/api/", "upstream": "http://127.0.0.1:8080" }]
            }),
            json!({
                "type": "multi_route",
                "serverName": "app.example.com",
                "root": "/var/www/app/dist",
                "routes": [
                    { "prefix": "/api/", "upstream": "backend" },
                    { "prefix": "/files/", "upstream": "http://127.0.0.1:8081" }
                ],
                "upstreams": [{
                    "name": "backend",
                    "servers": [{ "address": "127.0.0.1:8080" }]
                }]
            }),
            json!({
                "type": "load_balance",
                "serverName": "lb.example.com",
                "routes": [{ "prefix": "/", "upstream": "backend" }],
                "upstreams": [{
                    "name": "backend",
                    "servers": [{ "address": "127.0.0.1:8080" }]
                }]
            }),
            json!({
                "type": "static_only",
                "serverName": "www.example.com",
                "root": "/var/www/site"
            }),
        ];
        for preset in presets {
            let out = super::super::execute("generate", &preset).expect("generate");
            let issues = out["issues"].as_array().cloned().unwrap_or_default();
            let errors: Vec<_> = issues
                .iter()
                .filter(|issue| issue["level"] == "error")
                .collect();
            assert!(errors.is_empty(), "unexpected lint errors: {errors:?}");
        }
    }

    #[test]
    fn missing_root_for_static_type_fails_explicitly() {
        let payload = json!({
            "type": "static_api",
            "serverName": "example.com",
            "routes": [{ "prefix": "/api/", "upstream": "http://127.0.0.1:8080" }]
        });
        let error = super::super::execute("generate", &payload).expect_err("must fail");
        assert!(error.contains("静态根目录"));
    }

    #[test]
    fn undefined_upstream_group_fails_explicitly() {
        let payload = json!({
            "type": "multi_route",
            "serverName": "example.com",
            "routes": [{ "prefix": "/api/", "upstream": "missing" }],
            "upstreams": []
        });
        let error = super::super::execute("generate", &payload).expect_err("must fail");
        assert!(error.contains("未定义的上游组"));
    }

    #[test]
    fn zero_port_fails_explicitly() {
        let payload = json!({
            "type": "pure_proxy",
            "serverName": "example.com",
            "listen": 0,
            "routes": [{ "prefix": "/", "upstream": "http://127.0.0.1:8080" }]
        });
        let error = super::super::execute("generate", &payload).expect_err("must fail");
        assert!(error.contains("listen"));
    }

    #[test]
    fn unknown_payload_key_fails_explicitly() {
        let payload = json!({
            "type": "pure_proxy",
            "serverName": "example.com",
            "enableHttps": true,
            "routes": [{ "prefix": "/", "upstream": "http://127.0.0.1:8080" }]
        });
        let error = super::super::execute("generate", &payload).expect_err("must fail");
        assert!(error.contains("模型不合法"));
    }
}
