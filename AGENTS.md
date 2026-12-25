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

- Run Cargo and npm with the pinned tools: `mise x -- cargo ...`. `npm run format` in `web/` repairs the format.
- `web/package.json` needs the scripts `lint`, `check`, `build` and `test:unit`.
- `npm run test:unit` runs Vitest and then the browser tests (`web/src/*.browser.ts`) on the files in `web/build/`: build first.
  The first run downloads Chromium for Playwright, about 100 MB.
- **Container tests run only in CI.** Start the name of a Rust test with `container_` when it needs
  PostgreSQL, Docker or Kubernetes. Locally, say that these tests did not run.
  Exception: `container_sign_in` also runs here, with `FIXES_TEST_DATABASE_URL` set to a PostgreSQL server:
  `mise x -- cargo nextest run --locked --profile containers -E 'binary(container_sign_in)'`.

## Layout

- `server/`: the Rust server. `src/<module>/`, `migrations/`, and `tests/` for tests of the whole program.
- `web/`: the SvelteKit interface. The server sends the static files of `web/build/`.
  `src/app.css` has the design tokens, `src/lib/text.ts` all UI text, `src/lib/shell/` the layout and `src/lib/ui/` the shadcn components.
- `deploy/`: the Dockerfile and the Compose file. `README.md` says how to start Fixes and lists the settings.
- `api/openapi.yaml`: the API contract. Change it first, then run `npm run generate` in `web/`.
  A new operation needs `x-access` there and the same row in `RULES` (`server/src/httpapi/roles.rs`). Without the row, it is closed to everybody.
  If it is not a GET, it also needs `x-audit`: the values of `AuditAction` that it writes, or `none` with a reason in the test in `httpapi/tests/contract.rs`.
- Planned: `schemas/signal/`, `wit/`, `plugins/` and `plugin-kit/`.

## Code rules

- Code that changes together stays together. One folder in `server/src/` for each module, with its
  handlers, logic, SQL and tests. No `utils/`, `helpers/` or `common/`.
- A module calls only the modules that `mise-tasks/check/modules.json` permits. That file copies the
  dependency diagram of the architecture. Change the architecture first, with Daniel's agreement.
- A module that changes a role, a setting or a credential, or does a Run, a Runtime action, an approval or a Fix PR,
  calls `access::audit::record` in the transaction of that change. A new action goes in `Action` and in `AuditAction`.
  A test names each module without a call (`server/src/access/audit/tests.rs`).
- A result that must go the other way is a River job, not a call.
- `main.rs` does all the wiring. No global state. `anyhow` only in `main.rs`; each module has one
  error enum.
- No `unwrap`, `expect` or `unsafe` outside tests. No skipped or ignored tests.
- Add a shadcn component in `web/` with `mise x -- npx shadcn-svelte add <name>`. Then change its classes to our tokens,
  because the default colours, sizes and shadows of Tailwind are off. Remove the parts that nothing uses.
- UI colours only through the roles in `app.css`. A new type size also goes in `web/src/lib/cn.ts`.
- Generated code goes in a folder with the name `generated/`. Never edit it by hand.
- Pin every version exactly: tools, crates, npm packages, images by digest, actions by commit.
- Never write a credential, Signal text or a prompt to a log.
- A file has a maximum of 500 lines.

## Limits

- Use jj, never git (`_bmad/custom/jj-vcs.md`).
- Never switch off or weaken a check to finish. If a check is wrong, tell Daniel, or ask for Vera.
- This repository is public. `_bmad-output/` holds the plans and stays private: never copy text from
  it that describes an attack or a customer.
