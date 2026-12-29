import { mkdir, writeFile } from "node:fs/promises";
import type { IncomingMessage, ServerResponse } from "node:http";
import { dirname, resolve } from "node:path";

/*
 * A page to look at the live Tip and to save pictures of him. From ui/:
 *   npx vite --config ../assets/tip/source/studio/vite.config.ts --port 5317
 * What the page posts to /save/<name> goes to SAVE_TO, or to the app's stills.
 */
const here = import.meta.dirname;
const root = resolve(here, "../../../..");
const into = process.env.SAVE_TO ?? resolve(root, "ui/src/shared/tip/stills");

async function save(request: IncomingMessage, response: ServerResponse): Promise<void> {
  const path = resolve(into, `.${decodeURIComponent(request.url ?? "/")}`);
  if (request.method !== "POST" || !path.startsWith(`${into}/`)) {
    response.writeHead(400).end();
    return;
  }
  const parts: Buffer[] = [];
  for await (const part of request) parts.push(part as Buffer);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, Buffer.concat(parts));
  response.end("saved");
}

export default {
  root: here,
  cacheDir: resolve(root, "ui/node_modules/.vite-studio"),
  server: { host: "127.0.0.1", strictPort: true, hmr: false, fs: { allow: [root] } },
  plugins: [{
    name: "save",
    configureServer(server: { middlewares: { use(path: string, handler: (q: IncomingMessage, s: ServerResponse) => void): void } }) {
      server.middlewares.use("/save", (q, s) => void save(q, s).catch((e: unknown) => s.writeHead(500).end(String(e))));
    },
  }],
};
