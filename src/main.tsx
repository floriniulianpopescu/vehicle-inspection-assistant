import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Alert } from "./Alert";
import App from "./App";
import "./index.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{getCurrentWindow().label === "alert" ? <Alert /> : <App />}</React.StrictMode>,
);
