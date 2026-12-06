// Writes the measured size of each shipped WASM module against its peakmark.toml
// budget as a Markdown table (#665). CI appends it to $GITHUB_STEP_SUMMARY.
// Usage: node scripts/peakmark-summary.mjs >> "$GITHUB_STEP_SUMMARY"
// Needs `peakmark` on the PATH and the modules in target/peakmark/ (measure-modules.sh).
import { spawnSync } from "node:child_process";

const run = spawnSync("peakmark", ["check", "--json"], { encoding: "utf8", maxBuffer: 1 << 28 });
let report;
try {
  report = JSON.parse(run.stdout);
} catch {
  console.log("## WASM module budgets\n\n`peakmark check` produced no report (exit " + run.status + ").");
  console.log("\n```\n" + (run.stderr || run.stdout).slice(0, 2000) + "\n```");
  process.exit(0);
}

const kb = (n) => (n / 1000).toFixed(1) + " kB";
const mib = (n) => (n / 1048576).toFixed(1) + " MiB";
const cell = (v, b, fmt) => (v === undefined ? "–" : b === undefined ? fmt(v) : `${fmt(v)} / ${fmt(b)}`);
const rows = report.modules.map((m) => {
  const v = m.values ?? {};
  const b = m.budget ?? {};
  const over = (m.violations ?? []).length > 0;
  const pct = b.brotli ? ` (${((v.brotli / b.brotli) * 100).toFixed(1)} %)` : "";
  return `| ${over ? "❌" : "✅"} \`${m.name}\` | ${cell(v.brotli, b.brotli, kb)}${pct} | ${cell(v.peak_memory, b.peak_memory, mib)} |`;
});
console.log("## WASM module budgets\n");
console.log(`Verdict: **${report.verdict}** (measured / budget in \`peakmark.toml\`; brotli at quality 11)\n`);
console.log("| Module | Brotli | Peak memory |\n|---|---:|---:|");
console.log(rows.join("\n"));
for (const m of report.modules) {
  for (const x of m.violations ?? []) console.log(`\n- \`${m.name}\`: ${typeof x === "string" ? x : JSON.stringify(x)}`);
}
