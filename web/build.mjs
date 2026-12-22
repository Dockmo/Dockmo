// Builds the phone panel and the PC admin page into dist/. Both are embedded
// into the helper binary by crates/dockmo-server/build.rs.
import * as esbuild from "esbuild";
import { cpSync, mkdirSync, rmSync, existsSync } from "node:fs";

const watch = process.argv.includes("--watch");
rmSync("dist", { recursive: true, force: true });

const apps = ["panel", "admin"];
const contexts = [];
for (const app of apps) {
  mkdirSync(`dist/${app}`, { recursive: true });
  cpSync(`${app}/index.html`, `dist/${app}/index.html`);
  if (existsSync(`${app}/public`)) cpSync(`${app}/public`, `dist/${app}`, { recursive: true });
  const ctx = await esbuild.context({
    entryPoints: { app: `${app}/main.tsx`, style: `${app}/style.css`, looks: "shared/looks.css" },
    loader: { ".woff2": "file" },
    assetNames: "fonts/[name]-[hash]",
    bundle: true,
    minify: !watch,
    sourcemap: false,
    // iOS 15 Safari and Android 8 Chrome (evergreen) are the oldest targets.
    target: ["es2020", "safari15", "chrome80", "firefox90"],
    jsx: "automatic",
    jsxImportSource: "preact",
    outdir: `dist/${app}`,
    legalComments: "none",
    logLevel: "info",
  });
  contexts.push(ctx);
}
if (watch) {
  await Promise.all(contexts.map((c) => c.watch()));
} else {
  await Promise.all(contexts.map((c) => c.rebuild()));
  await Promise.all(contexts.map((c) => c.dispose()));
}
