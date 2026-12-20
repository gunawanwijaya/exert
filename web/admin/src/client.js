// @ts-check

/**
 * Contextual error thrown on every non-2xx or malformed Admin/MCP HTTP response.
 */
export class ExertClientError extends Error {
  /**
   * @param {string} message
   * @param {{ status: number, code: string, method: string, path: string, hint?: string | null, errors?: Array<{ code: string, id?: string | null, msg: string[], hint?: string | null, detail?: unknown }> }} ctx
   */
  constructor(message, ctx) {
    super(message);
    this.name = "ExertClientError";
    this.status = ctx.status;
    this.code = ctx.code;
    this.method = ctx.method;
    this.path = ctx.path;
    this.errors = ctx.errors ?? [];
    const firstHint =
      this.errors.find((e) => typeof e.hint === "string" && e.hint.length > 0)?.hint ?? null;
    this.hint = typeof ctx.hint === "string" && ctx.hint.length > 0 ? ctx.hint : firstHint;
  }
}

/**
 * @typedef {{
 *   auth_enabled: boolean,
 *   actor: string | null,
 *   roles: string[],
 *   csrf: string,
 * }} AdminMeData
 *
 * @typedef {{
 *   fingerprint: string,
 *   initial: string | null,
 *   session_env: string | null,
 *   file: string,
 *   workspace?: string,
 *   content: string,
 *   files: Array<{ path: string, content: string }>,
 *   records: Array<{ file: string, line: number, record: Record<string, unknown> }>,
 *   tag_axes: Record<string, { mode: "mutex" | "set", values: string[] }>,
 *   tag_limits?: Record<string, number>,
 *   csrf: string,
 * }} AdminCanonData
 *
 * @typedef {{
 *   service: string,
 *   version: string,
 *   seq: number,
 *   spans: Array<Record<string, unknown>>,
 *   logs: Array<Record<string, unknown>>,
 *   metrics: Array<Record<string, unknown>>,
 *   stats: Record<string, number | boolean>,
 * }} OtelBufferData
 */

/**
 * Create a scoped loopback API client with automatic CSRF header injection and AbortSignal forwarding.
 * @param {() => string} getCsrf
 */
export function createClient(getCsrf) {
  /**
   * @param {"GET" | "POST"} method
   * @param {string} path
   * @param {{ body?: unknown, csrf?: boolean, signal?: AbortSignal }} [opts]
   * @returns {Promise<any>}
   */
  async function requestJson(method, path, opts = {}) {
    /** @type {Record<string, string>} */
    const headers = { Accept: "application/json" };
    if (opts.body !== undefined) headers["Content-Type"] = "application/json";
    if (opts.csrf) {
      const tok = getCsrf();
      if (tok) headers["X-Exert-Csrf"] = tok;
    }

    let res;
    try {
      res = await fetch(path, {
        method,
        headers,
        credentials: "same-origin",
        signal: opts.signal,
        body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
      });
    } catch (err) {
      if (err instanceof Error && err.name === "AbortError") throw err;
      throw new ExertClientError(
        `${method} ${path} network failure: ${err instanceof Error ? err.message : String(err)}`,
        { status: 0, code: "E_NETWORK", method, path },
      );
    }

    const text = await res.text();
    let parsed;
    try {
      parsed = text ? JSON.parse(text) : {};
    } catch {
      throw new ExertClientError(`${method} ${path} returned non-JSON (${res.status})`, {
        status: res.status,
        code: "E_BAD_RESPONSE",
        method,
        path,
      });
    }

    if (!res.ok) {
      const errs = Array.isArray(parsed?.errors) ? parsed.errors : [];
      const first = errs[0];
      const msg = first?.msg?.join("; ") || `${method} ${path} failed (${res.status})`;
      throw new ExertClientError(msg, {
        status: res.status,
        code: typeof first?.code === "string" ? first.code : `HTTP_${res.status}`,
        method,
        path,
        hint: typeof first?.hint === "string" ? first.hint : null,
        errors: errs,
      });
    }
    return parsed;
  }

  return {
    /** @param {AbortSignal} [signal] @returns {Promise<AdminMeData>} */
    async getMe(signal) {
      const env = await requestJson("GET", "/admin/me", { signal });
      return env.data;
    },

    /** @param {string} actor @param {string} password @param {AbortSignal} [signal] */
    async login(actor, password, signal) {
      const env = await requestJson("POST", "/admin/login", {
        body: { actor, password },
        signal,
      });
      return env.data;
    },

    /** @param {AbortSignal} [signal] */
    async logout(signal) {
      await requestJson("POST", "/admin/logout", { signal });
    },

    /** @param {AbortSignal} [signal] @returns {Promise<AdminCanonData>} */
    async getCanon(signal) {
      const env = await requestJson("GET", "/admin/canon", { signal });
      return env.data;
    },

    /** @param {{ fingerprint: string, file?: string, content: string }} payload @param {AbortSignal} [signal] */
    async saveCanon(payload, signal) {
      const env = await requestJson("POST", "/admin/save", {
        body: payload,
        csrf: true,
        signal,
      });
      return env.data;
    },

    /** @param {{ targets?: string[], filters?: string[], facts?: Record<string, unknown>, jobs?: number }} payload @param {AbortSignal} [signal] */
    async runCheck(payload, signal) {
      return requestJson("POST", "/admin/check", { body: payload, csrf: true, signal });
    },

    /** @param {{ state: string, event?: string, facts?: Record<string, unknown> }} payload @param {AbortSignal} [signal] */
    async runProbe(payload, signal) {
      return requestJson("POST", "/admin/probe", { body: payload, signal });
    },

    /** @param {{ state: string, event: string, facts?: Record<string, unknown>, dry_run?: boolean }} payload @param {AbortSignal} [signal] */
    async runStep(payload, signal) {
      return requestJson("POST", "/admin/step", { body: payload, csrf: true, signal });
    },

    /** @param {string} [dir] @param {AbortSignal} [signal] */
    async listFs(dir = "", signal, showAll = false) {
      const params = new URLSearchParams();
      if (dir) params.set("dir", dir);
      if (showAll) params.set("all", "1");
      const qs = params.toString();
      return (await requestJson("GET", `/admin/fs${qs ? `?${qs}` : ""}`, { signal })).data;
    },

    /** @param {number} [limit] @param {AbortSignal} [signal] @returns {Promise<OtelBufferData>} */
    async getOtelBuffer(limit = 200, signal) {
      const env = await requestJson("GET", `/admin/otel/buffer?limit=${limit}`, { signal });
      return env.data;
    },

    /** @param {string} method @param {Record<string, unknown>} [params] @param {AbortSignal} [signal] */
    async mcpRpc(method, params = {}, signal) {
      const id = Date.now() + Math.floor(Math.random() * 1000);
      return requestJson("POST", "/mcp", {
        body: { jsonrpc: "2.0", id, method, params },
        signal,
      });
    },
  };
}
