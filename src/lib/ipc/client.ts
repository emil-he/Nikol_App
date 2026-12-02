import { invoke } from "@tauri-apps/api/core";

/** Error codes returned by Rust commands (spec §15). Keep in sync with `src-tauri/src/error.rs`. */
export type IpcErrorCode =
  | "auth_required"
  | "permission_denied"
  | "quota_exhausted"
  | "not_eligible"
  | "offline"
  | "invalid_input"
  | "not_found"
  | "conflict"
  | "stale_revision"
  | "source_insufficient"
  | "provider_error"
  | "storage_error"
  | "cancelled"
  | "internal";

export class IpcError extends Error {
  readonly code: IpcErrorCode;
  readonly retryable: boolean;
  readonly correlationId: string;
  readonly details?: unknown;

  constructor(code: IpcErrorCode, message: string, retryable: boolean, correlationId: string, details?: unknown) {
    super(message);
    this.name = "IpcError";
    this.code = code;
    this.retryable = retryable;
    this.correlationId = correlationId;
    this.details = details;
  }
}

function toIpcError(e: unknown): IpcError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const o = e as { code: IpcErrorCode; message: string; retryable?: boolean; correlationId?: string; details?: unknown };
    return new IpcError(o.code, o.message, !!o.retryable, o.correlationId ?? "", o.details);
  }
  const message = typeof e === "string" ? e : e instanceof Error ? e.message : "Something went wrong.";
  return new IpcError("internal", message, false, "");
}

/** Invoke a typed backend command. Rejects with `IpcError`. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    throw toIpcError(e);
  }
}

export function isIpcError(e: unknown): e is IpcError {
  return e instanceof IpcError;
}

/** Client-generated idempotency key for retryable mutations. */
export function requestId(): string {
  return crypto.randomUUID();
}
