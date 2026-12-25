// Renders the SVGs in this folder to every size the app uses.
// Run from the repo root after editing an SVG: node brand/export.mjs
// (needs Playwright with Chromium, same as web/e2e)
import { createRequire } from "node:module";
import { mkdirSync, readFileSync, writeFileSync, copyFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const browser = await chromium.launch();
const page = await browser.newPage();

/** Draws one SVG at size x size and returns its PNG (and raw RGBA bytes if asked). */
async function render(name, size, raw = false) {
  const svg = readFileSync(join(here, `${name}.svg`), "utf8");
  const out = await page.evaluate(async ({ svg, size, raw }) => {
    const img = new Image(size, size);
    img.src = "data:image/svg+xml;base64," + btoa(svg);
    await img.decode();
    const c = document.createElement("canvas");
    c.width = c.height = size;
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0, size, size);
    return { png: c.toDataURL("image/png").split(",")[1], rgba: raw ? [...g.getImageData(0, 0, size, size).data] : [] };
  }, { svg, size, raw });
  return { png: Buffer.from(out.png, "base64"), rgba: Buffer.from(out.rgba) };
}

const write = (path, data) => {
  mkdirSync(dirname(join(root, path)), { recursive: true });
  writeFileSync(join(root, path), data);
};
const png = async (name, size, path) => write(path, (await render(name, size)).png);

// Phone panel: home-screen icons and browser tab.
await png("icon-phone", 192, "web/panel/public/icons/icon-192.png");
await png("icon-phone", 512, "web/panel/public/icons/icon-512.png");
await png("icon-phone-maskable", 512, "web/panel/public/icons/maskable-512.png");
await png("icon-phone-square", 180, "web/panel/public/icons/apple-touch-icon.png");
for (const app of ["panel", "admin"]) {
  await png("icon-small", 32, `web/${app}/public/icons/favicon-32.png`);
  copyFileSync(join(here, "icon-small.svg"), join(root, `web/${app}/public/icons/favicon.svg`));
}
// Tray: colour tile on Windows and Linux, one-colour template on macOS.
write("crates/dockmo/assets/tray-32.rgba", (await render("icon-small", 32, true)).rgba);
write("crates/dockmo/assets/tray-mac-44.rgba", (await render("tray-template", 44, true)).rgba);
// Store pages, docs, avatars.
await png("icon-pc", 1024, "brand/png/icon-pc-1024.png");
await png("icon-phone", 1024, "brand/png/icon-phone-1024.png");
await png("icon-pc-square", 1024, "brand/png/avatar-1024.png");
await png("mark", 1024, "brand/png/mark-1024.png");

// Windows .ico: PNG entries, the small drawing at 48 px and below.
const sizes = [16, 24, 32, 48, 64, 128, 256];
const imgs = [];
for (const s of sizes) imgs.push((await render(s <= 48 ? "icon-small" : "icon-pc", s)).png);
const head = Buffer.alloc(6 + 16 * sizes.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(sizes.length, 4);
let offset = head.length;
sizes.forEach((s, i) => {
  const p = 6 + 16 * i;
  head[p] = head[p + 1] = s === 256 ? 0 : s;
  head.writeUInt16LE(1, p + 4);
  head.writeUInt16LE(32, p + 6);
  head.writeUInt32LE(imgs[i].length, p + 8);
  head.writeUInt32LE(offset, p + 12);
  offset += imgs[i].length;
});
write("brand/dockmo.ico", Buffer.concat([head, ...imgs]));

// Mac .icns: a list of (type, length, PNG).
const parts = [];
for (const [type, s] of [["ic11", 32], ["ic12", 64], ["ic07", 128], ["ic08", 256], ["ic09", 512], ["ic10", 1024]]) {
  const data = (await render(s <= 48 ? "icon-small" : "icon-pc", s)).png;
  const h = Buffer.alloc(8);
  h.write(type, "latin1");
  h.writeUInt32BE(data.length + 8, 4);
  parts.push(h, data);
}
const icns = Buffer.alloc(8);
icns.write("icns", "latin1");
icns.writeUInt32BE(8 + parts.reduce((n, b) => n + b.length, 0), 4);
write("packaging/macos/Dockmo.icns", Buffer.concat([icns, ...parts]));
await browser.close();
