import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const page = (name: string) => fileURLToPath(new URL(name, import.meta.url));

// The gallery and finale.html are review pages. They are served in development and left out of the app.
export default defineConfig(({ mode }) => ({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1", fs: { allow: [page("..")] } },
  build: {
    target: "safari18",
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: {
        index: page("index.html"),
        companion: page("companion.html"),
        flight: page("flight.html"),
        ...(mode === "gallery" ? { gallery: page("gallery.html") } : {}),
      },
    },
  },
  test: { environment: "happy-dom", include: ["src/**/*.test.{ts,tsx}"] },
}));
