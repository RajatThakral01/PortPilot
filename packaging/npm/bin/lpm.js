#!/usr/bin/env node
// Runs the native `lpm` binary with the same arguments and terminal.
"use strict";

const fs = require("fs");
const { spawnSync } = require("child_process");
const { install, exe } = require("../install.js");

async function main() {
  if (!fs.existsSync(exe)) {
    await install();
  }
  const r = spawnSync(exe, process.argv.slice(2), { stdio: "inherit", windowsHide: false });
  if (r.error) throw r.error;
  process.exit(r.status === null ? 1 : r.status);
}

main().catch((e) => {
  console.error(`lpm: ${e.message}`);
  process.exit(1);
});
