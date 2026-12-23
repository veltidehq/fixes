# AGENTS.md

Rules for every coding agent in this repository. `project-context.md` has the general rules,
`_bmad/custom/story-lifecycle.md` has the steps of a story, and `docs/agent-readiness.md` has the
reason and the proof for each check.

## Commands

| Command | Use |
| --- | --- |
| `mise install` | Install the pinned tools |
| `mise run check` | The project gate. It must pass before each handoff |
| `mise run check:<step>` | One step: `pins`, `workflows`, `structure`, `secrets`, `tasks`, `rust`, `web` |
| `gh run view --log-failed` | Read a failed CI run |

- The steps `rust` and `web` do nothing until Story 1.1 adds `Cargo.toml` and `web/package.json`.
  They say `NOT RUN`. Never report that as passed.
- `web/package.json` needs the scripts `lint`, `check`, `build` and `test:unit`.
- **Container tests run only in CI.** Start the name of a Rust test with `container_` when it needs
  PostgreSQL, Docker or Kubernetes. Locally, say that these tests did not run.

## Layout

The planned folders are `api/`, `schemas/signal/`, `wit/`, `server/src/<module>/`, `server/migrations/`,
`plugins/`, `plugin-kit/`, `web/` and `deploy/`.

## Code rules

- Code that changes together stays together. One folder in `server/src/` for each module, with its
  handlers, logic, SQL and tests. No `utils/`, `helpers/` or `common/`.
- A module calls only the modules that `mise-tasks/check/modules.json` permits. That file copies the
  dependency diagram of the architecture. Change the architecture first, with Daniel's agreement.
- A result that must go the other way is a River job, not a call.
- `main.rs` does all the wiring. No global state. `anyhow` only in `main.rs`; each module has one
  error enum.
- No `unwrap`, `expect` or `unsafe` outside tests. No skipped or ignored tests.
- Generated code goes in a folder with the name `generated/`. Never edit it by hand.
- Pin every version exactly: tools, crates, npm packages, images by digest, actions by commit.
- Never write a credential, Signal text or a prompt to a log.
- A file has a maximum of 500 lines.

## Limits

- Use jj, never git (`_bmad/custom/jj-vcs.md`).
- Never switch off or weaken a check to finish. If a check is wrong, tell Daniel, or ask for Vera.
- This repository is public. `_bmad-output/` holds the plans and stays private: never copy text from
  it that describes an attack or a customer.
