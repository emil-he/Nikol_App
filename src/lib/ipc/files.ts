import { call } from "./client";

/**
 * File access goes through Rust-side dialogs (review L3): the backend shows the
 * native picker and returns opaque, single-use grant tokens. The renderer never
 * sends a filesystem path to a command.
 */
export interface GrantedFile {
  token: string;
  /** File name only, for display. */
  name: string;
}

export type OpenKind = "import" | "import_one" | "backup";
export type SaveKind = "backup" | "markdown" | "ics" | "csv";

export const filesApi = {
  /** Native open dialog; empty when cancelled. */
  pickOpen: (kind: OpenKind, title?: string) => call<GrantedFile[]>("file_pick_open", { kind, title: title ?? null }),
  /** Native save dialog; null when cancelled. */
  pickSave: (kind: SaveKind, defaultName: string) => call<GrantedFile | null>("file_pick_save", { kind, defaultName }),
};

/** Event emitted by Rust when files are dropped on the window: import grants. */
export const FILES_DROPPED_EVENT = "files://dropped";
