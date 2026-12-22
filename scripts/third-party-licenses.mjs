// Prints the license texts of everything shipped in the Dockmo binary:
// Rust crates, the bundled npm packages and the fonts. Run from the repo root
// after `npm ci` in web/. Used by build.yml for THIRD-PARTY-LICENSES.txt.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";

const isLicense = (f) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f) && !/\.(rs|py|js)$/i.test(f);

function section(name, version, license, dir) {
  const texts = readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isFile() && isLicense(e.name))
    .map((e) => readFileSync(join(dir, e.name), "utf8").trim());
  const body = texts.length ? texts.join("\n\n") : "(no license file in the package; see the license named above)";
  return `${"=".repeat(78)}\n${name} ${version}\nLicense: ${license ?? "see text"}\n\n${body}\n`;
}

const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], { maxBuffer: 1 << 28 }).toString(),
);
const out = ["Dockmo includes the following third-party software.\n"];
for (const p of meta.packages.filter((p) => p.source).sort((a, b) => a.name.localeCompare(b.name))) {
  out.push(section(p.name, p.version, p.license, dirname(p.manifest_path)));
}
const web = JSON.parse(readFileSync("web/package.json", "utf8"));
for (const name of Object.keys(web.dependencies)) {
  const dir = join("web/node_modules", name);
  if (!existsSync(dir)) throw new Error(`${name} is not installed; run npm ci in web/ first`);
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  out.push(section(name, pkg.version, pkg.license, dir));
}
out.push(`${"=".repeat(78)}\nBundled fonts\n\n${readFileSync("web/shared/fonts/README.md", "utf8")}\n${readFileSync("web/shared/fonts/OFL.txt", "utf8")}`);
process.stdout.write(out.join("\n"));
