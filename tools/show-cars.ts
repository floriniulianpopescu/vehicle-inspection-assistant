// Prints the saved cars (VIN, CIV, dates, transaction code) from the encrypted cars.db.
//   bun tools/show-cars.ts
// Works only on the same PC, for the Windows user who runs the assistant: Windows holds the key.
// Only reads; nothing is written to disk.
import { Database } from "bun:sqlite";
import { join } from "node:path";

type Row = { vin: string; civ: string | null; identifiedAt: number | null; itpAt: number | null; code: string | null };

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

const when = (ms: number | null) =>
  ms === null ? "-" : new Date(ms).toLocaleString("ro-RO", { dateStyle: "short", timeStyle: "short" });
console.log(["VIN", "CIV", "Identificare", "ITP", "Cod"].join("\t"));
for (const line of lines.filter(Boolean)) {
  const car: Row = JSON.parse(Buffer.from(line, "base64").toString("utf8"));
  console.log([car.vin, car.civ ?? "-", when(car.identifiedAt), when(car.itpAt), car.code ?? "-"].join("\t"));
}
const unreadable = rows.length - lines.filter(Boolean).length;
console.log(
  `\nTotal: ${rows.length}${unreadable ? `, din care ${unreadable} nu pot fi decriptate de acest utilizator` : ""}`,
);
