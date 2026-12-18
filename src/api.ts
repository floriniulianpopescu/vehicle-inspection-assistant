import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Car = {
  id: number;
  label: string;
  chassisEnd: string | null;
  readyAt: number;
  alerted: boolean;
  doneAt: number | null;
};

export type View = {
  cars: Car[];
  status: "paused" | "waiting" | "reading" | "unreadable";
  watching: boolean;
  reporting: boolean;
  reports: number;
  reportsDir: string;
  saveError: string | null;
};

export const api = {
  state: () => invoke<View>("get_state"),
  add: (label: string) => invoke<View>("add_car", { label }),
  rename: (id: number, label: string) => invoke<View>("rename_car", { id, label }),
  remove: (id: number) => invoke<View>("remove_car", { id }),
  watch: (enabled: boolean) => invoke<View>("set_watching", { enabled }),
  report: (enabled: boolean) => invoke<View>("set_reporting", { enabled }),
  onState: (handler: (view: View) => void) => listen<View>("state", (e) => handler(e.payload)),
};
