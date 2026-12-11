#!/usr/bin/env node
// A helper for the macOS VoiceOver pass of issue #5 (#668): walks through the scenarios of a
// protocol file (S1–S28), records what VoiceOver says while you carry out each one, and writes
// a Markdown report with the steps, the expectation, the spoken text and *your* verdict.
//
// It assists the human pass; it does not judge anything. The verdict of every scenario is typed
// by the person, and the report says "Not verified" until they have.
//
//   node scripts/vo-log.mjs --protocol plan/screenreader/72-sr-voiceover.md \
//        --out plan/screenreader/vo-report-2026-12-06.md [--only S1,S5,S20] [--grid-version 0.25.0]
//
// How it hears VoiceOver: VoiceOver's AppleScript interface (`last phrase`) is polled every
// `--interval` ms (default 150) while you work in Safari. Phrases spoken while this terminal is
// the frontmost app are dropped, so switching back to press Enter is not logged. Needs, once:
// VoiceOver Utility → General → "Allow VoiceOver to be controlled with AppleScript", and the
// terminal under System Settings → Privacy & Security → Accessibility (to read the frontmost app).
//
// Limits, stated because they decide how far to trust the log: polling sees the *last* phrase,
// so a phrase spoken and replaced inside one interval is missed, and the same phrase twice in
// a row is logged once. Read the log as a memory aid; the ears are the instrument.
//
// `--mock <file>` replaces VoiceOver by a file of `app<TAB>phrase` lines, one per poll (used to
// test the helper itself, on any machine).
import { execFile, execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, appendFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { parseArgs } from "node:util";

const { values: opt } = parseArgs({
  options: {
    protocol: { type: "string", default: "plan/screenreader/72-sr-voiceover.md" },
    out: { type: "string" },
    only: { type: "string" },
    "grid-version": { type: "string", default: "" },
    interval: { type: "string", default: "150" },
    mock: { type: "string" },
    help: { type: "boolean", short: "h", default: false },
  },
});
if (opt.help) {
  console.log(readFileSync(new URL(import.meta.url), "utf8").split("\n").filter((l) => l.startsWith("//")).map((l) => l.slice(3)).join("\n"));
  process.exit(0);
}

/** Scenario rows of the protocol: `| S12 | … | steps | expectation | result | note |`. */
export function parseScenarios(markdown) {
  const out = [];
  let section = "";
  for (const line of markdown.split("\n")) {
    const h = /^#{2,3}\s+(.*)$/.exec(line);
    if (h) section = h[1].trim();
    if (!/^\|\s*S\d+[a-z]?\s*\|/.test(line)) continue;
    const cells = line.replace(/^\||\|\s*$/g, "").split("|").map((c) => c.trim());
    // The last two cells are the result and the note, to be filled in; steps and expectation precede them.
    if (cells.length < 4) continue;
    out.push({
      id: cells[0],
      section,
      page: cells.length > 5 ? cells[1] : "",
      steps: cells[cells.length - 4],
      expect: cells[cells.length - 3],
    });
  }
  return out;
}

const scenariosAll = parseScenarios(readFileSync(opt.protocol, "utf8"));
const only = opt.only ? new Set(opt.only.split(",").map((s) => s.trim())) : null;
const scenarios = scenariosAll.filter((s) => !only || only.has(s.id));
if (scenarios.length === 0) {
  console.error(`No scenarios found in ${opt.protocol}${only ? " for " + [...only].join(",") : ""}.`);
  process.exit(2);
}

// --- The speech source -------------------------------------------------------------------

// `frontApp`, not `front`: `front` is an AppleScript keyword (an insertion point), and setting it
// fails with -10006. Nothing spoken yet is `missing value`, which is no phrase.
const SCRIPT = `
tell application "System Events" to set frontApp to name of first process whose frontmost is true
tell application "VoiceOver" to set p to content of last phrase
if p is missing value then set p to ""
return frontApp & (ASCII character 9) & p`;

let mockLines = null;
if (opt.mock) mockLines = readFileSync(opt.mock, "utf8").split("\n").filter((l) => l.length > 0);

function sample() {
  if (mockLines) {
    const l = mockLines.shift();
    if (l === undefined) return Promise.resolve({ app: "mock", phrase: "" });
    const [app, ...rest] = l.split("\t");
    return Promise.resolve({ app, phrase: rest.join("\t") });
  }
  return new Promise((resolve, reject) => {
    execFile("osascript", ["-e", SCRIPT], { timeout: 4000 }, (err, stdout) => {
      if (err) return reject(err);
      const [app, ...rest] = stdout.replace(/\n$/, "").split("\t");
      resolve({ app, phrase: rest.join("\t") });
    });
  });
}

let terminalApp;
try {
  const first = await sample();
  terminalApp = mockLines ? "terminal" : first.app;
} catch (e) {
  console.error(
    "Cannot read VoiceOver's last phrase: " + (e.stderr || e.message).trim() + `
  - Is VoiceOver on (⌘F5)?
  - VoiceOver Utility → General → "Allow VoiceOver to be controlled with AppleScript"
  - Is this terminal allowed under System Settings → Privacy & Security → Accessibility / Automation?`,
  );
  process.exit(2);
}

// What was heard since the last scenario ended: [{ t: ms, text }].
let heard = [];
let last = "";
let running = true;
const t0 = Date.now();
(async () => {
  while (running) {
    try {
      const { app, phrase } = await sample();
      if (app !== terminalApp && phrase && phrase !== last) heard.push({ t: Date.now() - t0, text: phrase });
      if (phrase) last = phrase;
    } catch {
      // A missed sample is a missed sample; the next one follows.
    }
    await new Promise((r) => setTimeout(r, Number(opt.interval)));
  }
})();

// --- The walk-through --------------------------------------------------------------------

const sh = (cmd, args) => {
  try { return execFileSync(cmd, args, { encoding: "utf8" }).trim(); } catch { return "?"; }
};
const today = new Date().toISOString().slice(0, 10);
const outFile = opt.out ?? `plan/screenreader/vo-report-${today}.md`;
const rl = createInterface({ input: process.stdin, output: process.stdout });
const lines = rl[Symbol.asyncIterator]();
const ask = async (q) => {
  process.stdout.write(q);
  const { value, done } = await lines.next();
  if (done) throw new Error("input ended");
  return value.trim();
};

writeFileSync(
  outFile,
  `# VoiceOver pass — ${today}

Written by \`scripts/vo-log.mjs\` (#668). The spoken text is what VoiceOver's AppleScript interface
reported while the scenario ran — polled, so it can miss a phrase that was replaced within one poll
and shows the same phrase twice in a row once. **The verdict of each scenario is the tester's**; a
scenario without one is *not verified*. This report assists the pass of #5; it does not replace it.

| | |
|---|---|
| macOS | ${sh("sw_vers", ["-productVersion"])} |
| Safari | ${sh("osascript", ["-e", 'version of application "Safari"'])} |
| opengrid | ${opt["grid-version"] || "(not given: --grid-version)"} |
| Protocol | \`${opt.protocol}\` |

Legend: ✓ as expected · teilw. correct in the core, with a limit · ✗ wrong or missing · – not tested
`,
);

const summary = [];
console.log(`\n${scenarios.length} scenarios → ${outFile}. VoiceOver must be on; work in Safari, come back here to press Enter.`);
console.log(`Verdict per scenario: ok / teilw / fail / skip.  q = stop here and keep what is written.\n`);

for (const [i, s] of scenarios.entries()) {
  console.log(`\n── ${s.id} (${i + 1}/${scenarios.length}) ${s.section}${s.page ? "  " + s.page : ""}`);
  console.log(`Steps:  ${s.steps}\nExpect: ${s.expect}`);
  heard = []; // what was said before this prompt belongs to nothing
  const go = await ask("Do the steps in Safari, then come back here and press Enter (q = stop): ");
  if (go === "q") break;
  await new Promise((r) => setTimeout(r, Number(opt.interval) * 2)); // the last phrase may still be arriving
  const spoken = heard;
  heard = [];
  console.log(`Heard ${spoken.length} phrase(s):`);
  for (const p of spoken) console.log(`  ${(p.t / 1000).toFixed(1)}s  ${p.text}`);
  let verdict;
  for (;;) {
    verdict = (await ask("Verdict [ok/teilw/fail/skip]: ")).toLowerCase();
    if (["ok", "teilw", "fail", "skip"].includes(verdict)) break;
  }
  const note = await ask("Note (what exactly was wrong or odd; Enter = none): ");
  const mark = { ok: "✓", teilw: "teilw.", fail: "✗", skip: "–" }[verdict];
  summary.push({ id: s.id, mark });
  appendFileSync(
    outFile,
    `\n## ${s.id} — ${mark}\n\n${s.section}${s.page ? " · " + s.page : ""}\n\n**Steps:** ${s.steps}\n\n**Expected:** ${s.expect}\n\n**Spoken** (${spoken.length}):\n\n` +
      (spoken.length ? spoken.map((p) => `- \`${(p.t / 1000).toFixed(1)}s\` ${p.text}`).join("\n") : "- (nothing recorded)") +
      `\n\n**Verdict:** ${mark}${note ? "\n\n**Note:** " + note : ""}\n`,
  );
}

const rest = scenarios.filter((s) => !summary.some((x) => x.id === s.id)).map((s) => s.id);
appendFileSync(
  outFile,
  `\n## Summary\n\n| Scenario | Verdict |\n|---|---|\n${summary.map((x) => `| ${x.id} | ${x.mark} |`).join("\n")}\n` +
    (rest.length ? `\nNot reached (not verified): ${rest.join(", ")}\n` : ""),
);
running = false;
rl.close();
console.log(`\nReport: ${outFile}`);
