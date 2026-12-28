# Agent readiness: Fixes

How a coding agent finds its own mistakes here: which check runs, what it catches and how we know that
it works. Owner: Daniel decides, Vera (`bmad-agent-steward`) maintains.

## Status

**building** (2026-12-25). The local loops are proven, except the items in
[Deferred](#deferred-with-the-event-that-ends-it). The score is above the agreed 8/10. Open before `ready`: the first
run of the job `e2e` on our own runners (L11), and Daniel's acceptance.

Daniel starts the story loop before `ready` (S1).

## Decisions

Agreed with Daniel on 2026-12-23. The base is the setup of Armoury, reduced to what Fixes needs.

| ID | Decision |
| --- | --- |
| A1 | Agents work directly on Daniel's Mac, with mise. This is **not sandboxed**. A devcontainer was offered and declined |
| A2 | The broad GitHub token in agent sessions is an accepted risk until 2027-02-06. Then replace it with a token for this repository only |
| A3 | GitHub Actions, with mise tasks as the one place for the logic. No Dagger. Changed on 2026-12-25 (S2): only the job `e2e` uses our own runners, `veltide-arc`; every other job uses GitHub-hosted runners |
| A4 | Tests that need a container run only in CI. A story pushes one time, at its close, so such a failure shows late. If it hurts, start a local Podman machine |
| A5 | The planning documents stay private in `_bmad-output/`, outside this public repository. **They have no backup until Daniel chooses a place** |
| A7 | The dev loop and the job `e2e` run on Daniel's Okteto, as for Armoury (S2) |
| A6 | `main` needs a green `ci-gate`. Only Daniel moves `main` |

## Principles

| ID | Principle | Weight |
| --- | --- | --- |
| P1 | Code that changes together stays together; modules call each other only as the architecture permits | critical |
| P2 | Security and supply chain | critical |
| P3 | Type safety | critical |
| P4 | Tests that can fail | important |
| P5 | Delivery speed | important |
| P6 | Documentation | lightweight |

Conflict between speed and complete checks: the local gate has everything that needs no container and
must stay below 5 minutes. Slow steps move to CI. They are not removed.

## Rules and their enforcement

`gate` means `mise run check`, which CI also runs. `edit` means that Pi refuses the write.

| Rule | For | Text | Enforced by |
| --- | --- | --- | --- |
| R1 | P1 | No `utils/`, `helpers/`, `common/`; a file has 500 lines or less, with a warning above 300, and opens with a purpose line; no log file in `docs/` | edit (folders; warning after the write); gate `structure` |
| R2 | P1 | No global state; `anyhow` only in `main.rs` | gate `structure` |
| R3 | P1 | Only the module calls and crate owners in `mise-tasks/check/modules.json` | gate `structure` |
| R4 | P3 | No manual change in a `generated/` folder | edit; gate `web` (`generated.test.ts` compares the client with `api/openapi.yaml`) |
| R5 | P3 | No warnings, `unwrap`, `expect` or `unsafe` outside tests; no lint switched off | gate `rust`, `web`, `structure` |
| R6 | P2 | Exact versions and committed lockfiles | gate `pins` |
| R7 | P2 | No secret in the repository | gate `secrets`; GitHub push protection |
| R8 | P2 | No known vulnerable, unlicensed or unsigned dependency | gate `rust` (cargo-deny), `web` (npm signatures) |
| R9 | P4 | Tests pass; none is skipped, ignored or focused | gate `rust`, `web` (Vitest and Playwright), `structure` |
| R10 | P4 | Container tests run in CI and cannot be empty once there is Rust code | CI job `containers` |
| R11 | P2 | Workflows are read-only, hide no failure and give no secret to a fork; `ci-gate` needs every job. Only `e2e` may use `veltide-arc`, and only for a push to `develop` | gate `workflows`; the runner group on GitHub |
| R12 | P6 | `AGENTS.md` is the only context file for agents | edit |
| R13 | P4 | No merge to `main` without a green `ci-gate` | GitHub ruleset "main: require ci-gate", no bypass |

Manual checks in the review of each story, because no reliable check exists yet:

- **M1:** wiring only in `main.rs`; a trait only for a second implementation or an agreed boundary.
- **M2:** no credential, Signal text or prompt in a log.
- **M3:** each acceptance criterion has a test that can fail.
- **M4:** the container tests that a story needs really ran in its CI run.

## Feedback loops

Times are from 2026-12-23. The proofs with product code are from Story 1.1.

| Loop | Mistake | Where the agent sees it | Proof |
| --- | --- | --- | --- |
| L1 | Type or lint error while editing | pi-lens, after each write | Seen for TOML, JSON, YAML, TypeScript and Svelte (a planted type error in `+page.svelte` was refused at line 2). **Rust: only on demand.** A planted type error in `httpapi/mod.rs` gave no diagnostic after two writes. `lens_diagnostics` with `source=lsp` named the file, the line and both types; its first call timed out while `rust-analyzer` started (2026-12-25) |
| L2 | File in a forbidden folder | The write is refused with the reason | A write to `server/src/utils/probe.rs` was refused with R1 |
| L3 | Forbidden module call, skipped test, lint switched off | `check:structure`, file and line | `checks.test.mjs` plants 12 mistakes and accepts the correct form. Below 1 s |
| L4 | Floating version, unsafe workflow, secret | `check:pins`, `check:workflows`, `check:secrets` | `checks.test.mjs` plants 14 mistakes. During the build, the gate also found an unpinned `shellcheck`, and a test found that `if: false` was not refused. Both are repaired |
| L5 | `unwrap` in Rust code | `check:rust`, clippy with file and line | Throwaway crate: failed in 1.1 s at `lib.rs:4`, passed after the repair |
| L6 | Wrong Rust behaviour | `check:rust`, nextest with expected and actual value | Throwaway crate: `left: 1, right: 2` in 5.7 s, passed after the repair |
| L7 | Wrong web code | `check:web` | Planted in a copy of `web/`: a type error (`svelte-check`, file and line), an unused variable (ESLint, file and line) and an image from another address (Vitest, with the address). Each failed |
| L8 | Failure only in CI, or a container test | `gh run view --log-failed` | CI run 51461349047 on 2026-12-23: a forbidden module call failed in the job `check` after 20 s, and `gh` showed the file, line and rule. Container tests, 2026-12-24: the traffic test failed in CI run 51485592906 after 11 minutes, and `gh` showed the packet and the capture. After the repair, both passed in run 51490834538 |
| L10 | A change that does not work in the running system | `mise run dev`, and `mise run e2e` | See S2: 11 to 17 s after a Rust change, 8 to 14 s after a change of the interface |
| L11 | A deployment that does not work | CI job `e2e`, only on `develop` | `mise run ci:e2e` from the Mac: failed on a wrong check, showed the pods and deleted its namespace; passed in 8.5 minutes after the repair. **On our own runners: not proven yet**, the first push of `develop` proves it |
| L9 | A failed or skipped job that looks green | `ci-gate` | The same run: `ci-gate` failed because `check` failed. A skipped job was refused in a local test |

The full gate took 55 s on 2026-12-23 and 81 s on 2026-12-24 with the browser tests, with the Rust dependencies already built.

## Deferred, with the event that ends it

| ID | Item | Trigger |
| --- | --- | --- |
| D3 | Rust diagnostics that arrive after a write without a question. Until then, ask `lens_diagnostics` or run `check:rust` | pi-lens reports them |
| D4 | Renovate for the pinned versions. `renovate.json` is not useful before the app is installed for `veltidehq` | Daniel installs the app |
| D5 | `SECURITY.md` and private vulnerability reports on GitHub | Before the first public release (Epic 9) |
| D6 | Prompt-injection cases, hostile Plugin and isolation test in CI | The stories that build them |
| D7 | Coverage measurement | A review finds untested logic two times |

Done: the accessibility check of **D6** in Story 1.2. `web/src/accessibility.browser.ts` runs axe with the WCAG 2.1 A and AA
rules on each page, in both themes, at 1440, 1279 and 320 px, and checks the focus ring and the tab order. It is part of
`check:web`, so CI runs it too. In the story it found a link with a contrast of 1.16. It passed in CI run 51490834538.
Playwright downloads its Chromium by version, without a signature check.

Done: **D2** in Story 1.3. `web/src/lib/api/generated.test.ts` makes the client again from `api/openapi.yaml` and
fails when the saved file differs. A planted change in the contract failed the test.

Done: **D1** in Story 1.1. The job `codeql` analyses Rust, TypeScript and Actions without an upload, because
an upload needs a write permission. Its last step prints and fails on each result. The same analysis on
this Mac (CodeQL 2.27.4) gave no result, and a planted result failed the step. In CI it ran for the first
time in run 51474920015, without a result. Since Story 2.1, `mise run codeql` does the same analysis before a push, because
CI refused test code at three closes. On 2026-12-28 it gave no result, and it failed on a planted `document.write`.

## Environment and threat model

- **Boundary:** none. An agent has all rights of Daniel's macOS user: files, SSH keys, the GitHub token
  and each Kubernetes context.
- **Rules that limit it, all of them soft:** jj only, no push of `main`, a push of `develop` only at a
  story close, and no production credential on this machine.
- **Network:** not limited.
- **Pull requests from outside:** each run needs an approval. Workflows have a read-only token, no
  secrets and only GitHub-hosted runners.
- **Our own runners (`veltide-arc`):** GitHub gives them only to `ci.yml` on `develop` of `fixes` and `infra`, so a pull
  request cannot use them, also after an approval. Each job has a new pod. A network policy permits the internet, Okteto and
  the dev cluster, and no other private address. **Accepted risk:** the runners have the Okteto token that Armoury also uses,
  so bad code on `develop`, for example a dependency, can reach the namespaces of all three products.
  Proof of the policy on 2026-12-25, with a probe pod that had the labels of these runners: GitHub, Okteto and the dev
  cluster answered. Two other apps on the gateway of Okteto, the cluster API, a node, a kubelet and another pod did not.
  A pod without the labels reached all of them.
- **Setup from nothing:** `mise install`, then `mise run check`.

## Agent surface

| Part | Where |
| --- | --- |
| Context | `AGENTS.md`, `project-context.md` |
| Refused writes | `.pi/extensions/readiness-enforce.ts` with `.pi/readiness.rules.json` |
| Diagnostics while editing | pi-lens, in `.pi/settings.json` and `.pi-recipe` |
| CI results | `gh`. An MCP server for this would add nothing |
| Methods | `.agents/skills/` (BMAD, Test Architect, steward) |

## Score

Command: `npx @danielboothcloud/agent-readiness@0.3.2 . --format json`. The score shows missing
subjects. It does not prove a loop, so it is not a CI job (Armoury removed its job on 2026-12-03).

Result on 2026-12-25: level 3, 34 of 42 (80 %; the agreed threshold is 8/10). The scorer does not read mise tasks, so
`.agent-profile.yml` names the evidence; without it the result is 24 of 42. Not met: pre-commit hooks (jj runs none),
coverage (D7), `CONTRIBUTING.md`, public architecture text (A5), a deployment, bundle analysis, `SECURITY.md` (D5) and
updates of dependencies (D4).

## Steward decisions

### S1: The story loop starts before the status is `ready` (2026-12-23)

- **Decision (Daniel):** start `/bmad-loop` now, to save time.
- **What this gives up:** the score, and the proof of the Rust and web steps with real code.
- **Cover:** Story 1.1 supplies that proof (D1, D3). Its review must check it.
- **Revisit:** at the close of Story 1.1.

### S2: The dev loop, `e2e` and the file rules of Armoury (2026-12-25)

- **Decision (Daniel):** the same dev loop, linting and Locality of Behaviour rules in Armoury, Fixes and Infra. Cluster
  jobs run on our own runners and all others on GitHub-hosted ones.
- **What changed:** `okteto.yaml`, `deploy/dev/`, the tasks `dev`, `e2e` and `ci:e2e`, the job `e2e`, the rules R1 and
  R11, the lints in `Cargo.toml` and the rules of ESLint against text that runs as code.
- **Measured:** first start of the dev container 16 minutes; then 11 to 17 s from a saved Rust file to the new answer, and 8 to 14 s from
  a saved Svelte file to the new page.
- **What this gives up:** a pull request gets no `e2e`, and `ci-gate` accepts that there. `develop` always needs it.
- **Revisit:** when a pull request from outside must run `e2e`, or when `e2e` is the slowest job.
