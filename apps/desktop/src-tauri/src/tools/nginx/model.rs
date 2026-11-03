use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyType {
    PureProxy,
    StaticApi,
    MultiRoute,
    LoadBalance,
    StaticOnly,
}

impl ProxyType {
    /// 纯反代不生成静态块，其余类型在 `root` 非空时生成。
    pub fn has_static_block(self) -> bool {
        !matches!(self, Self::PureProxy)
    }

    pub fn emits_routes(self) -> bool {
        !matches!(self, Self::StaticOnly)
    }

    /// 多路由与负载均衡生成全部路由与上游组，其余类型只取第一条路由。
    pub fn emits_all_routes(self) -> bool {
        matches!(self, Self::MultiRoute | Self::LoadBalance)
    }

    pub fn emits_upstreams(self) -> bool {
        self.emits_all_routes()
    }

    pub fn requires_root(self) -> bool {
        matches!(self, Self::StaticApi | Self::StaticOnly)
    }

    pub fn requires_route(self) -> bool {
        self.emits_routes()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessLogConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_access_format")]
    pub format: String,
    #[serde(default = "default_access_path")]
    pub path: String,
}

impl Default for AccessLogConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            format: default_access_format(),
            path: default_access_path(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ErrorLogConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_error_level")]
    pub level: String,
    #[serde(default = "default_error_path")]
    pub path: String,
}

impl Default for ErrorLogConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            level: default_error_level(),
            path: default_error_path(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NginxRoute {
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub upstream: String,
    #[serde(default)]
    pub strip_prefix: bool,
    #[serde(default)]
    pub cors: bool,
    #[serde(default = "default_cors_origins")]
    pub cors_origins: String,
    #[serde(default = "default_timeout_seconds")]
    pub timeout_seconds: u32,
    #[serde(default = "default_true")]
    pub body_buffering: bool,
}

impl NginxRoute {
    pub fn normalized_prefix(&self) -> String {
        normalize_prefix(&self.prefix)
    }

    /// 无协议头的上游视为上游组名。
    pub fn uses_upstream_group(&self) -> bool {
        let upstream = self.upstream.trim();
        !upstream.starts_with("http://") && !upstream.starts_with("https://")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpstreamServer {
    #[serde(default)]
    pub address: String,
    #[serde(default = "default_weight")]
    pub weight: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpstreamGroup {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_lb_method")]
    pub method: String,
    #[serde(default = "default_keepalive")]
    pub keepalive: u32,
    #[serde(default)]
    pub servers: Vec<UpstreamServer>,
}

impl UpstreamGroup {
    pub fn method_directive(&self) -> Option<&'static str> {
        match self.method.trim() {
            "least_conn" => Some("least_conn;"),
            "ip_hash" => Some("ip_hash;"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NginxModel {
    #[serde(rename = "type")]
    pub proxy_type: ProxyType,
    #[serde(default)]
    pub server_name: String,
    #[serde(default = "default_listen")]
    pub listen: u16,
    #[serde(default)]
    pub root: String,
    #[serde(default = "default_index")]
    pub index: String,
    #[serde(default = "default_body_size")]
    pub client_max_body_size: String,
    #[serde(default = "default_true")]
    pub spa_fallback: bool,
    #[serde(default = "default_true")]
    pub gzip: bool,
    #[serde(default)]
    pub static_cache: bool,
    #[serde(default)]
    pub access_log: AccessLogConfig,
    #[serde(default)]
    pub error_log: ErrorLogConfig,
    #[serde(default)]
    pub routes: Vec<NginxRoute>,
    #[serde(default)]
    pub upstreams: Vec<UpstreamGroup>,
}

impl NginxModel {
    /// 静态块由类型与 `root` 共同决定：纯反代恒不输出，其余类型在 `root` 非空时输出。
    pub fn static_enabled(&self) -> bool {
        self.proxy_type.has_static_block() && !self.root.trim().is_empty()
    }

    pub fn emitted_routes(&self) -> Vec<&NginxRoute> {
        if !self.proxy_type.emits_routes() {
            return Vec::new();
        }
        if self.proxy_type.emits_all_routes() {
            self.routes.iter().collect()
        } else {
            self.routes.iter().take(1).collect()
        }
    }

    /// 只输出被已生成路由引用的上游组，避免产生孤立 `upstream` 块。
    pub fn emitted_upstreams(&self) -> Vec<&UpstreamGroup> {
        if !self.proxy_type.emits_upstreams() {
            return Vec::new();
        }
        let referenced = self.emitted_routes();
        self.upstreams
            .iter()
            .filter(|group| {
                let name = group.name.trim();
                !name.is_empty() && referenced.iter().any(|route| route.upstream.trim() == name)
            })
            .collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        for value in [
            &self.server_name,
            &self.root,
            &self.index,
            &self.client_max_body_size,
            &self.access_log.path,
            &self.error_log.path,
        ] {
            if value.contains('\n') || value.contains('\r') {
                return Err("配置值不能包含换行".into());
            }
        }
        if self.server_name.trim().is_empty() {
            return Err("serverName 不能为空".into());
        }
        if self.listen == 0 {
            return Err("listen 端口需在 1-65535 之间".into());
        }
        if self.proxy_type.requires_root() && self.root.trim().is_empty() {
            return Err("当前类型需要填写静态根目录（root）".into());
        }
        if self.client_max_body_size.trim().is_empty() {
            return Err("请求体大小（client_max_body_size）不能为空".into());
        }
        if self.static_enabled() && self.index.trim().is_empty() {
            return Err("首页文件（index）不能为空".into());
        }
        if self.access_log.enabled {
            if self.access_log.path.trim().is_empty() {
                return Err("访问日志路径不能为空".into());
            }
            if self.access_log.format.trim().is_empty() {
                return Err("访问日志格式不能为空".into());
            }
        }
        if self.error_log.enabled {
            if self.error_log.path.trim().is_empty() {
                return Err("错误日志路径不能为空".into());
            }
            if self.error_log.level.trim().is_empty() {
                return Err("错误日志级别不能为空".into());
            }
        }

        let emitted_routes = self.emitted_routes();
        if self.proxy_type.requires_route() && emitted_routes.is_empty() {
            return Err("当前类型至少需要一条路由".into());
        }
        let mut prefixes: Vec<String> = Vec::new();
        for (index, route) in emitted_routes.iter().enumerate() {
            let prefix = route.normalized_prefix();
            if self.static_enabled() && prefix == "/" {
                return Err("静态站点已占用 location /，代理路由不能使用 /".into());
            }
            if prefixes.contains(&prefix) {
                return Err(format!("路由前缀重复：{prefix}"));
            }
            prefixes.push(prefix);
            self.validate_route(index + 1, route)?;
        }

        if self.proxy_type.emits_upstreams() {
            let mut names: Vec<&str> = Vec::new();
            for group in &self.upstreams {
                let name = group.name.trim();
                if name.is_empty() {
                    return Err("上游组名称不能为空".into());
                }
                if names.contains(&name) {
                    return Err(format!("上游组名称重复：{name}"));
                }
                names.push(name);
            }
            for group in self.emitted_upstreams() {
                self.validate_group(group)?;
            }
        }

        Ok(())
    }

    fn validate_route(&self, ordinal: usize, route: &NginxRoute) -> Result<(), String> {
        if route.prefix.trim().is_empty() {
            return Err(format!("第 {ordinal} 条路由的匹配前缀不能为空"));
        }
        if route.upstream.trim().is_empty() {
            return Err(format!("第 {ordinal} 条路由的上游不能为空"));
        }
        if route.upstream.contains('\n') || route.upstream.contains('\r') {
            return Err("路由上游不能包含换行".into());
        }
        if route.cors && route.cors_origins.trim().is_empty() {
            return Err(format!("第 {ordinal} 条路由启用了 CORS，允许来源不能为空"));
        }
        if route.timeout_seconds == 0 || route.timeout_seconds > 86_400 {
            return Err(format!("第 {ordinal} 条路由的超时需在 1-86400 秒之间"));
        }
        if route.uses_upstream_group() {
            if !self.proxy_type.emits_upstreams() {
                return Err(format!(
                    "第 {ordinal} 条路由的上游需要 http:// 或 https:// 地址；当前类型不生成上游组"
                ));
            }
            let name = route.upstream.trim();
            if !self.upstreams.iter().any(|group| group.name.trim() == name) {
                return Err(format!("第 {ordinal} 条路由引用了未定义的上游组：{name}"));
            }
        }
        Ok(())
    }

    fn validate_group(&self, group: &UpstreamGroup) -> Result<(), String> {
        let name = group.name.trim();
        if !matches!(group.method.trim(), "round_robin" | "least_conn" | "ip_hash") {
            return Err(format!("上游组 {name} 的负载策略不合法"));
        }
        if group.keepalive > 1024 {
            return Err(format!("上游组 {name} 的 keepalive 不能超过 1024"));
        }
        if group.servers.is_empty() {
            return Err(format!("上游组 {name} 至少需要一个节点"));
        }
        for server in &group.servers {
            if server.address.trim().is_empty() {
                return Err(format!("上游组 {name} 存在空节点地址"));
            }
            if server.address.contains('\n') || server.address.contains('\r') {
                return Err("节点地址不能包含换行".into());
            }
            if server.weight == 0 {
                return Err(format!("上游组 {name} 的节点权重需大于 0"));
            }
            let (host, port) = split_host_port(&server.address)
                .ok_or_else(|| format!("上游组 {name} 的节点地址需包含端口：{}", server.address.trim()))?;
            if host.is_empty() {
                return Err(format!("上游组 {name} 的节点地址缺少主机名"));
            }
            let port: u16 = port
                .parse()
                .map_err(|_| format!("上游组 {name} 的节点端口不合法：{port}"))?;
            if port == 0 {
                return Err(format!("上游组 {name} 的节点端口需在 1-65535 之间"));
            }
        }
        Ok(())
    }
}

pub fn normalize_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_leading = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    if with_leading.ends_with('/') {
        with_leading
    } else {
        format!("{with_leading}/")
    }
}

/// 拆分 `host:port`；IPv6 需写成 `[::1]:8080`。缺少端口时返回 `None`。
pub fn split_host_port(address: &str) -> Option<(&str, &str)> {
    let address = address.trim();
    let (host, port) = address.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() {
        return None;
    }
    Some((host, port))
}

fn default_true() -> bool {
    true
}

fn default_listen() -> u16 {
    80
}

fn default_index() -> String {
    "index.html".to_string()
}

fn default_body_size() -> String {
    "20m".to_string()
}

fn default_access_format() -> String {
    "main".to_string()
}

fn default_access_path() -> String {
    "/var/log/nginx/access.log".to_string()
}

fn default_error_level() -> String {
    "warn".to_string()
}

fn default_error_path() -> String {
    "/var/log/nginx/error.log".to_string()
}

fn default_cors_origins() -> String {
    "*".to_string()
}

fn default_timeout_seconds() -> u32 {
    60
}

fn default_weight() -> u32 {
    1
}

fn default_lb_method() -> String {
    "round_robin".to_string()
}

fn default_keepalive() -> u32 {
    32
}
