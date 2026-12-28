import { vi } from "vitest";

export type Call = { method: string; path: string; body: unknown; headers: Headers };
type Reply = { status?: number; json?: unknown };
type Handler = Reply | ((call: Call) => Reply | Promise<Reply>);

/**
 * Replaces `fetch`. Keys are «METHOD /path» without the query string.
 * Calls without a handler fail the test.
 */
export function mockBackend(handlers: Record<string, Handler>): Call[] {
  const calls: Call[] = [];
  vi.stubGlobal("fetch", async (path: string, init: RequestInit) => {
    const method = init.method ?? "GET";
    const body: unknown = typeof init.body === "string" ? JSON.parse(init.body) : init.body;
    const call = { method, path, body, headers: new Headers(init.headers) };
    calls.push(call);
    const handler = handlers[`${method} ${path.split("?")[0] ?? ""}`];
    if (!handler) {
      throw new Error(`unexpected request: ${method} ${path}`);
    }
    const { status = 200, json } = typeof handler === "function" ? await handler(call) : handler;
    return new Response(json === undefined ? null : JSON.stringify(json), { status });
  });
  return calls;
}

/** Bodies of the requests for «METHOD /path». */
export function bodies(calls: Call[], key: string): unknown[] {
  return calls.filter(({ method, path }) => key === `${method} ${path.split("?")[0] ?? ""}`).map(({ body }) => body);
}

export const anna = { display_name: "Anna Muster", email: "anna@example.com", csrf_token: "token-a" };
