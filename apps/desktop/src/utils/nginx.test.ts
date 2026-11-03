import { describe, expect, it } from "vitest";
import {
  applyTypeChange,
  createRoute,
  createUpstreamGroup,
  emittedRoutes,
  emittedUpstreams,
  hiddenSummary,
  normalizeRoutePrefix,
  presetFor,
  proxyTypeConfig,
  summarizeIssues,
  toPayload,
  validateModel,
} from "./nginx";

describe("nginx presets", () => {
  it("creates a pure proxy without a static root", () => {
    const model = presetFor("pure_proxy");
    expect(model.root).toBe("");
    expect(model.routes).toHaveLength(1);
    expect(model.routes[0]).toMatchObject({ prefix: "/", upstream: "http://127.0.0.1:8080" });
    expect(model.upstreams).toHaveLength(0);
    expect(validateModel(model)).toEqual([]);
  });

  it("keeps the static + API defaults", () => {
    const model = presetFor("static_api");
    expect(model.root).toBe("/var/www/app/dist");
    expect(model.routes[0]).toMatchObject({ prefix: "/api/" });
    expect(model.spaFallback).toBe(true);
    expect(validateModel(model)).toEqual([]);
  });

  it("seeds two routes for multi-route", () => {
    const model = presetFor("multi_route");
    expect(model.routes.map((route) => route.prefix)).toEqual(["/api/", "/files/"]);
    expect(validateModel(model)).toEqual([]);
  });

  it("seeds an upstream group for load balancing", () => {
    const model = presetFor("load_balance");
    expect(model.root).toBe("");
    expect(model.routes[0].upstream).toBe("backend");
    expect(model.upstreams[0].servers).toHaveLength(2);
    expect(validateModel(model)).toEqual([]);
  });

  it("creates no routes for a static-only site", () => {
    const model = presetFor("static_only");
    expect(model.routes).toHaveLength(0);
    expect(validateModel(model)).toEqual([]);
  });
});

describe("nginx type switching", () => {
  it("keeps every field and only changes the type", () => {
    const original = presetFor("multi_route");
    original.root = "/srv/site";
    const switched = applyTypeChange(original, "pure_proxy");
    expect(switched.type).toBe("pure_proxy");
    expect(switched.root).toBe("/srv/site");
    expect(switched.routes).toEqual(original.routes);
    expect(original.type).toBe("multi_route");
  });

  it("reports data hidden by the current type", () => {
    const model = presetFor("static_api");
    model.routes.push(createRoute("/files/", "http://127.0.0.1:8081"));
    const hidden = hiddenSummary(model);
    expect(hidden.routes).toEqual(["/files/"]);
    expect(hidden.staticRoot).toBeNull();

    const proxy = presetFor("pure_proxy");
    proxy.root = "/srv/site";
    expect(hiddenSummary(proxy).staticRoot).toBe("/srv/site");
  });

  it("treats upstream groups as hidden outside multi-route and load balancing", () => {
    const model = presetFor("multi_route");
    model.upstreams.push(createUpstreamGroup("unused", ["127.0.0.1:9000"]));
    expect(emittedUpstreams(model).map((group) => group.name)).toEqual([]);
    expect(hiddenSummary(model).upstreams).toEqual(["unused"]);
  });
});

describe("nginx emitted shapes", () => {
  it("emits all routes only for multi-route and load balancing", () => {
    const single = presetFor("static_api");
    single.routes.push(createRoute("/files/", "http://127.0.0.1:8081"));
    expect(emittedRoutes(single)).toHaveLength(1);
    expect(emittedRoutes(presetFor("multi_route"))).toHaveLength(2);
    expect(emittedRoutes(presetFor("static_only"))).toHaveLength(0);
  });

  it("exposes editor and section flags per type", () => {
    expect(proxyTypeConfig("static_api").routeEditor).toBe("single");
    expect(proxyTypeConfig("multi_route").routeEditor).toBe("list");
    expect(proxyTypeConfig("static_only").routes).toBe(false);
    expect(proxyTypeConfig("multi_route").upstreams).toBe(true);
    expect(proxyTypeConfig("pure_proxy").staticBlock).toBe(false);
  });
});

describe("nginx prefix normalization", () => {
  it("adds leading and trailing slashes", () => {
    expect(normalizeRoutePrefix("api")).toBe("/api/");
    expect(normalizeRoutePrefix("/api")).toBe("/api/");
    expect(normalizeRoutePrefix(" /api/ ")).toBe("/api/");
    expect(normalizeRoutePrefix("/")).toBe("/");
  });

  it("keeps empty input empty so validation can report it", () => {
    expect(normalizeRoutePrefix("   ")).toBe("");
  });
});

describe("nginx model validation", () => {
  it("rejects an empty server name and invalid port", () => {
    const model = presetFor("static_api");
    model.serverName = " ";
    model.listen = 0;
    const errors = validateModel(model);
    expect(errors).toContain("服务域名（server_name）不能为空");
    expect(errors).toContain("监听端口需在 1-65535 之间");
  });

  it("requires a static root for static types", () => {
    const model = presetFor("static_only");
    model.root = "";
    expect(validateModel(model)).toContain("当前类型需要填写静态根目录（root）");
  });

  it("rejects duplicate prefixes and conflicts with location /", () => {
    const model = presetFor("multi_route");
    model.routes[1].prefix = "api";
    expect(validateModel(model)).toContain("路由前缀重复：/api/");

    const staticModel = presetFor("static_api");
    staticModel.routes[0].prefix = "/";
    expect(validateModel(staticModel)).toContain("静态站点已占用 location /，代理路由不能使用 /");
  });

  it("rejects unknown upstream groups and missing schemes", () => {
    const model = presetFor("multi_route");
    model.routes[0].upstream = "missing";
    expect(validateModel(model)).toContain("第 1 条路由引用了未定义的上游组：missing");

    const proxy = presetFor("pure_proxy");
    proxy.routes[0].upstream = "backend";
    expect(validateModel(proxy)).toContain("第 1 条路由的上游需要 http:// 或 https:// 地址");
  });

  it("validates cors origins and proxy timeout", () => {
    const model = presetFor("pure_proxy");
    model.routes[0].cors = true;
    model.routes[0].corsOrigins = " ";
    model.routes[0].timeoutSeconds = 0;
    const errors = validateModel(model);
    expect(errors).toContain("第 1 条路由启用了 CORS，允许来源不能为空");
    expect(errors).toContain("第 1 条路由的超时需在 1-86400 秒之间");
  });

  it("validates upstream nodes", () => {
    const model = presetFor("load_balance");
    model.upstreams[0].servers = [{ address: "127.0.0.1", weight: 1 }];
    expect(validateModel(model)).toContain("上游组 backend 的节点地址需包含端口：127.0.0.1");
  });
});

describe("nginx payload", () => {
  it("keeps the camelCase keys the Rust model expects", () => {
    const payload = toPayload(presetFor("multi_route"));
    expect(Object.keys(payload).sort()).toEqual(
      [
        "accessLog",
        "clientMaxBodySize",
        "errorLog",
        "gzip",
        "index",
        "listen",
        "root",
        "routes",
        "serverName",
        "spaFallback",
        "staticCache",
        "type",
        "upstreams",
      ].sort(),
    );
    expect(Object.keys(payload.accessLog).sort()).toEqual(["enabled", "format", "path"]);
    expect(Object.keys(payload.errorLog).sort()).toEqual(["enabled", "level", "path"]);
    expect(Object.keys(payload.routes[0]).sort()).toEqual(
      [
        "bodyBuffering",
        "cors",
        "corsOrigins",
        "prefix",
        "stripPrefix",
        "timeoutSeconds",
        "upstream",
      ].sort(),
    );

    const withGroup = toPayload(presetFor("load_balance"));
    expect(Object.keys(withGroup.upstreams[0]).sort()).toEqual([
      "keepalive",
      "method",
      "name",
      "servers",
    ]);
    expect(Object.keys(withGroup.upstreams[0].servers[0]).sort()).toEqual(["address", "weight"]);
  });

  it("trims values without mutating the model", () => {
    const model = presetFor("static_api");
    model.serverName = "  example.com ";
    const payload = toPayload(model);
    expect(payload.serverName).toBe("example.com");
    expect(model.serverName).toBe("  example.com ");
    expect(JSON.stringify(payload)).not.toContain("  example.com");
  });
});

describe("nginx issue summary", () => {
  it("sorts by line, keeps global issues last and counts levels", () => {
    const summary = summarizeIssues([
      { line: 3, level: "error", message: "third" },
      { line: 0, level: "error", message: "global" },
      { line: 1, level: "warn", message: "first" },
    ]);
    expect(summary.sorted.map((issue) => issue.message)).toEqual(["first", "third", "global"]);
    expect(summary.errors).toBe(2);
    expect(summary.warnings).toBe(1);
  });
});

describe("nginx preset immutability", () => {
  it("returns a fresh model each call", () => {
    const first = presetFor("multi_route");
    first.routes[0].prefix = "/changed/";
    expect(presetFor("multi_route").routes[0].prefix).toBe("/api/");
  });
});
