import { useEffect, useState } from "react";
import { api, type PastCar, type View } from "./api";

/** More than this is found by searching. */
const SHOWN = 100;

const when = (ms: number | null) =>
  ms === null ? "—" : new Date(ms).toLocaleString("ro-RO", { dateStyle: "short", timeStyle: "short" });

/** "X-123456" is found by "x123456" too. */
const plain = (text: string | null) => (text ?? "").toLowerCase().replace(/[^a-z0-9]/g, "");

export function History({ view }: { view: View }) {
  const [cars, setCars] = useState<PastCar[] | null>(null);
  const [search, setSearch] = useState("");
  const [deleting, setDeleting] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const show = (call: Promise<PastCar[]>) =>
    void call.then(
      (next) => {
        setCars(next);
        setDeleting(null);
        setError(null);
      },
      (e) => setError(String(e)),
    );
  useEffect(() => show(api.history()), [view.historyChanges]);

  const wanted = plain(search);
  const found = (cars ?? []).filter((car) => [car.vin, car.civ, car.code].some((text) => plain(text).includes(wanted)));

  return (
    <section className="flex min-h-0 flex-1 flex-col gap-1.5">
      <input
        className="w-full rounded border border-slate-300 bg-white px-2 py-1"
        aria-label="Caută în istoric"
        placeholder="Caută după VIN, CIV sau cod"
        spellCheck={false}
        value={search}
        onChange={(e) => setSearch(e.target.value)}
      />
      {error && (
        <p role="alert" className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">
          {error}
        </p>
      )}
      <ul className="flex flex-1 flex-col gap-1.5 overflow-y-auto">
        {found.slice(0, SHOWN).map((car) => (
          <li key={car.id} className="flex items-start gap-2 rounded-md border border-slate-200 bg-white px-2 py-1.5">
            <div className="min-w-0 flex-1 text-xs text-slate-700 select-text">
              <p className="text-sm font-semibold break-all text-slate-900">{car.vin}</p>
              <p>CIV {car.civ ?? "—"}</p>
              <p>Identificare: {when(car.identifiedAt)}</p>
              <p>
                ITP: {when(car.itpAt)}
                {car.code && ` · ${car.code}`}
              </p>
            </div>
            <button
              className={`rounded px-1.5 text-xs ${deleting === car.id ? "bg-red-100 text-red-800" : "text-slate-600 hover:bg-slate-200"}`}
              onClick={() => (deleting === car.id ? show(api.deleteHistory(car.id)) : setDeleting(car.id))}
            >
              {deleting === car.id ? "Sigur?" : "Șterge"}
            </button>
          </li>
        ))}
        {cars && found.length === 0 && (
          <li className="px-2 py-6 text-center text-slate-600">
            {cars.length ? "Nicio mașină găsită." : "Mașinile apar aici după salvarea identificării."}
          </li>
        )}
      </ul>
      {cars && (
        <p className="text-xs text-slate-600">
          {found.length > SHOWN
            ? `Primele ${SHOWN} din ${found.length}. Căutați pentru restul.`
            : `Total: ${found.length}`}
        </p>
      )}
    </section>
  );
}
