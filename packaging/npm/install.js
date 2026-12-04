#!/usr/bin/env node
// Downloads the prebuilt `lpm` binary for this OS/CPU into ./vendor and checks
// its SHA-256 against SHA256SUMS. Runs as `postinstall`, and again from
// bin/lpm.js if the binary is missing (e.g. installed with --ignore-scripts).
//
// Download folder: $LPM_DOWNLOAD_URL, else package.json "lpm.downloadUrl".
"use strict";

const fs = require("fs");
const os = require("os");
const path = require("path");
const crypto = require("crypto");
const { execFileSync } = require("child_process");

const pkg = require("./package.json");
const vendor = path.join(__dirname, "vendor");
const exe = path.join(vendor, process.platform === "win32" ? "lpm.exe" : "lpm");

function target() {
  const cpu = { x64: "x86_64", arm64: "aarch64" }[process.arch];
  const triple = {
    win32: "pc-windows-msvc",
    darwin: "apple-darwin",
    linux: "unknown-linux-musl",
  }[process.platform];
  if (!cpu || !triple) {
    throw new Error(`lpm has no prebuilt binary for ${process.platform}/${process.arch}`);
  }
  return `${cpu}-${triple}`;
}

function get(url, redirects = 5) {
  const lib = url.startsWith("https:") ? require("https") : require("http");
  return new Promise((resolve, reject) => {
    lib
      .get(url, { headers: { "User-Agent": "portpilot-npm-installer" } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location && redirects > 0) {
          res.resume();
          return resolve(get(new URL(res.headers.location, url).toString(), redirects - 1));
        }
        if (res.statusCode !== 200) {
          res.resume();
          return reject(new Error(`GET ${url} -> HTTP ${res.statusCode}`));
        }
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () => resolve(Buffer.concat(chunks)));
        res.on("error", reject);
      })
      .on("error", reject);
  });
}

/** Unpacks a .zip (Windows) or .tar.gz into `dir`. */
function extract(file, dir) {
  if (!file.endsWith(".zip")) {
    execFileSync("tar", ["-xzf", file, "-C", dir], { stdio: "ignore" });
    return;
  }
  // Windows' own bsdtar reads zip; a Git/MSYS `tar` earlier on PATH does not.
  const sysTar = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
  try {
    execFileSync(sysTar, ["-xf", file, "-C", dir], { stdio: "ignore" });
  } catch {
    execFileSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", "Expand-Archive -LiteralPath $env:LPM_ZIP -DestinationPath $env:LPM_DIR -Force"],
      { stdio: "ignore", env: { ...process.env, LPM_ZIP: file, LPM_DIR: dir } }
    );
  }
}

async function install() {
  const base = (process.env.LPM_DOWNLOAD_URL || (pkg.lpm && pkg.lpm.downloadUrl) || "").replace(/\/+$/, "");
  if (!base || /\{\{/.test(base)) {
    throw new Error("download location not configured: set LPM_DOWNLOAD_URL");
  }
  const t = target();
  const asset = `lpm-${t}.${process.platform === "win32" ? "zip" : "tar.gz"}`;
  // A web URL, or a local/network folder holding the release files.
  const read = /^https?:\/\//.test(base) ? (n) => get(`${base}/${n}`) : async (n) => fs.readFileSync(path.join(base, n));
  const [archive, sums] = await Promise.all([read(asset), read("SHA256SUMS")]);
  const line = sums
    .toString("utf8")
    .split(/\r?\n/)
    .find((l) => l.trim().split(/\s+/).pop().replace(/^\*/, "") === asset);
  if (!line) throw new Error(`SHA256SUMS has no entry for ${asset}`);
  const expected = line.trim().split(/\s+/)[0].toLowerCase();
  const actual = crypto.createHash("sha256").update(archive).digest("hex");
  if (expected !== actual) throw new Error(`checksum mismatch for ${asset}`);

  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "lpm-npm-"));
  try {
    const file = path.join(tmp, asset);
    fs.writeFileSync(file, archive);
    extract(file, tmp);
    const name = path.basename(exe);
    const found = fs.readdirSync(tmp, { recursive: true }).map(String).find((p) => path.basename(p) === name);
    if (!found) throw new Error(`${name} not found in ${asset}`);
    fs.mkdirSync(vendor, { recursive: true });
    fs.copyFileSync(path.join(tmp, found), exe);
    fs.chmodSync(exe, 0o755);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  return exe;
}

module.exports = { install, exe };

if (require.main === module) {
  install().then(
    () => console.log(`lpm ${pkg.version} installed. Run: lpm`),
    (e) => {
      console.error(`lpm: ${e.message}`);
      process.exit(1);
    }
  );
}
