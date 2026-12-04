// Fails if production source uses console.log (AGENTS.md convention).
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
const bad = [];
const walk = (d) => readdirSync(d).forEach((f) => {
  const p = join(d, f);
  if (statSync(p).isDirectory()) return walk(p);
  if (/\.(ts|tsx)$/.test(p) && /console\.log\(/.test(readFileSync(p, "utf8"))) bad.push(p);
});
walk("src");
if (bad.length) { process.stderr.write(`console.log found in:\n${bad.join("\n")}\n`); process.exit(1); }
