import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import Face from "./Face";
import Overlay from "./Overlay";
import "@fontsource-variable/geologica/wght.css";
import "./style.css";

const overlay = location.hash === "#overlay";
const phone = /Android/.test(navigator.userAgent) || new URLSearchParams(location.search).get("os") === "android";
document.body.classList.toggle("overlay", overlay);
createRoot(document.getElementById("root")!).render(<StrictMode>{overlay ? <Overlay /> : phone ? <Face /> : <App />}</StrictMode>);
