import { build } from "esbuild";
import { readFile, unlink, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const result = await build({
  entryPoints: [fileURLToPath(new URL("src/explorer-react-flow.tsx", import.meta.url))],
  outfile: process.argv[2],
  bundle: true,
  format: "esm",
  target: "es2022",
  minify: true,
  define: { "process.env.NODE_ENV": '"production"' },
  external: [
    "./explorer-map-layout.js",
    "./explorer-map-view.js",
    "./explorer-tree.js",
    "./explorer-uml.js",
    "./studio-api.js",
    "./studio-dom.js",
    "./studio-state.js",
  ],
  metafile: true,
});

const packages = new Set();
for (const input of Object.keys(result.metafile.inputs)) {
  const match = input.match(/node_modules\/((?:@[^/]+\/)?[^/]+)\//);
  if (match) packages.add(match[1]);
}
const modules = fileURLToPath(new URL("node_modules/", import.meta.url));
const licenses = [];
for (const name of [...packages].sort()) {
  const folder = join(modules, name);
  let license;
  try {
    license = await readFile(join(folder, "LICENSE"), "utf8");
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    license = await readFile(join(folder, "LICENSE.md"), "utf8");
  }
  licenses.push(`${name}\n${license.trim()}`);
}
await writeFile(join(dirname(process.argv[2]), "explorer-react-flow-licenses.txt"), licenses.join("\n\n") + "\n");
await unlink(join(dirname(process.argv[2]), "explorer-workspace.js"));
