use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Issue {
    pub line: usize,
    pub level: &'static str,
    pub message: String,
}

impl Issue {
    fn error(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            level: "error",
            message: message.into(),
        }
    }

    fn warn(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            level: "warn",
            message: message.into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Other,
    Server,
    Location(usize),
    Upstream(usize),
}

struct Block {
    kind: BlockKind,
    depth: i32,
}

struct LocationInfo {
    prefix: String,
    line: usize,
    proxy_pass: Option<String>,
    has_forwarded_for: bool,
    has_forwarded_proto: bool,
    has_try_files: bool,
}

struct UpstreamInfo {
    name: String,
    line: usize,
    nodes: usize,
    referenced: bool,
}

/// 逐行扫描配置文本并返回结构级问题；不解析完整语法，也不执行 nginx。
pub fn collect(config: &str) -> Vec<Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    let mut depth: i32 = 0;
    let mut stack: Vec<Block> = Vec::new();
    let mut locations: Vec<LocationInfo> = Vec::new();
    let mut upstreams: Vec<UpstreamInfo> = Vec::new();
    let mut listen_ports: Vec<u16> = Vec::new();
    let mut has_server_block = false;
    let mut has_static_root = false;
    let mut has_log_format_json = false;
    let mut access_log_json_line: Option<usize> = None;

    for (index, raw_line) in config.lines().enumerate() {
        let line_no = index + 1;
        let code = strip_comment(raw_line);
        let line = code.trim();
        if line.is_empty() {
            continue;
        }

        let current = stack.last().map(|block| block.kind);
        if line.ends_with(';') {
            if let Some(BlockKind::Upstream(upstream_index)) = current {
                if line.starts_with("server ") {
                    upstreams[upstream_index].nodes += 1;
                    validate_node(line, line_no, &mut issues);
                }
            }
            if let Some(BlockKind::Location(location_index)) = current {
                if line.starts_with("proxy_pass ") {
                    locations[location_index].proxy_pass =
                        Some(token_after(line, "proxy_pass").to_string());
                } else if line.starts_with("proxy_set_header ") {
                    let rest = token_after(line, "proxy_set_header");
                    let name = rest
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if name == "x-forwarded-for" {
                        locations[location_index].has_forwarded_for = true;
                    } else if name == "x-forwarded-proto" {
                        locations[location_index].has_forwarded_proto = true;
                    }
                } else if line.starts_with("try_files ") {
                    locations[location_index].has_try_files = true;
                }
            }
            if line.starts_with("root ") {
                has_static_root = true;
            }
            if line.starts_with("listen ") {
                if let Some(port) = token_after(line, "listen")
                    .split_whitespace()
                    .next()
                    .and_then(|port| port.parse::<u16>().ok())
                {
                    listen_ports.push(port);
                }
            }
            if line.starts_with("log_format ") {
                if token_after(line, "log_format")
                    .split_whitespace()
                    .next()
                    .map(|name| name == "json")
                    .unwrap_or(false)
                {
                    has_log_format_json = true;
                }
            }
            if line.starts_with("access_log ") {
                let format = token_after(line, "access_log")
                    .split_whitespace()
                    .last()
                    .unwrap_or_default();
                if format == "json" {
                    access_log_json_line = Some(line_no);
                }
            }
        } else if !line.ends_with('{') && !line.ends_with('}') {
            issues.push(Issue::error(line_no, "指令行必须以分号结尾"));
        }

        let (opens, closes) = count_braces(line);

        if line.ends_with('{') {
            let header = line.trim_end_matches('{').trim();
            let block_depth = depth;
            if header == "server" {
                has_server_block = true;
                stack.push(Block {
                    kind: BlockKind::Server,
                    depth: block_depth,
                });
            } else if let Some(name) = header.strip_prefix("upstream ") {
                let name = name.trim();
                let line_of_definition = line_no;
                if upstreams.iter().any(|upstream| upstream.name == name) {
                    issues.push(Issue::error(
                        line_of_definition,
                        format!("upstream 组重复定义：{name}"),
                    ));
                }
                let upstream_index = upstreams.len();
                upstreams.push(UpstreamInfo {
                    name: name.to_string(),
                    line: line_no,
                    nodes: 0,
                    referenced: false,
                });
                stack.push(Block {
                    kind: BlockKind::Upstream(upstream_index),
                    depth: block_depth,
                });
            } else if let Some(rest) = header.strip_prefix("location ") {
                let prefix = rest.trim();
                if prefix.starts_with('/') {
                    let location_index = locations.len();
                    locations.push(LocationInfo {
                        prefix: prefix.to_string(),
                        line: line_no,
                        proxy_pass: None,
                        has_forwarded_for: false,
                        has_forwarded_proto: false,
                        has_try_files: false,
                    });
                    stack.push(Block {
                        kind: BlockKind::Location(location_index),
                        depth: block_depth,
                    });
                } else {
                    stack.push(Block {
                        kind: BlockKind::Other,
                        depth: block_depth,
                    });
                }
            } else {
                stack.push(Block {
                    kind: BlockKind::Other,
                    depth: block_depth,
                });
            }
        }

        depth += opens;
        if closes > 0 {
            depth -= closes;
            while let Some(block) = stack.last() {
                if depth <= block.depth {
                    stack.pop();
                } else {
                    break;
                }
            }
            if depth < 0 {
                issues.push(Issue::error(line_no, "存在多余的右花括号"));
                depth = 0;
            }
        }
    }

    if depth != 0 {
        issues.push(Issue::error(0, "花括号不平衡"));
    }
    if !has_server_block {
        issues.push(Issue::error(0, "必须包含 server 块"));
    }

    check_upstream_definitions(&upstreams, &mut issues);
    check_locations(
        &locations,
        &mut upstreams,
        &listen_ports,
        &mut issues,
    );
    check_static_root(&locations, has_static_root, &mut issues);
    check_upstream_references(&upstreams, &mut issues);
    check_log_format(access_log_json_line, has_log_format_json, &mut issues);

    issues.sort_by_key(|issue| (issue.line == 0, issue.line));
    issues
}

fn check_upstream_definitions(upstreams: &[UpstreamInfo], issues: &mut Vec<Issue>) {
    for upstream in upstreams {
        if upstream.nodes == 0 {
            issues.push(Issue::error(
                upstream.line,
                format!("upstream 组 {} 没有任何 server 节点", upstream.name),
            ));
        }
    }
}

fn check_locations(
    locations: &[LocationInfo],
    upstreams: &mut [UpstreamInfo],
    listen_ports: &[u16],
    issues: &mut Vec<Issue>,
) {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for location in locations {
        if let Some((_, first_line)) = seen
            .iter()
            .find(|(prefix, _)| *prefix == location.prefix.as_str())
        {
            issues.push(Issue::error(
                location.line,
                format!(
                    "location 前缀重复：{}（首次出现在第 {first_line} 行）",
                    location.prefix
                ),
            ));
        } else {
            seen.push((location.prefix.as_str(), location.line));
        }

        let Some(proxy_pass) = location.proxy_pass.as_deref() else {
            continue;
        };
        let value = proxy_pass.trim();
        if value.starts_with("http://") || value.starts_with("https://") {
            if let Some((host, port, path)) = split_url(value) {
                if is_local_host(&host) && listen_ports.contains(&port) {
                    issues.push(Issue::warn(
                        location.line,
                        format!(
                            "proxy_pass 指向自身监听端口 {port}，可能形成反向代理回环"
                        ),
                    ));
                }
                if let Some(path) = path {
                    if location.prefix != "/" && path.starts_with(&location.prefix) {
                        issues.push(Issue::warn(
                            location.line,
                            format!(
                                "proxy_pass 的 URI 与 location 前缀 {} 重复，可能产生重复前缀",
                                location.prefix
                            ),
                        ));
                    }
                }
            }
        } else if value.contains(':') || value.contains('/') {
            issues.push(Issue::warn(
                location.line,
                "proxy_pass 通常应以 http:// 或 https:// 开头",
            ));
        } else if let Some(upstream) = upstreams.iter_mut().find(|item| item.name == value) {
            upstream.referenced = true;
        } else {
            issues.push(Issue::error(
                location.line,
                format!("proxy_pass 引用了未定义的上游组：{value}"),
            ));
        }

        if !location.has_forwarded_for || !location.has_forwarded_proto {
            issues.push(Issue::warn(
                location.line,
                "代理路由缺少 X-Forwarded-For 或 X-Forwarded-Proto，后端可能拿不到真实来源",
            ));
        }
    }

    for (index, location) in locations.iter().enumerate() {
        for other in locations.iter().skip(index + 1) {
            if location.prefix == other.prefix {
                continue;
            }
            let (longer, shorter) = if location.prefix.starts_with(&other.prefix) {
                (location, other)
            } else if other.prefix.starts_with(&location.prefix) {
                (other, location)
            } else {
                continue;
            };
            // location / 是所有前缀的上位匹配，属于正常结构，不算包含冲突。
            if shorter.prefix == "/" {
                continue;
            }
            let message = format!(
                "location 前缀 {} 与 {} 存在包含关系",
                longer.prefix, shorter.prefix
            );
            if !issues.iter().any(|issue| {
                issue.line == longer.line && issue.message == message
            }) {
                issues.push(Issue::warn(longer.line, message));
            }
        }
    }
}

fn check_static_root(locations: &[LocationInfo], has_static_root: bool, issues: &mut Vec<Issue>) {
    if !has_static_root {
        return;
    }
    if let Some(root_location) = locations.iter().find(|location| location.prefix == "/") {
        if !root_location.has_try_files {
            issues.push(Issue::warn(
                root_location.line,
                "静态站点建议在 location / 中使用 try_files 处理 SPA 或 404",
            ));
        }
    }
}

fn check_upstream_references(upstreams: &[UpstreamInfo], issues: &mut Vec<Issue>) {
    for upstream in upstreams {
        if !upstream.referenced {
            issues.push(Issue::warn(
                upstream.line,
                format!("upstream 组 {} 没有被任何 proxy_pass 引用", upstream.name),
            ));
        }
    }
}

fn check_log_format(
    access_log_json_line: Option<usize>,
    has_log_format_json: bool,
    issues: &mut Vec<Issue>,
) {
    if let Some(line) = access_log_json_line {
        if !has_log_format_json {
            issues.push(Issue::warn(
                line,
                "access_log 使用 json 格式时需在 http 块中定义 log_format json",
            ));
        }
    }
}

fn validate_node(line: &str, line_no: usize, issues: &mut Vec<Issue>) {
    let address = token_after(line, "server")
        .split_whitespace()
        .next()
        .unwrap_or_default();
    if address.is_empty() {
        return;
    }
    match address.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => match port.parse::<u32>() {
            Ok(port) if port == 0 || port > 65535 => issues.push(Issue::error(
                line_no,
                format!("upstream 节点端口超出 1-65535：{port}"),
            )),
            Ok(_) => {}
            Err(_) => issues.push(Issue::error(
                line_no,
                format!("upstream 节点端口不合法：{port}"),
            )),
        },
        Some(_) => issues.push(Issue::error(line_no, "upstream 节点地址缺少主机名")),
        None => issues.push(Issue::warn(
            line_no,
            "upstream 节点缺少端口，将按默认端口处理",
        )),
    }
}

fn split_url(value: &str) -> Option<(String, u16, Option<String>)> {
    let rest = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, Some(format!("/{path}"))),
        None => (rest, None),
    };
    let (host, port) = authority.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    Some((host.to_string(), port, path))
}

fn is_local_host(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

fn token_after<'a>(line: &'a str, directive: &str) -> &'a str {
    line[directive.len()..]
        .trim()
        .trim_end_matches(';')
        .trim()
}

fn strip_comment(line: &str) -> String {
    let mut output = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for character in line.chars() {
        if let Some(quote_character) = quote {
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote_character {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => {
                quote = Some(character);
                output.push(character);
            }
            '#' => break,
            _ => output.push(character),
        }
    }
    output
}

fn count_braces(line: &str) -> (i32, i32) {
    let mut opens = 0;
    let mut closes = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for character in line.chars() {
        if let Some(quote_character) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote_character {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '{' => opens += 1,
            '}' => closes += 1,
            _ => {}
        }
    }
    (opens, closes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balanced_generated_config_has_no_errors() {
        let config = r#"server {
  listen 80;
  server_name example.com;
  location /api/ {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues.iter().all(|issue| issue.level != "error"));
    }

    #[test]
    fn missing_semicolon_and_unbalanced_braces_are_errors() {
        let config = "server {\n  listen 80\n  server_name example.com;\n";
        let issues = collect(config);
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("分号")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("花括号不平衡")));
    }

    #[test]
    fn duplicate_location_prefix_is_error() {
        let config = r#"server {
  listen 80;
  location /api/ {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
  location /api/ {
    proxy_pass http://127.0.0.1:8081;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("location 前缀重复")));
    }

    #[test]
    fn undefined_upstream_reference_is_error() {
        let config = r#"server {
  listen 80;
  location /api/ {
    proxy_pass backend;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues.iter().any(|issue| {
            issue.level == "error" && issue.message.contains("未定义的上游组")
        }));
    }

    #[test]
    fn upstream_without_nodes_and_unreferenced_are_reported() {
        let config = r#"upstream backend {
}
server {
  listen 80;
  server_name example.com;
}"#;
        let issues = collect(config);
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("没有任何 server 节点")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warn" && issue.message.contains("没有被任何 proxy_pass 引用")));
    }

    #[test]
    fn node_port_rules_are_reported() {
        let config = r#"upstream backend {
  server 127.0.0.1:70000;
  server 127.0.0.1;
}
server {
  listen 80;
  location /api/ {
    proxy_pass backend;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("超出 1-65535")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warn" && issue.message.contains("缺少端口")));
    }

    #[test]
    fn proxy_pass_uri_duplicate_and_loop_are_warned() {
        let config = r#"server {
  listen 8080;
  location /api/ {
    proxy_pass http://127.0.0.1:8080/api/;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warn" && issue.message.contains("重复前缀")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warn" && issue.message.contains("回环")));
    }

    #[test]
    fn missing_forwarded_headers_are_warned() {
        let config = r#"server {
  listen 80;
  location /api/ {
    proxy_pass http://127.0.0.1:8080;
  }
}"#;
        let issues = collect(config);
        assert!(issues.iter().any(|issue| {
            issue.level == "warn" && issue.message.contains("X-Forwarded-For")
        }));
    }

    #[test]
    fn json_access_log_without_log_format_is_warned() {
        let config = r#"server {
  listen 80;
  access_log /var/log/nginx/access.log json;
}"#;
        let issues = collect(config);
        assert!(issues.iter().any(|issue| {
            issue.level == "warn" && issue.message.contains("log_format json")
        }));
    }

    #[test]
    fn root_without_try_files_is_warned() {
        let config = r#"server {
  listen 80;
  root /var/www/app;
  location / {
  }
}"#;
        let issues = collect(config);
        assert!(issues.iter().any(|issue| {
            issue.level == "warn" && issue.message.contains("try_files")
        }));
    }

    #[test]
    fn nested_location_prefixes_are_warned() {
        let config = r#"server {
  listen 80;
  location /api/ {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
  location /api/v1/ {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}"#;
        let issues = collect(config);
        assert!(issues.iter().any(|issue| {
            issue.level == "warn" && issue.message.contains("包含关系")
        }));
    }

    #[test]
    fn missing_server_block_is_error() {
        let issues = collect("location / { }");
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("server 块")));
    }
}
