import { useState } from "react";
import { api, type Scan, type View } from "./api";

/** "2026-12-18_18-10-17" as "18.12, 18:10". */
const scanTime = (id: string) => `${id.slice(8, 10)}.${id.slice(5, 7)}, ${id.slice(11, 13)}:${id.slice(14, 16)}`;

function ScanRow({ scan, run }: { scan: Scan; run: (call: Promise<View>) => void }) {
  const [vin, setVin] = useState(scan.vin ?? "");
  const typed = vin.trim().toUpperCase();

  return (
    <li>
      <p className={scan.vin ? "" : "font-semibold text-amber-900"}>
        {scanTime(scan.id)} · {scan.pages === 1 ? "1 pagină" : `${scan.pages} pagini`}
        {!scan.vin && " · fără VIN valid, scrieți-l:"}
      </p>
      <form
        className="mt-0.5 flex gap-1"
        onSubmit={(e) => {
          e.preventDefault();
          run(api.setScanVin(scan.id, typed));
        }}
      >
        <input
          aria-label={`VIN pentru raportul din ${scanTime(scan.id)}`}
          className="min-w-0 flex-1 rounded border border-slate-300 px-1.5 py-0.5 uppercase"
          maxLength={17}
          spellCheck={false}
          value={vin}
          onChange={(e) => setVin(e.target.value)}
        />
        <button
          className="rounded border border-slate-300 bg-white px-2 hover:bg-slate-100 disabled:opacity-50"
          disabled={typed.length !== 17 || typed === scan.vin}
        >
          Salvează
        </button>
      </form>
    </li>
  );
}

/** The diagnosis reports waiting for their car. Open by itself only if a VIN must be typed. */
export function Scans({ scans, run }: { scans: Scan[]; run: (call: Promise<View>) => void }) {
  if (scans.length === 0) return null;
  const missing = scans.filter((scan) => !scan.vin).length;
  return (
    <details
      key={missing > 0 ? "missing" : "waiting"}
      open={missing > 0}
      className={`rounded border px-2 py-1.5 text-xs ${missing > 0 ? "border-amber-400 bg-amber-50" : "border-slate-200 bg-white"}`}
    >
      <summary className="cursor-pointer font-semibold">Diagnoze în așteptare ({scans.length})</summary>
      <ul className="mt-1 max-h-40 space-y-1.5 overflow-y-auto">
        {scans.map((scan) => (
          <ScanRow key={scan.id} scan={scan} run={run} />
        ))}
      </ul>
    </details>
  );
}
