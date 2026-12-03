#!/usr/bin/env node
// Build a signed release and the files GitHub Releases needs for in-app updates.
//
//   npm run release                 build the current version
//   npm run release -- 0.2.0        set the version everywhere, then build
//   npm run release -- 0.2.0 --notes "What changed"
//   npm run release -- --publish    also create the GitHub release (needs the GitHub CLI, `gh`)
//
// Notes can also come from release-notes/<version>.md.
// Output: release/v<version>/ with the installers and latest.json. Upload all of it to a
// GitHub release tagged v<version>; the app's update check reads
// https://github.com/<owner>/<repo>/releases/latest/download/latest.json.
//
// The updater private key is read from TAURI_SIGNING_PRIVATE_KEY (key text or path) or
// from ~/.tauri/smart-scheduler-updater.key. Never commit it.

import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const paths = {
  pkg: join(root, "package.json"),
  conf: join(root, "src-tauri", "tauri.conf.json"),
  cargo: join(root, "Cargo.toml"),
  bundle: join(root, "target", "release", "bundle"),
};

function fail(msg) {
  console.error(`\n✗ ${msg}`);
  process.exit(1);
}

// ------------------------------------------------------------------ arguments

const args = process.argv.slice(2);
let newVersion = null;
let notes = null;
let publish = false;
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  if (a === "--publish") publish = true;
  else if (a === "--notes") notes = args[++i] ?? fail("--notes needs a value");
  else if (/^\d+\.\d+\.\d+$/.test(a)) newVersion = a;
  else fail(`Unknown argument: ${a}`);
}

// ------------------------------------------------------------------ update feed

const conf = JSON.parse(readFileSync(paths.conf, "utf8"));
const endpoint = conf.plugins?.updater?.endpoints?.[0] ?? "";
const repoMatch = endpoint.match(/^https:\/\/github\.com\/([^/]+)\/([^/]+)\/releases\/latest\/download\/latest\.json$/);
if (!repoMatch || repoMatch[1] === "OWNER") {
  fail(`Set plugins.updater.endpoints in src-tauri/tauri.conf.json to
  https://github.com/<owner>/<repo>/releases/latest/download/latest.json
(currently: ${endpoint || "missing"})`);
}
const [, owner, repo] = repoMatch;

// ------------------------------------------------------------------ signing key

const env = { ...process.env };
if (!env.TAURI_SIGNING_PRIVATE_KEY) {
  const keyPath = join(homedir(), ".tauri", "smart-scheduler-updater.key");
  if (!existsSync(keyPath)) fail(`No updater key: set TAURI_SIGNING_PRIVATE_KEY or create ${keyPath}`);
  env.TAURI_SIGNING_PRIVATE_KEY = keyPath;
}
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= "";

// ------------------------------------------------------------------ versions

const read = (p) => readFileSync(p, "utf8");
const cargoVersionRe = /(\[workspace\.package\][^[]*?\nversion\s*=\s*")([^"]+)(")/;

function versions() {
  return {
    "package.json": JSON.parse(read(paths.pkg)).version,
    "tauri.conf.json": JSON.parse(read(paths.conf)).version,
    "Cargo.toml": read(paths.cargo).match(cargoVersionRe)?.[2],
  };
}

function setVersion(v) {
  const pkg = read(paths.pkg).replace(/("version"\s*:\s*")[^"]+(")/, `$1${v}$2`);
  writeFileSync(paths.pkg, pkg);
  const conf = read(paths.conf).replace(/("version"\s*:\s*")[^"]+(")/, `$1${v}$2`);
  writeFileSync(paths.conf, conf);
  writeFileSync(paths.cargo, read(paths.cargo).replace(cargoVersionRe, `$1${v}$3`));
  console.log(`Version set to ${v} in package.json, tauri.conf.json and Cargo.toml`);
}

if (newVersion) setVersion(newVersion);
const found = versions();
const version = found["package.json"];
if (Object.values(found).some((v) => v !== version)) {
  fail(`Versions differ: ${JSON.stringify(found)}. Pass the version to set, e.g. npm run release -- 0.2.0`);
}
const tag = `v${version}`;

// ------------------------------------------------------------------ notes

const notesFile = join(root, "release-notes", `${version}.md`);
if (notes === null && existsSync(notesFile)) notes = read(notesFile).trim();
notes ??= "";

// ------------------------------------------------------------------ build

console.log(`\nBuilding Smart Scheduler ${version}…\n`);
// A single command string: npx is a .cmd script on Windows, which needs a shell.
const build = spawnSync("npx tauri build", { cwd: root, env, stdio: "inherit", shell: true });
if (build.status !== 0) fail("tauri build failed");

// ------------------------------------------------------------------ collect

function artifact(dir, suffix) {
  const folder = join(paths.bundle, dir);
  const name = existsSync(folder) && readdirSync(folder).find((f) => f.endsWith(suffix) && f.includes(`_${version}_`));
  if (!name) fail(`Missing ${dir} installer for ${version} in ${folder}`);
  const file = join(folder, name);
  if (!existsSync(`${file}.sig`)) fail(`Missing signature ${file}.sig (is createUpdaterArtifacts on?)`);
  return file;
}

const out = join(root, "release", tag);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

// GitHub replaces spaces in asset names, so publish under names without them.
const assets = [
  { key: "nsis", src: artifact("nsis", "-setup.exe"), name: `SmartScheduler_${version}_x64-setup.exe` },
  { key: "msi", src: artifact("msi", ".msi"), name: `SmartScheduler_${version}_x64_en-US.msi` },
];
const platforms = {};
for (const a of assets) {
  copyFileSync(a.src, join(out, a.name));
  const entry = {
    signature: read(`${a.src}.sig`).trim(),
    url: `https://github.com/${owner}/${repo}/releases/download/${tag}/${a.name}`,
  };
  // The updater looks for "<os>-<arch>-<installer>" first, so each install updates with its own installer type.
  platforms[`windows-x86_64-${a.key}`] = entry;
}
platforms["windows-x86_64"] = platforms["windows-x86_64-nsis"];

const manifest = { version, notes, pub_date: new Date().toISOString(), platforms };
writeFileSync(join(out, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);

const files = [...assets.map((a) => a.name), "latest.json"];
console.log(`\n✓ Release files in ${out}:`);
for (const f of files) console.log(`    ${f}`);

// ------------------------------------------------------------------ publish

const hasGh = spawnSync("gh --version", { stdio: "ignore", shell: true }).status === 0;
if (publish) {
  if (!hasGh) fail("--publish needs the GitHub CLI (https://cli.github.com). Upload the files by hand instead.");
  const ghArgs = ["release", "create", tag, ...files.map((f) => join(out, f)), "--repo", `${owner}/${repo}`, "--title", `Smart Scheduler ${version}`];
  ghArgs.push(...(notes ? ["--notes", notes] : ["--generate-notes"]));
  execFileSync("gh", ghArgs, { stdio: "inherit", shell: false });
  console.log(`\n✓ Published ${tag}. Installed copies will find it on their next check.`);
} else {
  console.log(`
Next: create a release tagged ${tag} at
  https://github.com/${owner}/${repo}/releases/new
and attach the ${files.length} files above (latest.json included).${hasGh ? "\nOr run again with --publish to do it with the GitHub CLI." : ""}`);
}
