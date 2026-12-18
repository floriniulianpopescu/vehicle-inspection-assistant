import { useState, type KeyboardEvent } from "react";
import { api, type Profile, type View } from "./api";
import { Link } from "./Link";

const EMPTY: Profile = {
  id: 0,
  name: "",
  hotkey: "",
  username: "",
  stationCode: "",
  userCertificate: "",
  stationCertificate: "",
};

/** "ctrl+KeyM" as "Ctrl + M". */
export const keyLabel = (hotkey: string) =>
  hotkey
    .split("+")
    .map((part) => part.replace(/^(Key|Digit)/, "").replace("Page", "Pg"))
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" + ");

function readKey(e: KeyboardEvent): string | null {
  if (/^(Control|Alt|Shift|Meta)/.test(e.code)) return null;
  return [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.code].filter(Boolean).join("+");
}

const BOX = "w-full rounded border border-slate-300 bg-white px-2 py-1";

/** The copy of the history that can be opened without this Windows. */
function Backup({ view, onChange }: { view: View; onChange: (view: View) => void }) {
  const { backup } = view;
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [changing, setChanging] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = (call: Promise<View>, after?: () => void) =>
    void call.then(
      (next) => {
        onChange(next);
        setError(null);
        after?.();
      },
      (e) => setError(String(e)),
    );
  const box = (label: string, value: string, set: (value: string) => void) => (
    <label className="block text-xs text-slate-700">
      {label}
      <input
        type="password"
        className={`${BOX} text-sm text-slate-900`}
        value={value}
        autoComplete="new-password"
        onChange={(e) => set(e.target.value)}
      />
    </label>
  );

  return (
    <>
      <h2 className="mt-3 font-semibold">Copia de siguranță</h2>
      <p className="text-xs break-all text-slate-600">
        {backup.folder ?? "VIN-urile și CIV-urile salvate, criptate cu parola dvs. Alegeți un stick sau alt dosar."}
      </p>
      {backup.savedAt !== null && !backup.problem && (
        <p className="text-xs text-slate-600">
          Salvată la {new Date(backup.savedAt).toLocaleString("ro-RO", { dateStyle: "short", timeStyle: "short" })} (
          {backup.cars} {backup.cars === 1 ? "mașină" : "mașini"})
        </p>
      )}
      {backup.news && <p className="rounded bg-slate-200 px-2 py-1 text-xs">{backup.news}</p>}
      {backup.problem && (
        <p className="rounded bg-amber-100 px-2 py-1 text-xs text-amber-900">Copia nu este salvată: {backup.problem}</p>
      )}
      <button
        className="rounded border border-slate-300 bg-white px-2.5 py-1.5 hover:bg-slate-100"
        onClick={() => run(api.chooseBackupFolder())}
      >
        {backup.folder ? "Schimbă dosarul copiei" : "Alege dosarul copiei"}
      </button>
      {backup.hasPassword && !changing ? (
        <button
          className="rounded border border-slate-300 bg-white px-2.5 py-1.5 hover:bg-slate-100"
          onClick={() => setChanging(true)}
        >
          Schimbă parola copiei
        </button>
      ) : (
        <form
          className="flex flex-col gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            if (password !== again) return setError("Cele două parole nu sunt la fel.");
            run(api.setBackupPassword(password), () => {
              setPassword("");
              setAgain("");
              setChanging(false);
            });
          }}
        >
          {box("Parola copiei", password, setPassword)}
          {box("Parola copiei, încă o dată", again, setAgain)}
          <p className="text-xs text-slate-600">Notați parola. Fără ea, copia nu mai poate fi deschisă de nimeni.</p>
          <button className="rounded bg-slate-800 px-2.5 py-1.5 font-medium text-white hover:bg-slate-700">
            Salvează parola
          </button>
        </form>
      )}
      {error && (
        <p role="alert" className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">
          {error}
        </p>
      )}
    </>
  );
}

export function Configure({ view, onChange }: { view: View; onChange: (view: View) => void }) {
  const { profiles, photos, photosRoot } = view;
  const [draft, setDraft] = useState<Profile | null>(null);
  const [password, setPassword] = useState("");
  const [stationPassword, setStationPassword] = useState("");
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const open = (profile: Profile | null) => {
    setDraft(profile);
    setPassword("");
    setStationPassword("");
    setDeleting(false);
    setError(null);
  };
  const finish = (call: Promise<View>) =>
    void call.then(
      (view) => {
        onChange(view);
        open(null);
      },
      (e) => setError(String(e)),
    );

  if (!draft) {
    // A new button usually belongs to the same station.
    const last: Profile | undefined = profiles[profiles.length - 1];
    const fresh = {
      ...EMPTY,
      stationCode: last?.stationCode ?? "",
      stationCertificate: last?.stationCertificate ?? "",
    };
    return (
      <section className="flex flex-1 flex-col gap-1.5 overflow-y-auto">
        <p className="text-xs text-slate-600">
          Un buton pentru fiecare inspector. Tasta funcționează doar când SIRAR este în față.
        </p>
        {profiles.map((profile) => (
          <button
            key={profile.id}
            className="flex items-center justify-between rounded border border-slate-200 bg-white px-2 py-2 text-left hover:bg-slate-100"
            onClick={() => open(profile)}
          >
            <span className="truncate font-medium">{profile.name}</span>
            <span className="shrink-0 text-xs text-slate-600">
              {view.noStamp.includes(profile.name) && <span className="text-amber-800">fără ștampilă · </span>}
              {keyLabel(profile.hotkey) || "fără tastă"}
            </span>
          </button>
        ))}
        <button
          className="rounded bg-slate-800 px-2.5 py-1.5 font-medium text-white hover:bg-slate-700"
          onClick={() => open(fresh)}
        >
          Adaugă buton
        </button>

        <h2 className="mt-3 font-semibold">Dosarul cu poze</h2>
        <p className="text-xs break-all text-slate-600">
          {photosRoot ?? "Alegeți dosarul principal, cel care conține anii, lunile sau zilele."}
        </p>
        {photosRoot && (
          <p className="text-xs break-all text-slate-600">
            {photos.today
              ? `Azi: ${photos.today} (${photos.cars} ${photos.cars === 1 ? "mașină" : "mașini"} cu rapoarte citite)`
              : "Nu găsesc încă dosarul zilei de azi."}
          </p>
        )}
        {photos.problem && <p className="rounded bg-amber-100 px-2 py-1 text-xs text-amber-900">{photos.problem}</p>}
        <button
          className="rounded border border-slate-300 bg-white px-2.5 py-1.5 hover:bg-slate-100"
          onClick={() =>
            void api.choosePhotosRoot().then(
              (next) => {
                onChange(next);
                setError(null);
              },
              (e) => setError(String(e)),
            )
          }
        >
          {photosRoot ? "Schimbă dosarul" : "Alege dosarul"}
        </button>
        <Link view={view} onChange={onChange} />
        <Backup view={view} onChange={onChange} />
        {error && (
          <p role="alert" className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">
            {error}
          </p>
        )}
      </section>
    );
  }

  const text = (field: keyof Omit<Profile, "id" | "hotkey">, label: string, hint?: string) => (
    <label className="block text-xs text-slate-700">
      {label}
      <input
        className={`${BOX} text-sm text-slate-900`}
        value={draft[field]}
        autoComplete="off"
        spellCheck={false}
        onChange={(e) => setDraft({ ...draft, [field]: e.target.value })}
      />
      {hint && <span className="text-slate-600">{hint}</span>}
    </label>
  );
  const secret = (label: string, value: string, set: (value: string) => void) => (
    <label className="block text-xs text-slate-700">
      {label}
      <input
        type="password"
        className={`${BOX} text-sm text-slate-900`}
        value={value}
        autoComplete="new-password"
        placeholder={draft.id ? "Salvată. Completați doar ca să o schimbați." : ""}
        onChange={(e) => set(e.target.value)}
      />
    </label>
  );

  return (
    <form
      className="flex min-h-0 flex-1 flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        finish(api.saveProfile(draft, password, stationPassword));
      }}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-1">
        {text("name", "Numele butonului", "La fel ca numele ștampilei, pentru ștampilarea automată a rapoartelor.")}
        <label className="block text-xs text-slate-700">
          Tastă
          <span className="flex gap-1.5">
            <input
              readOnly
              className={`${BOX} text-sm text-slate-900`}
              value={keyLabel(draft.hotkey)}
              placeholder="Faceți clic și apăsați tasta"
              onKeyDown={(e) => {
                if (e.code === "Tab") return;
                e.preventDefault();
                const hotkey = readKey(e);
                if (hotkey) setDraft({ ...draft, hotkey });
              }}
            />
            {draft.hotkey && (
              <button type="button" className="px-1 underline" onClick={() => setDraft({ ...draft, hotkey: "" })}>
                Fără
              </button>
            )}
          </span>
        </label>
        {text("username", "Nume utilizator")}
        {secret("Parolă", password, setPassword)}
        {text("stationCode", "Cod SITP (stație)")}
        {secret("Parolă SITP (stație)", stationPassword, setStationPassword)}
        {text("userCertificate", "Certificat utilizator", "Numele, așa cum apare în prima listă din SIRAR.")}
        {text("stationCertificate", "Certificat stație", "Numele, așa cum apare în a doua listă.")}
        <p className="text-xs text-slate-600">Parolele se păstrează în Windows Credential Manager.</p>
      </div>
      {error && (
        <p role="alert" className="rounded bg-red-100 px-2 py-1 text-xs text-red-800">
          {error}
        </p>
      )}
      <div className="flex gap-1.5">
        <button className="flex-1 rounded bg-slate-800 px-2.5 py-1.5 font-medium text-white hover:bg-slate-700">
          Salvează
        </button>
        <button
          type="button"
          className="rounded border border-slate-300 bg-white px-2.5 hover:bg-slate-100"
          onClick={() => open(null)}
        >
          Renunță
        </button>
        {draft.id > 0 && (
          <button
            type="button"
            className="rounded border border-red-300 bg-white px-2.5 text-red-700 hover:bg-red-50"
            onClick={() => (deleting ? finish(api.deleteProfile(draft.id)) : setDeleting(true))}
          >
            {deleting ? "Sigur?" : "Șterge"}
          </button>
        )}
      </div>
    </form>
  );
}
