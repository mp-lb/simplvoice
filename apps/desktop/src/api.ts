// What the Rust side sends and takes: see src/app.rs and
// src/dictation/controller.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const OPENROUTER = "openrouter";
export const ENDPOINT = "endpoint";

export type Config = {
  model: string;
  history: boolean;
  openrouter: {
    speech_model: string | null;
    custom_speech_model: string;
    transcription_model: string;
    cleanup_model: string;
  };
  endpoint: { url: string; model: string };
  cleanup: { enabled: boolean; level: "strict" | "intent" | "clarity"; instructions: string };
};

export type ModelInfo = {
  id: string;
  name: string;
  summary: string;
  size: number;
  downloaded: boolean;
  progress: number | null;
};

export type Status = {
  state: "idle" | "recording" | "transcribing";
  text: string;
  has_model: boolean;
  models: ModelInfo[];
  config: Config;
  keys: Record<string, boolean>;
};

export type HistoryEntry = {
  at_ms: number;
  text?: string;
  error?: string;
  has_recording: boolean;
};

export type History = {
  enabled: boolean;
  entries: HistoryEntry[];
  transcribing: number | null;
  recordings_size: number;
};

export type DictionaryEntry =
  | { word: string }
  | { from: string; to: string; snippet?: boolean };

export type Snapshot = {
  status: Status;
  history: History;
  dictionary: DictionaryEntry[];
};

export type ShortcutInfo = {
  supported: boolean;
  label: string | null;
  conflicts: string[];
};

export type BubbleInfo = { supported: boolean; on: boolean; text: string };

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  setConfig: (config: Config) => invoke<void>("set_config", { config }),
  setKey: (name: string, key: string) => invoke<void>("set_key", { name, key }),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  retranscribe: (atMs: number) => invoke<void>("retranscribe", { atMs }),
  deleteHistoryEntry: (atMs: number) => invoke<void>("delete_history_entry", { atMs }),
  clearHistory: () => invoke<void>("clear_history"),
  freeUpSpace: (beforeMs: number) => invoke<void>("free_up_space", { beforeMs }),
  exportRecording: (atMs: number, path: string) =>
    invoke<void>("export_recording", { atMs, path }),
  saveDictionaryEntry: (replacing: string | null, from: string, to: string, snippet: boolean) =>
    invoke<void>("save_dictionary_entry", { replacing, from, to, snippet }),
  deleteDictionaryEntry: (from: string) => invoke<void>("delete_dictionary_entry", { from }),
  importDictionary: (path: string) => invoke<number>("import_dictionary", { path }),
  exportDictionary: (path: string) => invoke<void>("export_dictionary", { path }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  quit: () => invoke<void>("quit"),
  shortcutInfo: () => invoke<ShortcutInfo>("shortcut_info"),
  setShortcut: (accelerator: string) => invoke<ShortcutInfo>("set_shortcut", { accelerator }),
  clearShortcut: () => invoke<ShortcutInfo>("clear_shortcut"),
  bubbleInfo: () => invoke<BubbleInfo>("bubble_info"),
  setBubble: (on: boolean) => invoke<BubbleInfo>("set_bubble", { on }),
  autostartEnabled: () => invoke<boolean>("autostart_enabled"),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  twelveHourClock: () => invoke<boolean | null>("twelve_hour_clock"),
};

export function on<T>(event: string, handle: (payload: T) => void): () => void {
  const stop = listen<T>(event, (e) => handle(e.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** The phrase an entry matches, which identifies it. */
export const entryFrom = (e: DictionaryEntry) => ("word" in e ? e.word : e.from);
/** What an entry writes. */
export const entryTo = (e: DictionaryEntry) => ("word" in e ? e.word : e.to);

/** Bytes as "300 kB", "652 MB" or "1.6 GB". */
export function formatSize(bytes: number): string {
  if (bytes < 1_000_000) return `${Math.max(1, Math.round(bytes / 1000))} kB`;
  const mb = bytes / 1_000_000;
  return mb >= 1000 ? `${(mb / 1000).toFixed(1)} GB` : `${Math.round(mb)} MB`;
}

/** A failed command's message. */
export const message = (e: unknown) => (typeof e === "string" ? e : String(e));
