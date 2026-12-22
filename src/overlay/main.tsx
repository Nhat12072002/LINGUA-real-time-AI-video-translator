import { createRoot } from "react-dom/client";
import "@/components/subtitles/fonts.css";
import { Overlay } from "./Overlay";

const root = document.getElementById("root");
if (!root) throw new Error("overlay.html has no element with the id root.");

// It is a picture above a video, not a page.
document.addEventListener("contextmenu", (event) => event.preventDefault());
document.addEventListener("dragstart", (event) => event.preventDefault());

createRoot(root).render(<Overlay />);
