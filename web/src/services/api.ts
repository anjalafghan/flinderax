import { noteResponse } from "@/hooks/useOffline";
import { adoptRenewedToken } from "@/services/renew";
import { authHeadersFor, clearSession } from "@/session";
import { errorMessageOf } from "./errors";
import { storageGet } from "@/utils/storage";

// The Rust server serves both the API and this app, so every request is same-origin.

interface ApiResponse<T> {
  data: T;
  status: number;
  statusText: string;
}

const handleUnauthorized = () => {
  clearSession();
  window.location.href = "/auth";
};

// Login and register answer 401 for a wrong password; that is a result for the form to show, not a session expiry.
const isAuthEndpoint = (url: string) =>
  url === "/api/common/login" ||
  url === "/api/common/register" ||
  url === "/api/common/password";

/**
 * A refused request: the server's message, its status for a caller that words some itself, and the
 * parsed body when one matters (a refused slip save is a 422 that carries a FormView). The one class
 * for every request the app makes; joy/api.ts re-exports it, so `instanceof` holds either way.
 */
export class ApiError<T = unknown> extends Error {
  readonly status: number;
  readonly data: T | null;
  constructor(status: number, message: string, data: T | null = null) {
    super(message);
    this.status = status;
    this.data = data;
  }
}

/** The input a 422 names (the `field` of its body), else none. */
export function refusalField(e: unknown): string | null {
  if (!(e instanceof ApiError) || e.status !== 422) return null;
  const f = (e.data as { field?: unknown } | null)?.field;
  return typeof f === "string" ? f : null;
}

/** Whether the server refused a save because it looks like something already here (`code` of its body). */
export function isDuplicate(e: unknown): boolean {
  return e instanceof ApiError && (e.data as { code?: unknown } | null)?.code === "duplicate";
}

type Method = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

/** Extra request options: headers merged over the defaults (an Idempotency-Key, say). */
interface SendOptions {
  headers?: Record<string, string>;
}

/**
 * Sends a request. Always resolves with a Response or rejects with an Error, so callers never hang.
 * A 401 on an authenticated request ends the session and redirects to /auth; the rejection still
 * settles the promise. A 401 on the login/register endpoints just rejects with the server's message.
 */
/** The body of a refusal when it is a JSON object (`{message, field, ...}`), else none. */
function parsedObject(text: string): Record<string, unknown> | null {
  try {
    const v: unknown = JSON.parse(text);
    return v !== null && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

async function send(
  method: Method,
  url: string,
  body?: unknown,
  options?: SendOptions,
): Promise<Response> {
  // A form (a file upload) goes as it is: the browser writes its multipart type and boundary.
  const form = body instanceof FormData;
  const headers: HeadersInit = form ? {} : { "Content-Type": "application/json" };
  const token = storageGet("token");
  Object.assign(headers, authHeadersFor(token), options?.headers);

  const response = await fetch(url, {
    method,
    headers,
    body: body === undefined ? undefined : form ? body : JSON.stringify(body),
  });

  noteResponse(url, response);
  adoptRenewedToken(response);
  if (!response.ok) {
    const errorBody = await response.text().catch(() => "");
    if (response.status === 401 && token && !isAuthEndpoint(url)) {
      handleUnauthorized();
    }
    throw new ApiError(response.status, errorMessageOf(errorBody, response.status), parsedObject(errorBody));
  }
  return response;
}

async function json<T>(
  method: Method,
  url: string,
  body?: unknown,
  options?: SendOptions,
): Promise<ApiResponse<T>> {
  const response = await send(method, url, body, options);
  // A 204 (a delete) has no body.
  const text = response.status === 204 ? "" : await response.text();
  return {
    data: (text ? JSON.parse(text) : undefined) as T,
    status: response.status,
    statusText: response.statusText,
  };
}

const api = {
  get: <T>(url: string) => json<T>("GET", url),
  post: <T>(url: string, body: unknown, options?: SendOptions) =>
    json<T>("POST", url, body, options),
  put: <T>(url: string, body: unknown) => json<T>("PUT", url, body),
  patch: <T>(url: string, body: unknown) => json<T>("PATCH", url, body),
  del: <T = void>(url: string) => json<T>("DELETE", url),
};

export default api;
