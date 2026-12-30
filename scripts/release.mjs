#!/usr/bin/env node
// Build a signed release and the files GitHub Releases needs for in-app updates.
//
//   npm run bump -- 0.2.0           only set the version in package.json, tauri.conf.json and Cargo.toml
//   npm run release                 build the current version locally
//   npm run release -- 0.2.0        set the version everywhere, then build
//   npm run release -- --notes "What changed" --publish --draft
//
// Usually a release is built by GitHub Actions (.github/workflows/release.yml): bump the
// version, commit, push a tag v<version>, and the workflow runs this script with --ci.
//
// Options:
//   --notes "text"      release notes (otherwise release-notes/<version>.md, if present)
//   --repo owner/name   GitHub repository the app looks for updates in (otherwise the
//                       endpoint in tauri.conf.json, or GITHUB_REPOSITORY in Actions)
//   --publish           create the GitHub release with the GitHub CLI (gh)
//   --draft             create it as a draft: installed copies don't see it until you publish it
//   --check             only check that a release can be built (key, version, tag, notes); takes a second
//   --ci                for GitHub Actions: the pushed tag must match the version; nothing is changed
//
// Output: release/v<version>/ with the installers and latest.json. The app's update check
// reads https://github.com/<owner>/<repo>/releases/latest/download/latest.json.
//
// The updater private key comes from TAURI_SIGNING_PRIVATE_KEY (key text or path) or
// ~/.tauri/smart-scheduler-updater.key. Never commit it.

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
  configOverride: join(root, "target", "release-config.json"),
};

function fail(msg) {
  // On GitHub this puts the reason on the run's page, not only in the log.
  if (process.env.GITHUB_ACTIONS) console.log(`::error title=Release::${msg.replace(/%/g, "%25").replace(/\n/g, "%0A")}`);
  console.error(`\n✗ ${msg}`);
  process.exit(1);
}

// ------------------------------------------------------------------ arguments

const args = process.argv.slice(2);
const opt = { version: null, notes: null, repo: null, publish: false, draft: false, ci: false, bump: false, check: false };
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  if (a === "--publish") opt.publish = true;
  else if (a === "--draft") opt.draft = true;
  else if (a === "--ci") opt.ci = true;
  else if (a === "--bump") opt.bump = true;
  else if (a === "--check") opt.check = true;
  else if (a === "--notes") opt.notes = args[++i] ?? fail("--notes needs a value");
  else if (a === "--repo") opt.repo = args[++i] ?? fail("--repo needs owner/name");
  else if (/^\d+\.\d+\.\d+$/.test(a)) opt.version = a;
  else fail(`Unknown argument: ${a}`);
}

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
  // npm also updates package-lock.json, which npm ci checks.
  const npm = spawnSync(`npm version ${v} --no-git-tag-version --allow-same-version`, { cwd: root, shell: true });
  if (npm.status !== 0) fail(`npm version failed: ${npm.stderr}`);
  writeFileSync(paths.conf, read(paths.conf).replace(/("version"\s*:\s*")[^"]+(")/, `$1${v}$2`));
  writeFileSync(paths.cargo, read(paths.cargo).replace(cargoVersionRe, `$1${v}$3`));
  // Keep Cargo.lock in step so CI's --locked builds don't fail.
  spawnSync("cargo update --workspace --offline", { cwd: root, stdio: "ignore", shell: true });
  console.log(`Version set to ${v} in package.json, tauri.conf.json and Cargo.toml`);
}

if (opt.bump) {
  if (!opt.version) fail("Usage: npm run bump -- <version>, e.g. npm run bump -- 0.2.0");
  setVersion(opt.version);
  console.log(`
Next:
  1. Write release-notes/${opt.version}.md (what changed, for users)
  2. git commit -am "Release ${opt.version}"
  3. git tag v${opt.version} && git push && git push origin v${opt.version}
GitHub Actions then builds a draft release. Check it, then press Publish.`);
  process.exit(0);
}

if (opt.ci && opt.version) fail("--ci builds the version already in the files; bump it in a commit first.");

// ------------------------------------------------------------------ update feed

const PLACEHOLDER = "OWNER/REPO";
const feedRe = /^https:\/\/github\.com\/([^/]+\/[^/]+)\/releases\/latest\/download\/latest\.json$/;
const conf = JSON.parse(read(paths.conf));
const configured = conf.plugins?.updater?.endpoints?.[0]?.match(feedRe)?.[1];
const repoSlug =
  opt.repo ?? (configured && configured !== PLACEHOLDER ? configured : null) ?? process.env.GITHUB_REPOSITORY;
if (!repoSlug || !/^[\w.-]+\/[\w.-]+$/.test(repoSlug)) {
  fail(`Which GitHub repository hosts the releases? Pass --repo owner/name, or set
plugins.updater.endpoints in src-tauri/tauri.conf.json to
  https://github.com/<owner>/<repo>/releases/latest/download/latest.json`);
}
const [owner, repo] = repoSlug.split("/");
const endpoint = `https://github.com/${owner}/${repo}/releases/latest/download/latest.json`;

// ------------------------------------------------------------------ signing key

const env = { ...process.env };
if (!env.TAURI_SIGNING_PRIVATE_KEY) {
  const keyPath = join(homedir(), ".tauri", "smart-scheduler-updater.key");
  if (opt.ci || !existsSync(keyPath)) {
    fail(
      opt.ci
        ? `No updater key. On GitHub open Settings → Secrets and variables → Actions → New repository secret,
name it TAURI_SIGNING_PRIVATE_KEY and paste the contents of smart-scheduler-updater.key. Then re-run this job.`
        : `No updater key: set TAURI_SIGNING_PRIVATE_KEY or create ${keyPath}`,
    );
  }
  env.TAURI_SIGNING_PRIVATE_KEY = keyPath;
}
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= "";
// A wrong paste (the .pub file, the file's path) would only show up when signing, after the whole build.
const keyText = existsSync(env.TAURI_SIGNING_PRIVATE_KEY) ? read(env.TAURI_SIGNING_PRIVATE_KEY) : env.TAURI_SIGNING_PRIVATE_KEY;
if (!Buffer.from(keyText.trim(), "base64").toString("latin1").includes("secret key")) {
  fail("TAURI_SIGNING_PRIVATE_KEY isn't the updater's private key. It should hold the contents of smart-scheduler-updater.key, not of the .pub file.");
}

// ------------------------------------------------------------------ version checks

if (opt.version) setVersion(opt.version);
const found = versions();
const version = found["package.json"];
if (Object.values(found).some((v) => v !== version)) {
  fail(`Versions differ: ${JSON.stringify(found)}. Set one with npm run bump -- <version>`);
}
const tag = `v${version}`;
if (opt.ci && process.env.GITHUB_REF_NAME && process.env.GITHUB_REF_NAME !== tag) {
  fail(`Tag ${process.env.GITHUB_REF_NAME} doesn't match the version in the files (${version}).`);
}

// ------------------------------------------------------------------ notes

const notesFile = join(root, "release-notes", `${version}.md`);
if (opt.notes === null && existsSync(notesFile)) opt.notes = read(notesFile).trim();
const notes = opt.notes ?? "";

if (opt.check) {
  if (!notes) fail(`Write release-notes/${version}.md first (what changed, for users).`);
  console.log(`✓ Ready to build ${version}: key, versions, tag and notes are fine.`);
  process.exit(0);
}

// ------------------------------------------------------------------ build

console.log(`\nBuilding Smart Scheduler ${version} (updates from ${owner}/${repo})…\n`);
let buildCmd = "npx tauri build";
if (endpoint !== conf.plugins?.updater?.endpoints?.[0]) {
  // Point this build at the right feed without editing tauri.conf.json.
  mkdirSync(dirname(paths.configOverride), { recursive: true });
  writeFileSync(paths.configOverride, JSON.stringify({ plugins: { updater: { endpoints: [endpoint] } } }));
  buildCmd += ` --config "${paths.configOverride}"`;
}
// A single command string: npx is a .cmd script on Windows, which needs a shell.
const build = spawnSync(buildCmd, { cwd: root, env, stdio: "inherit", shell: true });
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
  // The updater looks for "<os>-<arch>-<installer>" first, so each install updates with its own installer type.
  platforms[`windows-x86_64-${a.key}`] = {
    signature: read(`${a.src}.sig`).trim(),
    url: `https://github.com/${owner}/${repo}/releases/download/${tag}/${a.name}`,
  };
}
platforms["windows-x86_64"] = platforms["windows-x86_64-nsis"];

const manifest = { version, notes, pub_date: new Date().toISOString(), platforms };
writeFileSync(join(out, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);

const files = [...assets.map((a) => a.name), "latest.json"];
console.log(`\n✓ Release files in ${out}:`);
for (const f of files) console.log(`    ${f}`);

// ------------------------------------------------------------------ publish

const hasGh = spawnSync("gh --version", { stdio: "ignore", shell: true }).status === 0;
if (opt.publish) {
  if (!hasGh) fail("--publish needs the GitHub CLI (https://cli.github.com). Upload the files by hand instead.");
  const ghArgs = ["release", "create", tag, ...files.map((f) => join(out, f)), "--repo", repoSlug];
  ghArgs.push("--title", `Smart Scheduler ${version}`, ...(notes ? ["--notes", notes] : ["--generate-notes"]));
  if (opt.draft) ghArgs.push("--draft");
  if (opt.ci) ghArgs.push("--verify-tag");
  execFileSync("gh", ghArgs, { stdio: "inherit", shell: false });
  console.log(
    opt.draft
      ? `\n✓ Draft release ${tag} created. Download and test it, then press Publish on GitHub; installed copies update after that.`
      : `\n✓ Published ${tag}. Installed copies will find it on their next check.`,
  );
} else {
  console.log(`
Next: create a release tagged ${tag} at
  https://github.com/${owner}/${repo}/releases/new
and attach the ${files.length} files above (latest.json included).${hasGh ? "\nOr run again with --publish to do it with the GitHub CLI." : ""}`);
}
