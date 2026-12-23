// The epic-end decision report: every unattended decision and every open deferred entry of an epic, for Daniel (retro DD-2).
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import type { StoryState } from "./types.ts";

const LEDGER = join("_bmad-output", "implementation-artifacts", "deferred-work.md");

export function decisionReportPath(epic: string): string {
  return join("_bmad-output", "implementation-artifacts", `epic-${epic}-unattended-decisions.md`);
}

export interface DeferredEntry {
  id: string;
  summary: string;
  status: string;
  owner: string;
  source: string;
  severity: string;
}

/** Parses the deferred-work ledger: one `## DW-<n>: <summary>` heading and `- Field: value` lines per entry. */
export function readLedger(text: string): DeferredEntry[] {
  const entries: DeferredEntry[] = [];
  for (const block of text.split(/^(?=## DW-\d+:)/m)) {
    const heading = block.match(/^## (DW-\d+): (.+)$/m);
    if (!heading) continue;
    const field = (name: string) => block.match(new RegExp(`^- ${name}: (.+)$`, "m"))?.[1].trim() ?? "";
    entries.push({
      id: heading[1],
      summary: heading[2].trim(),
      status: field("Status"),
      owner: field("Owner"),
      source: field("Source"),
      severity: field("Severity"),
    });
  }
  return entries;
}

function unattendedLines(cwd: string, story: StoryState): string[] {
  const path = join(cwd, story.specPath);
  if (!existsSync(path)) return [];
  return readFileSync(path, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.includes("Unattended"))
    .map((line) => line.replace(/^\s*[-|]\s*/, "").replace(/\s*\|\s*$/, "").replaceAll(" | ", " · "));
}

function cell(text: string): string {
  return text.replaceAll("|", "\\|");
}

/** The report text. `now` is a parameter so that a test gets a stable result. */
export function buildDecisionReport(cwd: string, epic: string, stories: StoryState[], now: Date): string {
  const own = stories.filter((story) => story.epic === epic);
  const lines = [
    `# Epic ${epic}: unattended decisions and open deferred work`,
    "",
    `The BMAD loop wrote this report on ${now.toISOString().slice(0, 10)} (\`/bmad-decisions ${epic}\` writes it again).`,
    "Daniel reviews it at the epic end (retro DD-2). Each decision is in the spec Change Log or review findings.",
    "",
    "## Unattended decisions",
    "",
  ];

  let decisions = 0;
  for (const story of own) {
    const found = unattendedLines(cwd, story);
    if (found.length === 0) continue;
    decisions += found.length;
    lines.push(`### Story ${story.id}: ${story.title?.replace(/^Story\s+\d+\.\d+:\s*/, "") ?? story.key}`, "");
    lines.push(`Spec: \`${story.specPath}\`${story.highRisk ? " (high risk)" : ""}`, "");
    lines.push(...found.map((line) => `- ${line}`), "");
  }
  if (decisions === 0) lines.push("None.", "");

  const ledgerPath = join(cwd, LEDGER);
  const open = existsSync(ledgerPath)
    ? readLedger(readFileSync(ledgerPath, "utf8")).filter(
        (entry) => entry.status === "open" && new RegExp(`\\bStory ${epic}\\.\\d+\\b`).test(entry.source),
      )
    : [];
  lines.push("## Open deferred work from this epic", "");
  if (open.length === 0) {
    lines.push("None.", "");
  } else {
    lines.push("| ID | Severity | Owner | Summary |", "| --- | --- | --- | --- |");
    lines.push(...open.map((entry) => `| ${entry.id} | ${cell(entry.severity)} | ${cell(entry.owner)} | ${cell(entry.summary)} |`), "");
  }
  lines.push(`Totals: ${decisions} unattended decisions; ${open.length} open deferred entries; ${own.length} stories in the epic.`, "");
  return lines.join("\n");
}

/** Writes the report and returns its project-relative path. */
export function writeDecisionReport(cwd: string, epic: string, stories: StoryState[], now = new Date()): string {
  const relative = decisionReportPath(epic);
  const path = join(cwd, relative);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, buildDecisionReport(cwd, epic, stories, now), "utf8");
  return relative;
}
