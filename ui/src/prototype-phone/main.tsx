// PROTOTYPE, throwaway, never merged. The question (issue #817): how should the v1 phone app look
// and behave? Three variants, switchable with `?variant=A|B|C`, at /phone-prototype.html:
// A "Tabs" (what waits is home), B "Drawer" (the conversation is home), C "Board" (tasks are home).
// Run it: pnpm dev, then http://localhost:5173/phone-prototype.html
import "@fontsource-variable/atkinson-hyperlegible-next";
import "@fontsource-variable/atkinson-hyperlegible-mono";
import "katex/dist/katex.min.css";
import "../styles/tokens.css";
import "../styles/palettes.css";
import "../styles/app.css";
import "./phone.css";
import { createRoot } from "react-dom/client";
import { Prototype } from "./Prototype";

document.documentElement.dataset.palette = "swarm";
document.documentElement.dataset.style = "swarm";
const root = document.getElementById("root");
if (root) {
    createRoot(root).render(<Prototype />);
}
