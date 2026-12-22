// Signs a draft release so installed copies of Dockmo accept it as an update.
// Run by the maintainer, on the computer that holds the private key, after
// the Build workflow made the draft and before publishing it:
//
//   node scripts/sign-release.mjs 0.2.0 ["What's new, in a few lines"]
//
// Needs gh (signed in) and minisign (on the PATH or in ~/.local/bin). The key is read from
// ~/.minisign/dockmo-update.key, or DOCKMO_UPDATE_KEY=<path>. minisign asks
// for its password itself; this script never sees it. Keys are Ed25519
// (minisign -G -E); the app does not read the newer default type yet.
// --dir <folder> signs downloads that are already in a folder and uploads nothing.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "Dockmo/Dockmo";
const TARGETS = { "windows-x64": "zip", "windows-arm64": "zip", "macos-arm64": "tar.gz", "macos-x64": "tar.gz", "linux-x64": "tar.gz", "linux-arm64": "tar.gz" };
const LIST = "dockmo-update.json";

function stop(msg) {
  console.error(`Stopped: ${msg}`);
  process.exit(1);
}
function run(cmd, args, opts = {}) {
  try {
    return execFileSync(cmd, args, { encoding: "utf8", ...opts });
  } catch (e) {
    if (e.code === "ENOENT") stop(`${cmd} is not installed (macOS: brew install ${cmd}).`);
    stop(`${cmd} failed. ${(e.stderr ?? "").toString().trim()}`);
  }
}

// Terminal windows don't always have ~/.local/bin on their PATH.
const local = join(homedir(), ".local", "bin", "minisign");
const MINISIGN = existsSync(local) ? local : "minisign";

const args = process.argv.slice(2);
const at = args.indexOf("--dir");
const given = at >= 0 ? args.splice(at, 2)[1] : null;
const [version, notes = ""] = args;
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) stop("give the version, like 0.2.0.");
const tag = `v${version}`;
const secret = process.env.DOCKMO_UPDATE_KEY || join(homedir(), ".minisign", "dockmo-update.key");
if (!existsSync(secret)) stop(`no signing key at ${secret}.`);
const root = fileURLToPath(new URL("..", import.meta.url));
const keys = readFileSync(join(root, "crates/dockmo-server/src/update/keys.txt"), "utf8")
  .split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
if (!keys.length) stop("keys.txt lists no public key, so no copy of Dockmo would accept this.");

const dir = given ?? mkdtempSync(join(tmpdir(), "dockmo-sign-"));
try {
  if (!given) {
    const rel = JSON.parse(run("gh", ["release", "view", tag, "--repo", REPO, "--json", "isDraft"]));
    if (!rel.isDraft) stop(`${tag} is already published. Sign releases while they are drafts.`);
    console.log("Downloading the draft's files...");
    run("gh", ["release", "download", tag, "--repo", REPO, "--dir", dir, "--pattern", "dockmo-*", "--pattern", "SHA256SUMS"]);
  }
  const sums = Object.fromEntries(readFileSync(join(dir, "SHA256SUMS"), "utf8").trim().split("\n").map((l) => l.split(/\s+\*?/).reverse()));
  const assets = {};
  for (const [name, ext] of Object.entries(TARGETS)) {
    const file = `dockmo-${version}-${name}.${ext}`;
    if (!existsSync(join(dir, file))) stop(`${file} is missing.`);
    const data = readFileSync(join(dir, file));
    const sha256 = createHash("sha256").update(data).digest("hex");
    if (sums[file] !== sha256) stop(`${file} does not match SHA256SUMS.`);
    assets[name] = { file, size: data.length, sha256 };
    console.log(`  ${file}  ${sha256.slice(0, 16)}...`);
  }
  const list = join(dir, LIST);
  writeFileSync(list, `${JSON.stringify({ schema: 1, version, notes, assets }, null, 2)}\n`);
  console.log("Signing. minisign asks for your key's password now.");
  run(MINISIGN, ["-S", "-s", secret, "-m", list, "-x", `${list}.minisig`, "-t", `dockmo ${version}`], { stdio: "inherit" });
  // The app must accept it: check against the public keys it ships with.
  const ok = keys.some((k) => {
    try {
      execFileSync(MINISIGN, ["-V", "-q", "-P", k, "-x", `${list}.minisig`, "-m", list], { stdio: "ignore" });
      return true;
    } catch {
      return false;
    }
  });
  if (!ok) stop("this key is not one of the keys in keys.txt.");
  if (given) console.log(`Signed. ${LIST} and its signature are in ${dir}.`);
  else {
    run("gh", ["release", "upload", tag, list, `${list}.minisig`, "--repo", REPO, "--clobber"]);
    console.log(`Done. ${tag} is signed and still a draft. Publish it on GitHub when you are ready.`);
  }
} finally {
  if (!given) rmSync(dir, { recursive: true, force: true });
}
