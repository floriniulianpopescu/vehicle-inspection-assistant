// Prints the saved cars (VIN, CIV, dates, transaction code) from the encrypted cars.db.
//   bun tools/show-cars.ts
// Works only on the same PC, for the Windows user who runs the assistant: Windows holds the key.
//   bun tools/show-cars.ts "E:\copie\masini-ITP.backup"
// Reads the backup instead, on any PC, and asks for its password.
// Only reads; nothing is written to disk.
import { Database } from "bun:sqlite";
import { createDecipheriv, scryptSync } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";

type Row = { vin: string; civ: string | null; identifiedAt: number | null; itpAt: number | null; code: string | null };

/** The password-protected copy. Opens on any PC. */
function fromBackup(path: string): Row[] {
  const sealed = JSON.parse(readFileSync(path, "utf8"));
  const password = prompt("Parola copiei:") ?? "";
  const bytes = (text: string) => Buffer.from(text, "base64");
  const N = 2 ** sealed.log_n;
  const key = scryptSync(password, bytes(sealed.salt), 32, { N, r: 8, p: 1, maxmem: 256 * N * 8 });
  const data = bytes(sealed.data);
  const cipher = createDecipheriv("aes-256-gcm", key, bytes(sealed.nonce));
  cipher.setAuthTag(data.subarray(-16));
  try {
    return JSON.parse(Buffer.concat([cipher.update(data.subarray(0, -16)), cipher.final()]).toString("utf8"));
  } catch {
    console.error("Parola nu este bună sau fișierul este deteriorat.");
    process.exit(1);
  }
}

/** The assistant's own database. */
function fromDatabase(): Row[] {
  const file = join(process.env.LOCALAPPDATA ?? "", "VehicleInspectionAssistant", "cars.db");
  const db = new Database(file, { readonly: true });
  const rows = db.query("SELECT data FROM history ORDER BY id DESC").all() as { data: Uint8Array }[];
  db.close();

  // One base64 line in, one out; empty if it belongs to another Windows user.
  const decrypt = `
  Add-Type -AssemblyName System.Security
  while ($line = [Console]::In.ReadLine()) {
    try {
      $data = [Convert]::FromBase64String($line)
      $plain = [Security.Cryptography.ProtectedData]::Unprotect($data, $null, 'CurrentUser')
      [Console]::Out.WriteLine([Convert]::ToBase64String($plain))
    } catch { [Console]::Out.WriteLine('') }
  }`;
  const shell = Bun.spawnSync(
    [
      "powershell",
      "-NoProfile",
      "-NonInteractive",
      "-EncodedCommand",
      Buffer.from(decrypt, "utf16le").toString("base64"),
    ],
    { stdin: Buffer.from(rows.map((row) => Buffer.from(row.data).toString("base64") + "\r\n").join("")) },
  );
  if (!shell.success) throw new Error(`PowerShell: ${shell.stderr}`);
  const lines = shell.stdout.toString().split(/\r?\n/).slice(0, rows.length);
  const unreadable = rows.length - lines.filter(Boolean).length;
  if (unreadable) console.error(`${unreadable} mașini nu pot fi decriptate de acest utilizator Windows.`);
  return lines.filter(Boolean).map((line) => JSON.parse(Buffer.from(line, "base64").toString("utf8")));
}

const backup = process.argv[2];
const last = (car: Row) => Math.max(car.identifiedAt ?? 0, car.itpAt ?? 0);
const cars = (backup ? fromBackup(backup) : fromDatabase()).sort((a, b) => last(b) - last(a));

const when = (ms: number | null) =>
  ms === null ? "-" : new Date(ms).toLocaleString("ro-RO", { dateStyle: "short", timeStyle: "short" });
console.log(["VIN", "CIV", "Identificare", "ITP", "Cod"].join("\t"));
for (const car of cars) {
  console.log([car.vin, car.civ ?? "-", when(car.identifiedAt), when(car.itpAt), car.code ?? "-"].join("\t"));
}
console.log(`\nTotal: ${cars.length}`);
