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

/** A diagnosis report from the tablet, waiting for the folder of its car. */
export type Scan = {
  /** The time of the scan: 2026-12-18_18-10-17. */
  id: string;
  vin: string | null;
  pages: number;
};

export type View = {
  /** An Identificare was started for a car that already has an ITP. Dates as 19.12.2026. */
  alert: { vin: string; itp: string; again: string } | null;
  scans: Scan[];
  /** The phone and the tablet. */
  link: { paired: boolean; lastSeen: number | null; problem: string | null };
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
  /** The password-protected copy of the history. */
  backup: {
    folder: string | null;
    hasPassword: boolean;
    savedAt: number | null;
    cars: number;
    problem: string | null;
    news: string | null;
  };
};

export const api = {
  state: () => invoke<View>("get_state"),
  /** The small window, this high, or with null the full one. */
  resize: (height: number | null) => invoke<void>("resize", { height }),
  remove: (id: number) => invoke<View>("remove_car", { id }),
  watch: (enabled: boolean) => invoke<View>("set_watching", { enabled }),
  report: (enabled: boolean) => invoke<View>("set_reporting", { enabled }),
  /** An empty password keeps the one already saved. */
  saveProfile: (profile: Profile, password: string, stationPassword: string) =>
    invoke<View>("save_profile", { profile, password, stationPassword }),
  deleteProfile: (id: number) => invoke<View>("delete_profile", { id }),
  choosePhotosRoot: () => invoke<View>("choose_photos_root"),
  chooseBackupFolder: () => invoke<View>("choose_backup_folder"),
  setBackupPassword: (password: string) => invoke<View>("set_backup_password", { password }),
  /** The rows of the QR code; # is dark. A fresh one shuts out the devices connected before. */
  pairingCode: (fresh: boolean) => invoke<string[]>("pairing_code", { fresh }),
  setScanVin: (id: string, vin: string) => invoke<View>("set_scan_vin", { id, vin }),
  closeAlert: () => invoke<void>("close_alert"),
  login: (id: number) => invoke<View>("run_login", { id }),
  onState: (handler: (view: View) => void) => listen<View>("state", (e) => handler(e.payload)),
};
