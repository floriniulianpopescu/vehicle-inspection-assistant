import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type Car, type View } from "./api";
import { Configure, keyLabel } from "./Configure";

const STATUS: Record<View["status"], { text: string; dot: string }> = {
  paused: { text: "Urmărirea SIRAR este oprită", dot: "bg-slate-400" },
  notRunning: { text: "SIRAR nu este deschis", dot: "bg-slate-400" },
  reading: { text: "Urmăresc SIRAR", dot: "bg-emerald-500" },
  unreadable: { text: "Nu pot citi SIRAR. Mașinile nu apar în listă.", dot: "bg-amber-500" },
};

const VERDICT = {
  good: { word: "Bun", color: "text-slate-700" },
  unsure: { word: "Verificați", color: "text-amber-800" },
  bad: { word: "Respins", color: "text-red-700" },
};

const clock = (ms: number) => {
  const date = new Date(ms);
  const time = date.toLocaleTimeString("ro-RO", { hour: "2-digit", minute: "2-digit" });
  if (date.toDateString() === new Date().toDateString()) return time;
  return `${date.toLocaleDateString("ro-RO", { day: "2-digit", month: "2-digit" })}, ${time}`;
};

function countdown(ms: number) {
  const seconds = Math.ceil(ms / 1000);
  return `${String(Math.floor(seconds / 60)).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
}

function CarRow({ car, now, run }: { car: Car; now: number; run: (call: Promise<View>) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const done = car.doneAt !== null;
  const ready = !done && car.readyAt <= now;
  const hint = car.chassisEnd ? `Serie …${car.chassisEnd}` : "Nr. înmatriculare";

  const save = () => {
    if (draft !== null && draft.trim().toUpperCase() !== car.label) run(api.rename(car.id, draft));
    setDraft(null);
  };

  return (
    <li
      className={`flex items-center gap-2 rounded-md border px-2 py-1.5 ${
        ready ? "border-emerald-600 bg-emerald-50" : "border-slate-200 bg-white"
      } ${done ? "opacity-60" : ""}`}
    >
      <div className="min-w-0 flex-1">
        <input
          aria-label="Nume mașină"
          className="w-full rounded bg-transparent px-1 font-semibold uppercase outline-none placeholder:font-normal placeholder:normal-case placeholder:text-slate-500 focus:bg-slate-100"
          value={draft ?? car.label}
          placeholder={hint}
          maxLength={30}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={save}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <p className="truncate px-1 text-xs text-slate-600">
          {done
            ? "ITP salvat"
            : ready
              ? `Disponibilă din ${clock(car.readyAt)}`
              : `Disponibilă la ${clock(car.readyAt)}`}
          {car.label && car.chassisEnd ? `, serie …${car.chassisEnd}` : ""}
        </p>
      </div>
      {!done && (
        <span className={`text-xl font-semibold tabular-nums ${ready ? "text-emerald-700" : "text-slate-800"}`}>
          {ready ? "ITP" : countdown(car.readyAt - now)}
        </span>
      )}
      <button
        aria-label="Scoate din listă"
        title="Scoate din listă"
        className="size-7 rounded text-lg leading-none text-slate-500 hover:bg-slate-200"
        onClick={() => run(api.remove(car.id))}
      >
        ×
      </button>
    </li>
  );
}

/** Only the timers: as high as the cars waiting, up to three. The rest scroll. */
function Compact({
  view,
  problem,
  now,
  onExpand,
}: {
  view: View;
  problem: string | null;
  now: number;
  onExpand: () => void;
}) {
  const box = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const fit = () => void api.resize(Math.ceil(element.getBoundingClientRect().height)).catch(() => {});
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const cars = view.cars.filter((car) => car.doneAt === null).sort((a, b) => a.readyAt - b.readyAt);
  const { note, checks } = view;
  const bad = checks.find((check) => check.verdict === "bad");
  const unsure = checks.find((check) => check.verdict === "unsure");
  // One line, so the most important thing wins.
  const [text, color] = problem
    ? [problem, "text-red-700"]
    : bad
      ? [`Respins: ${bad.text}`, "text-red-700"]
      : note?.failed || note?.running
        ? [note.text, note.failed ? "text-amber-800" : "text-slate-700"]
        : unsure
          ? [`Verificați: ${unsure.text}`, "text-amber-800"]
          : [note?.text ?? STATUS[view.status].text, "text-slate-700"];

  return (
    <main ref={box} className="flex flex-col gap-1 bg-slate-50 p-1 text-sm text-slate-900">
      <header className="flex h-6 items-center gap-1.5 pl-1">
        <span
          title={STATUS[view.status].text}
          className={`size-2.5 shrink-0 rounded-full ${STATUS[view.status].dot}`}
        />
        <span title={text} className={`min-w-0 flex-1 truncate text-xs ${color}`}>
          {text}
        </span>
        <button
          className="h-6 rounded border border-slate-300 bg-white px-1.5 text-xs hover:bg-slate-100"
          onClick={onExpand}
        >
          Extinde
        </button>
      </header>
      <ul className="flex max-h-[7.25rem] flex-col gap-1 overflow-y-auto">
        {cars.map((car) => {
          const ready = car.readyAt <= now;
          return (
            <li
              key={car.id}
              className={`flex h-9 shrink-0 items-center gap-2 rounded-md border px-2 ${
                ready ? "border-emerald-600 bg-emerald-50" : "border-slate-200 bg-white"
              }`}
            >
              <span className="min-w-0 flex-1 truncate font-semibold">
                {car.label || (car.chassisEnd ? `…${car.chassisEnd}` : "Mașină")}
              </span>
              <span className={`text-lg font-semibold tabular-nums ${ready ? "text-emerald-700" : "text-slate-800"}`}>
                {ready ? "ITP" : countdown(car.readyAt - now)}
              </span>
            </li>
          );
        })}
        {cars.length === 0 && (
          <li className="flex h-9 shrink-0 items-center px-2 text-xs text-slate-600">Nicio mașină în așteptare</li>
        )}
      </ul>
    </main>
  );
}

export default function App() {
  const [view, setView] = useState<View | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<"cars" | "configure">("cars");
  const [now, setNow] = useState(Date.now);
  // Every start is with the full window.
  const [compact, setCompact] = useState(false);

  const run = (call: Promise<View>) =>
    void call.then(
      (next) => {
        setView(next);
        setError(null);
      },
      (e) => setError(String(e)),
    );

  useEffect(() => {
    // Listen first, so nothing is missed between the two.
    const listening = api.onState(setView);
    listening.then(
      () => run(api.state()),
      (e) => setError(String(e)),
    );
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => {
      clearInterval(timer);
      void listening.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!compact) void api.resize(null).catch(() => {});
  }, [compact]);

  if (!view) return <p className="p-3 text-sm text-slate-600">{error ?? "Se încarcă…"}</p>;

  const cars = [...view.cars].sort(
    (a, b) => Number(a.doneAt !== null) - Number(b.doneAt !== null) || a.readyAt - b.readyAt,
  );
  const problem = error ?? view.saveError;

  if (compact) return <Compact view={view} problem={problem} now={now} onExpand={() => setCompact(false)} />;

  return (
    <main className="flex h-screen flex-col gap-2 bg-slate-50 p-2 text-sm text-slate-900">
      <header className="flex items-center gap-2">
        <span className={`size-2.5 shrink-0 rounded-full ${STATUS[view.status].dot}`} />
        <span className="flex-1 text-xs">{STATUS[view.status].text}</span>
        <button
          className="rounded border border-slate-300 bg-white px-2 py-1 text-xs hover:bg-slate-100"
          onClick={() => run(api.watch(!view.watching))}
        >
          {view.watching ? "Oprește" : "Pornește"}
        </button>
        <button
          className="rounded border border-slate-300 bg-white px-2 py-1 text-xs hover:bg-slate-100"
          title="Fereastră mică, doar cu cronometrele"
          onClick={() => setCompact(true)}
        >
          Restrânge
        </button>
      </header>

      <nav className="flex gap-1 border-b border-slate-300">
        {(
          [
            ["cars", "Mașini"],
            ["configure", "Configurare"],
          ] as const
        ).map(([id, text]) => (
          <button
            key={id}
            aria-current={tab === id}
            className="-mb-px border-b-2 border-transparent px-2 py-1 text-slate-600 hover:text-slate-900 aria-[current=true]:border-slate-800 aria-[current=true]:font-semibold aria-[current=true]:text-slate-900"
            onClick={() => setTab(id)}
          >
            {text}
          </button>
        ))}
      </nav>

      {problem && <p className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">Eroare: {problem}</p>}

      {view.blockedKeys.length > 0 && (
        <p className="rounded bg-amber-100 px-2 py-1 text-xs text-amber-900">
          Folosite de alt program: {view.blockedKeys.map(keyLabel).join(", ")}. Opriți scripturile vechi sau alegeți
          alte taste.
        </p>
      )}

      {tab === "configure" ? (
        <Configure view={view} onChange={setView} />
      ) : (
        <>
          {view.profiles.length > 0 && (
            <div className="grid grid-cols-2 gap-1.5">
              {view.profiles.map((profile) => (
                <button
                  key={profile.id}
                  disabled={view.note?.running}
                  className="flex items-center justify-between gap-2 rounded border border-slate-300 bg-white px-2 py-1.5 text-left hover:bg-slate-100 disabled:opacity-50"
                  onClick={() => run(api.login(profile.id))}
                >
                  <span className="truncate font-medium">{profile.name}</span>
                  <span className="shrink-0 text-xs text-slate-600">{keyLabel(profile.hotkey)}</span>
                </button>
              ))}
            </div>
          )}
          {view.note && (
            <p
              className={`rounded px-2 py-1 text-xs ${view.note.failed ? "bg-amber-100 text-amber-900" : "bg-slate-200"}`}
            >
              {view.note.text}
            </p>
          )}

          {view.windows.length > 0 && (
            <section className="rounded border border-slate-200 bg-white px-2 py-1.5 text-xs">
              <h2 className="font-semibold">Ferestre SIRAR ({view.windows.length})</h2>
              <ul className="mt-0.5 space-y-0.5 text-slate-700">
                {view.windows.map((window) => (
                  <li key={window.id} className={window.active ? "font-semibold text-slate-900" : ""}>
                    {window.text}
                    {window.active && " (activă)"}
                  </li>
                ))}
              </ul>
            </section>
          )}

          {view.checks.length > 0 && (
            <section className="rounded border border-slate-200 bg-white px-2 py-1.5 text-xs">
              <h2 className="font-semibold">Limite RNTR 1</h2>
              <ul className="mt-0.5 space-y-0.5">
                {view.checks.map((check) => (
                  <li key={check.text} className={`flex gap-1.5 ${VERDICT[check.verdict].color}`}>
                    <span className="w-14 shrink-0 font-semibold">{VERDICT[check.verdict].word}</span>
                    {check.text}
                  </li>
                ))}
              </ul>
            </section>
          )}

          <ul className="flex flex-1 flex-col gap-1.5 overflow-y-auto">
            {cars.map((car) => (
              <CarRow key={car.id} car={car} now={now} run={run} />
            ))}
            {cars.length === 0 && (
              <li className="px-2 py-6 text-center text-slate-600">
                Nicio mașină în așteptare. Mașinile apar aici după salvarea identificării.
              </li>
            )}
          </ul>

          <details className="text-xs text-slate-700">
            <summary className="cursor-pointer">Diagnostic</summary>
            <label className="mt-1 flex items-center gap-2">
              <input type="checkbox" checked={view.reporting} onChange={(e) => run(api.report(e.target.checked))} />
              Salvează structura ecranelor SIRAR ({view.reports})
            </label>
            <p className="mt-1 break-all text-slate-600 select-text">
              Fără valori din câmpuri; textele necunoscute sunt mascate. Dosar: {view.reportsDir}
            </p>
          </details>
        </>
      )}
    </main>
  );
}
