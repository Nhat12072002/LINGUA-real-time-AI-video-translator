import { mergeConfig } from "vite";
import app from "../../vite.config.ts";

/** The real application with sample data, for developers. `npm run build` does not know this folder. */
export default mergeConfig(app, {
  server: { port: 1430, strictPort: false },
  // Found in advance. Otherwise the first visit of a page makes Vite reload the window.
  optimizeDeps: { entries: ["tests/preview/index.html", "src/**/*.{ts,tsx}", "!src/**/*.test.{ts,tsx}"] },
});
