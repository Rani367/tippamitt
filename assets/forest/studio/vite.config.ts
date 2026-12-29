import { mkdir, writeFile } from "node:fs/promises";
import type { IncomingMessage, ServerResponse } from "node:http";
import { dirname, resolve } from "node:path";

/*
 * A page that draws the exported forest, to compare it with the stills. From ui/:
 *   SAVE_TO=/tmp/forest npx vite --config ../assets/forest/studio/vite.config.ts --port 5341      then open /studio/
 */
const here = import.meta.dirname;
const root = resolve(here, "../../..");
const into = process.env.SAVE_TO;

async function save(request: IncomingMessage, response: ServerResponse): Promise<void> {
  const path = into && resolve(into, `.${decodeURIComponent(request.url ?? "/")}`);
  if (request.method !== "POST" || !path || !path.startsWith(`${into}/`)) {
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
  root: resolve(here, ".."),
  cacheDir: resolve(root, "ui/node_modules/.vite-forest"),
  resolve: { alias: { three: resolve(root, "ui/node_modules/three") } },
  server: { host: "127.0.0.1", strictPort: true, hmr: false, fs: { allow: [root] } },
  plugins: [{
    name: "save",
    configureServer(server: { middlewares: { use(path: string, handler: (q: IncomingMessage, s: ServerResponse) => void): void } }) {
      server.middlewares.use("/save", (q, s) => void save(q, s).catch((e: unknown) => s.writeHead(500).end(String(e))));
    },
  }],
};
