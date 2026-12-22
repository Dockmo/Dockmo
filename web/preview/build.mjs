// Builds the design previews into preview/dist (run `npm run build` first for
// the admin app). Not part of the shipped helper.
import * as esbuild from "esbuild";
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";

const out = "preview/dist";
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
await esbuild.build({
  entryPoints: { panel: "preview/panel.tsx", "panel-style": "panel/style.css", looks: "shared/looks.css" },
  bundle: true,
  outdir: out,
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".woff2": "file" },
  assetNames: "fonts/[name]-[hash]",
  logLevel: "warning",
});
writeFileSync(
  `${out}/panel.html`,
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"><link rel="stylesheet" href="panel-style.css"><link rel="stylesheet" href="looks.css"></head><body><div id="app"></div><script type="module" src="panel.js"></script></body></html>`,
);
cpSync("dist/admin", `${out}/admin`, { recursive: true });
cpSync("preview/qr.svg", `${out}/qr.svg`);
