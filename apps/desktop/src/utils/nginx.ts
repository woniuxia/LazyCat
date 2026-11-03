import type {
  NginxIssue,
  NginxModel,
  NginxProxyType,
  NginxProxyTypeOption,
  NginxRoute,
  NginxUpstreamGroup,
  NginxUpstreamServer,
} from "../types/nginx";

export interface NginxProxyTypeConfig extends NginxProxyTypeOption {
  /** 类型是否包含静态站点区块。 */
  staticBlock: boolean;
  /** 类型是否生成路由。 */
  routes: boolean;
  /** 类型是否生成上游组。 */
  upstreams: boolean;
  /** 是否为该类型输出全部路由。 */
  allRoutes: boolean;
  /** 该类型是否必须填写静态根目录。 */
  requiresRoot: boolean;
  /** 路由编辑器的呈现方式。 */
  routeEditor: "single" | "list";
}

const PROXY_TYPE_CONFIGS: Record<NginxProxyType, NginxProxyTypeConfig> = {
  pure_proxy: {
    value: "pure_proxy",
    label: "纯反代",
    description: "没有静态目录，全部请求转发到一个上游服务。",
    staticBlock: false,
    routes: true,
    upstreams: false,
    allRoutes: false,
    requiresRoot: false,
    routeEditor: "single",
  },
  static_api: {
    value: "static_api",
    label: "静态 + API",
    description: "静态站点加一条 API 反代，前端构建产物与后端服务并存。",
    staticBlock: true,
    routes: true,
    upstreams: false,
    allRoutes: false,
    requiresRoot: true,
    routeEditor: "single",
  },
  multi_route: {
    value: "multi_route",
    label: "多路由分流",
    description: "按路径前缀把请求分发到不同上游，可用上游组做负载均衡。",
    staticBlock: true,
    routes: true,
    upstreams: true,
    allRoutes: true,
    requiresRoot: false,
    routeEditor: "list",
  },
  load_balance: {
    value: "load_balance",
    label: "负载均衡",
    description: "一个或多个上游组承载多节点、权重与长连接。",
    staticBlock: true,
    routes: true,
    upstreams: true,
    allRoutes: true,
    requiresRoot: false,
    routeEditor: "list",
  },
  static_only: {
    value: "static_only",
    label: "纯静态",
    description: "只托管静态文件，不生成任何反向代理。",
    staticBlock: true,
    routes: false,
    upstreams: false,
    allRoutes: false,
    requiresRoot: true,
    routeEditor: "single",
  },
};

export const PROXY_TYPE_OPTIONS: NginxProxyTypeOption[] = Object.values(PROXY_TYPE_CONFIGS).map(
  ({ value, label, description }) => ({ value, label, description }),
);

export function proxyTypeConfig(type: NginxProxyType): NginxProxyTypeConfig {
  return PROXY_TYPE_CONFIGS[type];
}

export function createRoute(
  prefix: string,
  upstream: string,
  overrides: Partial<NginxRoute> = {},
): NginxRoute {
  return {
    prefix,
    upstream,
    stripPrefix: false,
    cors: false,
    corsOrigins: "*",
    timeoutSeconds: 60,
    bodyBuffering: true,
    ...overrides,
  };
}

export function createUpstreamServer(address: string, weight = 1): NginxUpstreamServer {
  return { address, weight };
}

export function createUpstreamGroup(name: string, addresses: string[] = []): NginxUpstreamGroup {
  return {
    name,
    method: "round_robin",
    keepalive: 32,
    servers: (addresses.length ? addresses : ["127.0.0.1:8080"]).map((address) =>
      createUpstreamServer(address),
    ),
  };
}

export function presetFor(type: NginxProxyType): NginxModel {
  const base: NginxModel = {
    type,
    serverName: "localhost",
    listen: 80,
    root: "/var/www/app/dist",
    index: "index.html",
    clientMaxBodySize: "20m",
    spaFallback: true,
    gzip: true,
    staticCache: false,
    accessLog: { enabled: true, format: "main", path: "/var/log/nginx/access.log" },
    errorLog: { enabled: true, level: "warn", path: "/var/log/nginx/error.log" },
    routes: [],
    upstreams: [],
  };
  switch (type) {
    case "pure_proxy":
      return { ...base, root: "", routes: [createRoute("/", "http://127.0.0.1:8080")] };
    case "static_api":
      return { ...base, routes: [createRoute("/api/", "http://127.0.0.1:8080")] };
    case "multi_route":
      return {
        ...base,
        routes: [
          createRoute("/api/", "http://127.0.0.1:8080"),
          createRoute("/files/", "http://127.0.0.1:8081"),
        ],
      };
    case "load_balance":
      return {
        ...base,
        root: "",
        routes: [createRoute("/", "backend")],
        upstreams: [createUpstreamGroup("backend", ["127.0.0.1:8080", "127.0.0.1:8081"])],
      };
    case "static_only":
      return base;
  }
}

/**
 * 切换类型只改变生成的形态与可见区块，模型本身原样保留；
 * 与类型不兼容的数据由 `emittedRoutes` / `hiddenSummary` 提示未参与生成。
 */
export function applyTypeChange(model: NginxModel, type: NginxProxyType): NginxModel {
  return { ...model, type };
}

export function isStaticEnabled(model: NginxModel): boolean {
  return proxyTypeConfig(model.type).staticBlock && model.root.trim().length > 0;
}

export function emittedRoutes(model: NginxModel): NginxRoute[] {
  const config = proxyTypeConfig(model.type);
  if (!config.routes) return [];
  return config.allRoutes ? model.routes : model.routes.slice(0, 1);
}

export function emittedUpstreams(model: NginxModel): NginxUpstreamGroup[] {
  const config = proxyTypeConfig(model.type);
  if (!config.upstreams) return [];
  const names = new Set(emittedRoutes(model).map((route) => route.upstream.trim()));
  return model.upstreams.filter((group) => names.has(group.name.trim()));
}

export interface NginxHiddenSummary {
  routes: string[];
  upstreams: string[];
  staticRoot: string | null;
}

export function hiddenSummary(model: NginxModel): NginxHiddenSummary {
  const config = proxyTypeConfig(model.type);
  const visibleRoutes = emittedRoutes(model);
  const hiddenRoutes = config.routes
    ? model.routes
        .slice(visibleRoutes.length)
        .map((route) => route.prefix.trim() || "（未命名前缀）")
    : model.routes.map((route) => route.prefix.trim() || "（未命名前缀）");
  const visibleUpstreams = new Set(emittedUpstreams(model).map((group) => group.name.trim()));
  const hiddenUpstreams = config.upstreams
    ? model.upstreams
        .filter((group) => !visibleUpstreams.has(group.name.trim()))
        .map((group) => group.name.trim() || "（未命名上游组）")
    : model.upstreams.map((group) => group.name.trim() || "（未命名上游组）");
  return {
    routes: hiddenRoutes,
    upstreams: hiddenUpstreams,
    staticRoot: !config.staticBlock && model.root.trim() ? model.root.trim() : null,
  };
}

export function hasScheme(upstream: string): boolean {
  return /^https?:\/\//i.test(upstream.trim());
}

export function normalizeRoutePrefix(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  const withLeading = trimmed.startsWith("/") ? trimmed : `/${trimmed}`;
  return withLeading.endsWith("/") ? withLeading : `${withLeading}/`;
}

export function toPayload(model: NginxModel): NginxModel {
  return {
    type: model.type,
    serverName: model.serverName.trim(),
    listen: Math.round(model.listen),
    root: model.root.trim(),
    index: model.index.trim(),
    clientMaxBodySize: model.clientMaxBodySize.trim(),
    spaFallback: model.spaFallback,
    gzip: model.gzip,
    staticCache: model.staticCache,
    accessLog: {
      enabled: model.accessLog.enabled,
      format: model.accessLog.format.trim(),
      path: model.accessLog.path.trim(),
    },
    errorLog: {
      enabled: model.errorLog.enabled,
      level: model.errorLog.level.trim(),
      path: model.errorLog.path.trim(),
    },
    routes: model.routes.map((route) => ({
      ...route,
      prefix: route.prefix.trim(),
      upstream: route.upstream.trim(),
      corsOrigins: route.corsOrigins.trim(),
    })),
    upstreams: model.upstreams.map((group) => ({
      ...group,
      name: group.name.trim(),
      servers: group.servers.map((server) => ({
        address: server.address.trim(),
        weight: server.weight,
      })),
    })),
  };
}

/** 生成前的本地校验，用明确文案提示缺失项；Rust 端仍会独立校验。 */
export function validateModel(model: NginxModel): string[] {
  const errors: string[] = [];
  const config = proxyTypeConfig(model.type);
  if (!model.serverName.trim()) errors.push("服务域名（server_name）不能为空");
  if (!Number.isInteger(model.listen) || model.listen < 1 || model.listen > 65535) {
    errors.push("监听端口需在 1-65535 之间");
  }
  if (config.requiresRoot && !model.root.trim()) {
    errors.push("当前类型需要填写静态根目录（root）");
  }
  if (isStaticEnabled(model) && !model.index.trim()) errors.push("首页文件不能为空");
  if (!model.clientMaxBodySize.trim()) errors.push("请求体大小（client_max_body_size）不能为空");
  if (model.accessLog.enabled) {
    if (!model.accessLog.path.trim()) errors.push("访问日志路径不能为空");
    if (!model.accessLog.format.trim()) errors.push("访问日志格式不能为空");
  }
  if (model.errorLog.enabled) {
    if (!model.errorLog.path.trim()) errors.push("错误日志路径不能为空");
    if (!model.errorLog.level.trim()) errors.push("错误日志级别不能为空");
  }

  const routes = emittedRoutes(model);
  if (config.routes && routes.length === 0) errors.push("当前类型至少需要一条路由");
  const prefixes = new Set<string>();
  routes.forEach((route, index) => {
    const ordinal = index + 1;
    const prefix = normalizeRoutePrefix(route.prefix);
    if (!route.prefix.trim()) {
      errors.push(`第 ${ordinal} 条路由的匹配前缀不能为空`);
    } else if (prefixes.has(prefix)) {
      errors.push(`路由前缀重复：${prefix}`);
    } else {
      prefixes.add(prefix);
    }
    if (isStaticEnabled(model) && prefix === "/") {
      errors.push("静态站点已占用 location /，代理路由不能使用 /");
    }
    if (!route.upstream.trim()) {
      errors.push(`第 ${ordinal} 条路由的上游不能为空`);
    } else if (!hasScheme(route.upstream)) {
      if (!config.upstreams) {
        errors.push(`第 ${ordinal} 条路由的上游需要 http:// 或 https:// 地址`);
      } else if (!model.upstreams.some((group) => group.name.trim() === route.upstream.trim())) {
        errors.push(`第 ${ordinal} 条路由引用了未定义的上游组：${route.upstream.trim()}`);
      }
    }
    if (route.cors && !route.corsOrigins.trim()) {
      errors.push(`第 ${ordinal} 条路由启用了 CORS，允许来源不能为空`);
    }
    if (
      !Number.isInteger(route.timeoutSeconds) ||
      route.timeoutSeconds < 1 ||
      route.timeoutSeconds > 86400
    ) {
      errors.push(`第 ${ordinal} 条路由的超时需在 1-86400 秒之间`);
    }
  });

  if (config.upstreams) {
    const names = new Set<string>();
    for (const group of model.upstreams) {
      const name = group.name.trim();
      if (!name) continue;
      if (names.has(name)) errors.push(`上游组名称重复：${name}`);
      names.add(name);
    }
    for (const group of emittedUpstreams(model)) {
      const name = group.name.trim();
      if (!name) {
        errors.push("上游组名称不能为空");
        continue;
      }
      if (!["round_robin", "least_conn", "ip_hash"].includes(group.method)) {
        errors.push(`上游组 ${name} 的负载策略不合法`);
      }
      if (group.keepalive > 1024) errors.push(`上游组 ${name} 的 keepalive 不能超过 1024`);
      if (!group.servers.length) {
        errors.push(`上游组 ${name} 至少需要一个节点`);
        continue;
      }
      for (const server of group.servers) {
        const address = server.address.trim();
        if (!address) {
          errors.push(`上游组 ${name} 存在空节点地址`);
          continue;
        }
        const separator = address.lastIndexOf(":");
        const port = separator >= 0 ? Number(address.slice(separator + 1)) : Number.NaN;
        if (separator <= 0 || !Number.isInteger(port)) {
          errors.push(`上游组 ${name} 的节点地址需包含端口：${address}`);
        } else if (port < 1 || port > 65535) {
          errors.push(`上游组 ${name} 的节点端口需在 1-65535 之间`);
        }
        if (!Number.isInteger(server.weight) || server.weight < 1) {
          errors.push(`上游组 ${name} 的节点权重需大于 0`);
        }
      }
    }
  }

  return errors;
}

export interface NginxIssueSummary {
  sorted: NginxIssue[];
  errors: number;
  warnings: number;
}

export function summarizeIssues(issues: NginxIssue[]): NginxIssueSummary {
  const sorted = [...issues].sort((left, right) => {
    const leftGlobal = left.line === 0 ? 1 : 0;
    const rightGlobal = right.line === 0 ? 1 : 0;
    return leftGlobal - rightGlobal || left.line - right.line;
  });
  return {
    sorted,
    errors: sorted.filter((issue) => issue.level === "error").length,
    warnings: sorted.filter((issue) => issue.level === "warn").length,
  };
}
