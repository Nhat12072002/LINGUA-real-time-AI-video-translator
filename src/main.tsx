import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/App";
import { limitContextMenu } from "@/app/contextMenu";
import { dropStrayClicks } from "@/lib/click";
import { followTheme } from "@/lib/theme";
import { listenForBackAndForward } from "@/stores/router";
import { start } from "@/stores/start";
import "@/styles/index.css";

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no element with the id root.");

followTheme();
listenForBackAndForward();
limitContextMenu();
dropStrayClicks();
void start();
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
