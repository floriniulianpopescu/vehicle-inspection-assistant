import { useState } from "react";
import { api, type View } from "./api";

const QUIET = 4;

/** Dark squares as one path, so the code stays sharp at any size. */
function Code({ rows }: { rows: string[] }) {
  const size = rows.length + 2 * QUIET;
  const path = rows
    .flatMap((row, y) => [...row].map((c, x) => (c === "#" ? `M${x + QUIET} ${y + QUIET}h1v1h-1z` : "")))
    .join("");
  return (
    <svg viewBox={`0 0 ${size} ${size}`} role="img" aria-label="Cod QR pentru conectare" className="w-full max-w-64 shrink-0 self-center">
      <rect width={size} height={size} fill="#fff" />
      <path d={path} fill="#000" shapeRendering="crispEdges" />
    </svg>
  );
}

/** Connects the phone and the tablet. */
export function Link({ view, onChange }: { view: View; onChange: (view: View) => void }) {
  const { link } = view;
  const [rows, setRows] = useState<string[] | null>(null);
  const [sure, setSure] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const button = "rounded border border-slate-300 bg-white px-2.5 py-1.5 hover:bg-slate-100";

  const show = (fresh: boolean) =>
    void api.pairingCode(fresh).then(
      (rows) => {
        setRows(rows);
        setSure(false);
        setError(null);
        void api.state().then(onChange);
      },
      (e) => setError(String(e)),
    );

  return (
    <>
      <h2 className="mt-3 font-semibold">Telefonul și tableta</h2>
      <p className="text-xs text-slate-600">
        {!link.paired
          ? "Neconectate. Deschideți aplicația pe telefon sau tabletă și scanați codul QR de aici."
          : link.lastSeen === null
            ? "Conectate. Nu au trimis nimic de la pornirea asistentului."
            : `Ultimul mesaj: ${new Date(link.lastSeen).toLocaleString("ro-RO", { dateStyle: "short", timeStyle: "short" })}`}
      </p>
      {link.problem && <p className="rounded bg-amber-100 px-2 py-1 text-xs text-amber-900">{link.problem}</p>}
      {rows ? (
        <>
          <Code rows={rows} />
          <p className="text-xs text-slate-600">
            Scanați-l din aplicația de pe telefon și de pe tabletă. Nu îl trimiteți altcuiva: cine îl are poate
            trimite date asistentului. Dacă Windows întreabă, permiteți accesul în rețele private.
          </p>
          <button className={button} onClick={() => setRows(null)}>
            Ascunde codul
          </button>
        </>
      ) : (
        <button className={button} onClick={() => show(false)}>
          Arată codul QR
        </button>
      )}
      {link.paired && (
        <button className={button} onClick={() => (sure ? show(true) : setSure(true))}>
          {sure ? "Sigur? Toate dispozitivele trebuie conectate din nou" : "Cod nou"}
        </button>
      )}
      {error && (
        <p role="alert" className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">
          {error}
        </p>
      )}
    </>
  );
}
