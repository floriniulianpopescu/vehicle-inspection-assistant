import { useEffect, useState } from "react";
import { api, type View } from "./api";

/** Lies over the whole SIRAR window, so that the Identificare is not continued by mistake. */
export function Alert() {
  const [alert, setAlert] = useState<View["alert"]>(null);

  useEffect(() => {
    const take = (view: View) => setAlert(view.alert);
    const listening = api.onState(take);
    void listening.then(() => api.state()).then(take);
    return () => void listening.then((stop) => stop());
  }, []);

  if (!alert) return <main className="h-screen bg-red-700" />;

  return (
    <main
      role="alertdialog"
      aria-labelledby="title"
      className="flex h-screen flex-col items-center justify-center gap-5 overflow-auto bg-red-700 p-6 text-center text-white"
    >
      <h1 id="title" className="text-4xl font-bold">
        Mașina are deja ITP
      </h1>
      <p className="text-2xl font-semibold tracking-wide break-all">{alert.vin}</p>
      <p className="max-w-xl text-xl">
        ITP salvat la această stație pe <strong>{alert.itp}</strong>. Nu continuați identificarea. Puteți face alta din{" "}
        <strong>{alert.again}</strong>.
      </p>
      {/* Not focused: an Enter meant for SIRAR must not close it. */}
      <button
        className="mt-2 rounded-md bg-white px-8 py-3 text-xl font-semibold text-red-800 hover:bg-red-50"
        onClick={() => void api.closeAlert()}
      >
        Am înțeles
      </button>
    </main>
  );
}
