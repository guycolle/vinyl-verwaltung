/** Error with the code from the backend. `messages.ts` translates it. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  /** The rejected input field, if the code is `invalid`. */
  readonly field: string | undefined;

  constructor(status: number, code: string, field?: string) {
    super(code);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.field = field;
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
    throw await errorFrom(response);
  }
  return (response.status === 204 ? undefined : await response.json()) as T;
}

async function errorFrom(response: Response): Promise<ApiError> {
  try {
    const { code, field } = (await response.json()) as { code?: string; field?: string };
    return new ApiError(response.status, code ?? "unknown", field);
  } catch {
    // For example an HTML error page of the reverse proxy.
    return new ApiError(response.status, "unknown");
  }
}
