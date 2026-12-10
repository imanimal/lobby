// Publish a release that installed copies of nogames update to.
//
//   node scripts/release.mjs                     release the version in src-tauri/tauri.conf.json
//   node scripts/release.mjs 0.1.1               set the version to 0.1.1 everywhere, commit it, then release
//   node scripts/release.mjs 0.1.1 --notes "Fixed switching Steam accounts"
//
// It builds the signed installer, writes latest.json, pushes the current branch and makes the GitHub release
// v<version> with both, marked Latest. Installed copies read latest.json from the Latest release and only install an
// installer signed with the key in %USERPROFILE%\.tauri\lobby.key (no password), so keep a copy of that key safe:
// without it no update can reach installed copies.
//
// Needs the GitHub CLI (gh) signed in and a clean working tree. Without --notes, the notes list the commits since
// the last release.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync, copyFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "imanimal/lobby";
const root = fileURLToPath(new URL("..", import.meta.url));
const at = (p) => join(root, p);
const keyFile = join(homedir(), ".tauri", "lobby.key");

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { cwd: root, encoding: "utf8", stdio: opts.show ? "inherit" : "pipe" });
  if (r.status !== 0 && !opts.ok) {
    console.error(`\n${cmd} ${args.join(" ")} failed.${r.stderr ? `\n${r.stderr.trim()}` : ""}`);
    process.exit(1);
  }
  return { ok: r.status === 0, out: (r.stdout ?? "").trim() };
}
const fail = (text) => { console.error(text); process.exit(1); };

// ── arguments ──

const USAGE = `Usage: node scripts/release.mjs [version] [--notes "text"]`;
const VERSION = /^v?\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/;
const args = process.argv.slice(2);
let bump = null;
let notes = null;
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--notes") notes = args[++i] ?? "";
  else if (VERSION.test(args[i])) bump = args[i].replace(/^v/, "");
  else fail(`Unknown argument "${args[i]}".\n${USAGE}`);
}

// ── checks before anything changes ──

if (!run("gh", ["auth", "status"], { ok: true }).ok) fail("Sign in to the GitHub CLI first: gh auth login");
if (!process.env.TAURI_SIGNING_PRIVATE_KEY && !existsSync(keyFile)) {
  fail(`The update signing key isn't at ${keyFile}. Releases must be signed with it, or installed copies won't take them.`);
}
if (run("git", ["status", "--porcelain"]).out) fail("Commit or stash your changes first. A release is built from a commit.");
const branch = run("git", ["rev-parse", "--abbrev-ref", "HEAD"]).out;
if (branch !== "main") console.warn(`Releasing from ${branch}, not main.`);

const current = JSON.parse(readFileSync(at("src-tauri/tauri.conf.json"), "utf8")).version;
const version = bump ?? current;
const tag = `v${version}`;
if (run("gh", ["release", "view", tag, "-R", REPO], { ok: true }).ok) fail(`${tag} is already released. Pass another version.`);

if (notes === null) {
  const last = run("git", ["describe", "--tags", "--abbrev=0", "--match", "v*"], { ok: true });
  const log = run("git", ["log", "--no-merges", "--format=- %s", ...(last.ok ? [`${last.out}..HEAD`] : [])]).out;
  notes = last.ok && log ? log : "First release.";
}
if (notes.includes(String.fromCharCode(0x2014))) fail("The notes have an em dash. Use a period, comma, colon or parentheses.");

// ── version bump ──

if (bump && bump !== current) {
  console.log(`Version ${current} -> ${version}`);
  const edit = (file, from) => {
    const text = readFileSync(at(file), "utf8");
    if (!from.test(text)) fail(`Couldn't find the version in ${file}.`);
    writeFileSync(at(file), text.replace(from, `$1${version}$2`));
  };
  edit("src-tauri/tauri.conf.json", /("version":\s*")[^"]+(")/);
  edit("package.json", /("version":\s*")[^"]+(")/);
  edit("src-tauri/Cargo.toml", /(\[package\][^[]*?\nversion\s*=\s*")[^"]+(")/);
  const lock = JSON.parse(readFileSync(at("package-lock.json"), "utf8"));
  lock.version = version;
  if (lock.packages?.[""]) lock.packages[""].version = version;
  writeFileSync(at("package-lock.json"), JSON.stringify(lock, null, 2) + "\n");
}

// ── build ──

console.log(`Building nogames ${version}. This takes a few minutes.`);
const env = { ...process.env };
if (!env.TAURI_SIGNING_PRIVATE_KEY) env.TAURI_SIGNING_PRIVATE_KEY = readFileSync(keyFile, "utf8").trim();
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= "";
// Rust bakes source paths into the exe for its error messages, and they sit under the home folder (cargo's package
// cache, the toolchain, this checkout). Mapping the home folder to ~ keeps the user folder's name out of a release.
env.RUSTFLAGS = [env.RUSTFLAGS, `--remap-path-prefix=${homedir()}=~`].filter(Boolean).join(" ");
const build = spawnSync("node", [at("node_modules/@tauri-apps/cli/tauri.js"), "build"], { cwd: root, stdio: "inherit", env });
if (build.status !== 0) fail("The build failed, so nothing was released. A version change stays in your working tree.");

// nothing ships with the home folder's path in it, in the exe (plain or UTF-16) or the web files
const home = homedir();
const leaks = (buf) => buf.includes(Buffer.from(home, "utf8")) || buf.includes(Buffer.from(home, "utf16le"));
if (leaks(readFileSync(at("src-tauri/target/release/lobby.exe")))) fail("The exe still has the home folder's path in it. Nothing was released.");
for (const f of readdirSync(at("dist"), { recursive: true, withFileTypes: true })) {
  if (f.isFile() && leaks(readFileSync(join(f.parentPath, f.name)))) fail(`dist/${f.name} has the home folder's path in it. Nothing was released.`);
}

const dir = at("src-tauri/target/release/bundle/nsis");
const setup = `nogames_${version}_x64-setup.exe`;
if (!existsSync(join(dir, setup)) || !existsSync(join(dir, `${setup}.sig`))) fail(`The build didn't make ${setup} and its .sig in ${dir}.`);
const out = at("src-tauri/target/release/bundle/release");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
copyFileSync(join(dir, setup), join(out, setup));
copyFileSync(join(dir, `${setup}.sig`), join(out, `${setup}.sig`));
const signature = readFileSync(join(out, `${setup}.sig`), "utf8").trim();
const url = `https://github.com/${REPO}/releases/download/${tag}/${setup}`;
const latest = join(out, "latest.json");
writeFileSync(latest, JSON.stringify({
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": { signature, url }, "windows-x86_64-nsis": { signature, url } },
}, null, 2) + "\n");

// ── commit, push, publish ──

if (run("git", ["status", "--porcelain"]).out) {
  run("git", ["add", "src-tauri/tauri.conf.json", "package.json", "package-lock.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"]);
  run("git", ["commit", "-m", `Release ${version}`]);
}
run("git", ["push", "origin", "HEAD"], { show: true });
const sha = run("git", ["rev-parse", "HEAD"]).out;

const body = join(out, "notes.md");
writeFileSync(body, `${notes}

Download \`${setup}\` and run it. The installer isn't code-signed, so Windows may say it protected your PC: click More info, then Run anyway. After that, nogames updates itself.
`);
run("gh", ["release", "create", tag, join(out, setup), join(out, `${setup}.sig`), latest,
  "-R", REPO, "--target", sha, "--title", `nogames ${version}`, "--notes-file", body, "--latest"], { show: true });
run("git", ["fetch", "--tags", "origin"], { ok: true });
console.log(`\nReleased https://github.com/${REPO}/releases/tag/${tag}`);
