/** Error with the code from the backend. `messages.ts` translates it. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string) {
    super(code);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

let csrfToken = "";

export function setCsrfToken(token: string) {
  csrfToken = token;
}

type Method = "GET" | "POST" | "PUT" | "DELETE";

/** Calls the backend. `FormData` is sent as is, everything else as JSON. */
export async function request<T>(
  method: Method,
  path: string,
  options: { body?: unknown; signal?: AbortSignal } = {},
): Promise<T> {
  const { body, signal } = options;
  const headers = new Headers({ Accept: "application/json" });
  if (method !== "GET") {
    headers.set("X-CSRF-Token", csrfToken);
  }
  const init: RequestInit = { method, headers };
  if (signal) {
    init.signal = signal;
  }
  if (body instanceof FormData) {
    init.body = body;
  } else if (body !== undefined) {
    headers.set("Content-Type", "application/json");
    init.body = JSON.stringify(body);
  }

  let response: Response;
  try {
    response = await fetch(path, init);
  } catch (error) {
    if (signal?.aborted) {
      throw error;
    }
    throw new ApiError(0, "offline");
  }
  if (!response.ok) {
    throw new ApiError(response.status, await errorCode(response));
  }
  return (response.status === 204 ? undefined : await response.json()) as T;
}

async function errorCode(response: Response): Promise<string> {
  try {
    const body = (await response.json()) as { code?: unknown };
    return typeof body.code === "string" ? body.code : "unknown";
  } catch {
    // For example an HTML error page of the reverse proxy.
    return "unknown";
  }
}
