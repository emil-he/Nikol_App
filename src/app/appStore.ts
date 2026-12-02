import { create } from "zustand";
import type { BootstrapInfo, Settings } from "@/lib/ipc/types";

/** Ephemeral UI state + bootstrap info. Persisted data lives in the backend. */
interface AppStore {
  boot: BootstrapInfo | null;
  settings: Settings | null;
  setBoot: (b: BootstrapInfo) => void;
  setSettings: (s: Settings) => void;
  /** Focus mode (practice) collapses the sidebar temporarily without changing the saved preference. */
  focusMode: boolean;
  setFocusMode: (v: boolean) => void;
}

export const useApp = create<AppStore>((set) => ({
  boot: null,
  settings: null,
  setBoot: (b) => set({ boot: b, settings: b.settings }),
  setSettings: (s) => set({ settings: s }),
  focusMode: false,
  setFocusMode: (v) => set({ focusMode: v }),
}));

export function useSettings(): Settings {
  const s = useApp((st) => st.settings);
  if (!s) throw new Error("settings not loaded");
  return s;
}

export function useTimezone(): string {
  return useApp((st) => st.settings?.timezone ?? Intl.DateTimeFormat().resolvedOptions().timeZone);
}
