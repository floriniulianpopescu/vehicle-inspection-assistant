import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Car = {
  id: number;
  /** As typed in SIRAR, e.g. X-123456. */
  civ: string | null;
  chassisEnd: string | null;
  readyAt: number;
  doneAt: number | null;
};

/** One Identificare and its ITP, from the history. */
export type PastCar = {
  id: number;
  civ: string | null;
  vin: string;
  identifiedAt: number | null;
  itpAt: number | null;
  code: string | null;
};

export type Profile = {
  /** 0 until saved. */
  id: number;
  name: string;
  hotkey: string;
  username: string;
  stationCode: string;
  userCertificate: string;
  stationCertificate: string;
};

export type View = {
  cars: Car[];
  /** Every open SIRAR window and what was recognized in it. */
  windows: { id: number; text: string; active: boolean }[];
  profiles: Profile[];
  /** Names of login buttons without a stamp of the same name in the stamp app. */
  noStamp: string[];
  note: { running: boolean; failed: boolean; text: string } | null;
  checks: { text: string; verdict: "good" | "unsure" | "bad" }[];
  photosRoot: string | null;
  photos: { today: string | null; cars: number; problem: string | null };
  blockedKeys: string[];
  status: "paused" | "notRunning" | "reading" | "unreadable";
  watching: boolean;
  reporting: boolean;
  reports: number;
  reportsDir: string;
  saveError: string | null;
  /** Goes up when the history has changed. */
  historyChanges: number;
};

export const api = {
  state: () => invoke<View>("get_state"),
  /** The small window, this high, or with null the full one. */
  resize: (height: number | null) => invoke<void>("resize", { height }),
  remove: (id: number) => invoke<View>("remove_car", { id }),
  /** Newest first. */
  history: () => invoke<PastCar[]>("get_history"),
  deleteHistory: (id: number) => invoke<PastCar[]>("delete_history", { id }),
  watch: (enabled: boolean) => invoke<View>("set_watching", { enabled }),
  report: (enabled: boolean) => invoke<View>("set_reporting", { enabled }),
  /** An empty password keeps the one already saved. */
  saveProfile: (profile: Profile, password: string, stationPassword: string) =>
    invoke<View>("save_profile", { profile, password, stationPassword }),
  deleteProfile: (id: number) => invoke<View>("delete_profile", { id }),
  choosePhotosRoot: () => invoke<View>("choose_photos_root"),
  login: (id: number) => invoke<View>("run_login", { id }),
  onState: (handler: (view: View) => void) => listen<View>("state", (e) => handler(e.payload)),
};
