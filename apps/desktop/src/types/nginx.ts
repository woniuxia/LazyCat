export type NginxProxyType =
  | "pure_proxy"
  | "static_api"
  | "multi_route"
  | "load_balance"
  | "static_only";

export type NginxIssueLevel = "error" | "warn";

export interface NginxIssue {
  line: number;
  level: NginxIssueLevel | string;
  message: string;
}

export interface NginxAccessLog {
  enabled: boolean;
  format: string;
  path: string;
}

export interface NginxErrorLog {
  enabled: boolean;
  level: string;
  path: string;
}

export interface NginxRoute {
  prefix: string;
  upstream: string;
  stripPrefix: boolean;
  cors: boolean;
  corsOrigins: string;
  timeoutSeconds: number;
  bodyBuffering: boolean;
}

export type NginxLoadBalanceMethod = "round_robin" | "least_conn" | "ip_hash";

export interface NginxUpstreamServer {
  address: string;
  weight: number;
}

export interface NginxUpstreamGroup {
  name: string;
  method: NginxLoadBalanceMethod;
  keepalive: number;
  servers: NginxUpstreamServer[];
}

export interface NginxModel {
  type: NginxProxyType;
  serverName: string;
  listen: number;
  root: string;
  index: string;
  clientMaxBodySize: string;
  spaFallback: boolean;
  gzip: boolean;
  staticCache: boolean;
  accessLog: NginxAccessLog;
  errorLog: NginxErrorLog;
  routes: NginxRoute[];
  upstreams: NginxUpstreamGroup[];
}

export interface NginxGenerateResponse {
  config: string;
  hints: string[];
  issues: NginxIssue[];
}

export interface NginxLintResponse {
  valid: boolean;
  issues: NginxIssue[];
}

export interface NginxProxyTypeOption {
  value: NginxProxyType;
  label: string;
  description: string;
}
