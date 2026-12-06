import { build } from "esbuild";
import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const output = dirname(process.argv[2]);
const options = {
  bundle: true,
  format: "esm",
  target: "es2022",
  minify: true,
  define: { "process.env.NODE_ENV": '"production"' },
  metafile: true,
};
const app = await build({
  ...options,
  entryPoints: [fileURLToPath(new URL("src/app/main.tsx", import.meta.url))],
  outfile: process.argv[2],
  external: ["*/studio-api.js"],
});

const packages = new Set();
for (const input of Object.keys(app.metafile.inputs)) {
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
await writeFile(join(output, "explorer-react-flow-licenses.txt"), licenses.join("\n\n") + "\n");
