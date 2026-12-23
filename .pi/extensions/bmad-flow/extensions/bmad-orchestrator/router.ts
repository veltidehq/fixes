// Decides the next stage of the story lifecycle (_bmad/custom/story-lifecycle.md) from the story and epic states.
import { decisionReportPath } from "./report.ts";
import type { EpicState, FlowConfig, NextStep, Stage, StoryState } from "./types.ts";

const LIFECYCLE = "_bmad/custom/story-lifecycle.md";

function stageFor(story: StoryState): { stage: Stage; reason: string } | { stop: string } {
  switch (story.specStatus) {
    case undefined:
    case "draft":
      // A normal story plans and builds in one Build session; a high-risk story stops after the plan for ATDD.
      return story.highRisk
        ? { stage: "plan", reason: "High-risk story without an approved plan." }
        : { stage: "build", reason: "Story without an approved plan; Build plans it, then implements it." };
    case "ready-for-dev":
      return story.highRisk && !story.atddDone
        ? { stage: "atdd", reason: "High-risk story: the acceptance tests come before the code." }
        : { stage: "build", reason: "The plan is approved." };
    case "in-progress":
    case "in-review":
      return { stage: "build", reason: `The spec status is ${story.specStatus}; Build resumes.` };
    case "done":
      if (story.highRisk && story.codeReview !== "passed") {
        return { stage: "review", reason: "High-risk story: Code Review runs in a new session with the review model." };
      }
      if (story.highRisk && story.testReview !== "passed") {
        return { stage: "test-review", reason: "High-risk story: the TEA test review checks the tests after Code Review." };
      }
      return { stage: "close", reason: "Build and review are complete; the story needs its push, CI result and status." };
    default:
      return { stop: `Story ${story.id} has the unknown spec status '${story.specStatus}' in ${story.specPath}.` };
  }
}

/** The kickoff line that tells every workflow to take the recommended option instead of waiting. */
export const UNATTENDED = `Unattended run: follow ${LIFECYCLE} ("Unattended loop"): Daniel is asleep, so take the recommended option at every checkpoint, menu and question.`;

function closePrompt(story: StoryState, label: string): string {
  const codeql = story.highRisk
    ? " This story is high risk: also run `mise run check:codeql` and fix each result before the push."
    : "";
  return [
    `${label} Close the story.`,
    `Read ${LIFECYCLE} (step "Done" and "Deferred work") and _bmad/custom/jj-vcs.md ("Pushing") completely, then follow them:`,
    `1. Run \`mise run check\` on the final patch and read the result.${codeql} Confirm that the \`mise run dev\` deployment serves the final patch, then run \`mise run e2e\` against it (story-lifecycle.md "Dev environment"). If \`localhost:8080/readyz\` does not answer 200, stop and report it.`,
    "2. Push the story as those rules say.",
    "3. Read the `ci-gate` result for the pushed commit through the GitHub Actions MCP. `ci-gate` includes CodeQL. Wait until the run is complete.",
    `4. When \`ci-gate\` is green, set the story to \`done\` in sprint-status.yaml and in Linear, with its activity note (_bmad/custom/linear-workflow.md). Record the CI run in ${story.specPath}. Resolve or re-own each open deferred-work entry that this story owns.`,
    "5. Run `mise run clean`, so that only the latest build stays on the disk.",
    "Do not do the epic end steps: the loop runs the epic trace stage after the last story of an epic.",
    "If a check or `ci-gate` fails, fix the defect or stop and report it. Never mark the story done on a red result.",
  ].join("\n");
}

function tracePrompt(epic: EpicState, label: string): string {
  return [
    `/skill:bmad-testarch-trace epic ${epic.epic} ${label} Epic ${epic.epic} end: every story of the epic is done.`,
    `1. Trace each acceptance criterion of the epic's stories to its tests and their latest CI result. Write the gate decision (PASS, CONCERNS or FAIL) to ${epic.tracePath}, with \`epic_end: 'pending'\` in its frontmatter from the first write.`,
    `2. Read the decision report ${decisionReportPath(epic.epic)}: it lists every unattended decision and every open deferred entry of the epic. Add a summary line for each item that needs Daniel to the trace report, under "For Daniel".`,
    `3. Then do the epic end steps of ${LIFECYCLE} ("Epic end") and _bmad/custom/jj-vcs.md ("Epic end"): push \`develop\` one time, wait for a green \`ci-gate\`, and write the commands for \`main\` and the tag, with the ID of the pushed commit, under "For Daniel". Never run them.`,
    "If the decision is FAIL, write the reason under \"For Daniel\" and no commands.",
    "4. When `ci-gate` is green, set `epic_end: 'complete'` as the last step: the loop then ends this session and starts the next epic. If `ci-gate` is red, keep `pending`, write no commands, and report the reason.",
  ].join("\n");
}

function promptFor(story: StoryState, stage: Stage, config: FlowConfig, epic?: EpicState): string {
  const label = `BMAD loop, story ${story.id} (${story.key}), stage ${stage}.${config.unattended ? ` ${UNATTENDED}` : ""}`;
  const approval = config.unattended ? "approve the plan under the unattended rule" : "Daniel approves the plan";
  switch (stage) {
    case "plan":
      return `/skill:bmad-build Story ${story.id} (${story.key}) from sprint-status.yaml. ${label} This story is high risk (${LIFECYCLE}): ${approval}, then stop. The loop runs ATDD next.`;
    case "atdd":
      return `/skill:bmad-testarch-atdd ${story.specPath} ${label} Stop when the failing acceptance tests are written. The loop resumes Build next.`;
    case "build": {
      const target = story.specStatus === undefined ? `Story ${story.id} (${story.key}) from sprint-status.yaml.` : story.specPath;
      const next = story.highRisk ? "Code Review" : "the close stage";
      return `/skill:bmad-build ${target} ${label} Do not push and do not close the story. The loop runs ${next} next.`;
    }
    case "review":
      return `/skill:bmad-code-review ${story.specPath} ${label} Record the verdict in the spec frontmatter as code_review: 'passed' or code_review: 'changes-requested'. Do not push and do not close the story. The loop runs the TEA test review next.`;
    case "test-review":
      return `/skill:bmad-testarch-test-review ${story.specPath} ${label} Review the story's tests against its AC-to-test table. Record the verdict in the spec frontmatter as test_review: 'passed' or test_review: 'changes-requested'; for changes, also set the spec status to in-progress, so that Build fixes the tests. Do not push and do not close the story. The loop runs the close stage next.`;
    case "close":
      return closePrompt(story, label);
    case "trace":
      if (!epic) throw new Error(`The trace stage of story ${story.id} has no epic state.`);
      return tracePrompt(epic, label);
  }
}

/** The first epic whose stories are all done but which has no trace yet; an epic marked done is closed. */
function epicToTrace(stories: StoryState[], epics: EpicState[]): { epic: EpicState; last: StoryState } | undefined {
  for (const epic of epics) {
    const own = stories.filter((story) => story.epic === epic.epic);
    if (own.length === 0 || own.some((story) => story.sprintStatus !== "done")) continue;
    if (epic.traced || epic.status === "done") continue;
    return { epic, last: own[own.length - 1] };
  }
  return undefined;
}

export function decideNextStep(stories: StoryState[], config: FlowConfig, epics: EpicState[] = []): NextStep {
  if (stories.length === 0) {
    return { kind: "stop", reason: "No sprint status with stories was found. Run bmad-sprint-planning first." };
  }
  const story = stories.find((candidate) => candidate.sprintStatus !== "done");
  const trace = epicToTrace(stories, epics);
  // An epic trace comes before the first story of a later epic.
  if (trace && (!story || Number(trace.epic.epic) < Number(story.epic))) {
    return {
      kind: "run",
      story: trace.last,
      stage: "trace",
      reason: `Every story of epic ${trace.epic.epic} is done; the epic end needs its trace.`,
      prompt: promptFor(trace.last, "trace", config, trace.epic),
    };
  }
  if (!story) return { kind: "stop", reason: "Every story in sprint-status.yaml is done." };

  const decision = stageFor(story);
  if ("stop" in decision) return { kind: "stop", reason: decision.stop };
  return { kind: "run", story, stage: decision.stage, reason: decision.reason, prompt: promptFor(story, decision.stage, config) };
}
