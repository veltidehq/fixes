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
| `mise run dev` | The dev loop: Fixes on Okteto at `http://127.0.0.1:8081`, with each change of the server and the interface |
| `mise run e2e` | The end-to-end tests of `web/e2e/` against the dev loop |
| `mise run codeql` | The analysis of the CI job `codeql`. Run it before the push of a story. It needs about 4 GB of memory |
| `gh run view --log-failed` | Read a failed CI run |

- Run Cargo and npm with the pinned tools: `mise x -- cargo ...`. `npm run format` in `web/` repairs the format.
- Run `mise install` again after a change of `mise.toml`: the tests of the sandbox build a Plugin for the target `wasm32-wasip2`.
  Leave a new line `unsupported_platforms` out of `mise.lock`.
- `web/package.json` needs the scripts `lint`, `check`, `build` and `test:unit`.
- `npm run test:unit` runs Vitest and then the browser tests (`web/src/*.browser.ts`) on the files in `web/build/`: build first.
  The first run downloads Chromium for Playwright, about 100 MB.
- **Container tests run only in CI.** Start the name of a Rust test with `container_` when it needs
  PostgreSQL, Docker or Kubernetes. Locally, say that these tests did not run.
  Exception: `container_sign_in` also runs here, with `FIXES_TEST_DATABASE_URL` set to a PostgreSQL server.
  Its user must be a superuser, because each test makes a database and two users:
  `mise x -- cargo nextest run --locked --profile containers -E 'binary(container_sign_in)'`.
  `container_browser` runs in the same way after `npm run build` in `web/`. Its steps in Chromium are in `web/install/`.

## Dev loop

- Keep `mise run dev` running while you write code, and look at each change there. Copy `mise.local.toml.example` to
  `mise.local.toml` one time. Use `mise run dev --deploy` after a change in `deploy/`.
- The dev database keeps its data. A saved migration runs at once, so finish it before you save it: PostgreSQL refuses
  a migration that changes after it ran.
- Each `okteto` and `kubectl` command names its context and namespace. Never use the current context, because this Mac
  has contexts of other systems. Change only `fixes-dev`.
- **The CI job `e2e` runs only after a push to `develop`,** on our own runners. A pull request skips it. A story closes
  only when `e2e` passed for its commit on `develop`; skipped is not passed.

## Layout

- `server/`: the Rust server. `src/<module>/`, `migrations/`, and `tests/` for tests of the whole program.
- `web/`: the SvelteKit interface. The server sends the static files of `web/build/`.
  `src/app.css` has the design tokens, `src/lib/text.ts` all UI text (`projects-text.ts` the one of the Projects), `src/lib/shell/` the layout,
  `src/lib/panel/` the parts of a panel that loads its data, and `src/lib/ui/` the shadcn components.
- `okteto.yaml` and `deploy/dev/`: the dev loop and the deployment for the end-to-end tests, never for an install.
- `deploy/`: the Dockerfile and the Compose file. `README.md` says how to start Fixes and lists the settings.
- `deploy/helm/`: the Helm chart and its `README.md`. `values.schema.json` needs each new value, and `server/tests/chart.rs` checks the result.
  `helm lint` without values fails on purpose, because the chart names each missing value.
- `fixes-server migrate` runs as the owner of the tables, and `fixes-server serve` as a second database user (`server/src/main/`).
  Without a command, one user does both: Compose and the dev loop. `migrate` gives the second user its rights on each schema
  of a migration, so a new schema or table needs no `GRANT`. The schema `public` gets none.
- `api/openapi.yaml`: the API contract. Change it first, then run `npm run generate` in `web/`.
  A new operation needs `x-access` there and the same row in `RULES` (`server/src/httpapi/roles.rs`). Without the row, it is closed to everybody.
  Its `lowest_role` is `none`, `viewer`, `maintainer` or `admin`. `viewer` and `maintainer` are roles in the Project of the address, and an Admin has both.
  Its `project_scope` is `project` when the address has `{project_id}`, and `none` for each other address. Below the role, an operation of a Project
  gives the same `not_found` as an unknown Project, also when the role goes away during a wait: ask `access::actor::has_still_role` in the transaction.
  A list over Projects takes `Actor::visible_projects`, and filters in SQL before the page.
  If it is not a GET, it also needs `x-audit`: the values of `AuditAction` that it writes, or `none` with a reason in the test in `httpapi/tests/contract.rs`.
  Then add its calls to `container_each_action_of_the_contract_writes_its_entry` (`server/tests/audit_record/mod.rs`), which fails without them.
- `schemas/signal/`: the public Signal format as a JSON Schema, with an event and the Signals of each tool in `v1/samples/`. Its text has no term
  that only Fixes uses. `server/src/plugins/` checks each text of a Plugin against it. A new field raises `format_version`.
- `wit/`: the public Plugin Interface. `server/src/plugins/sandbox/` calls it, and its limits are also in the comments of `wit/plugin.wit`.
- `plugin-kit/rust/`: the crate `fixes-plugin`, only generated code from `wit/`. `plugin-kit/test-plugin/` does what an event asks for, also
  each attack. The tests in `server/src/plugins/tests/sandbox/` build it into `target/plugins/`; no `.wasm` file goes in the repository.
- The crate of a Plugin is a member of the workspace with `crate-type = ["cdylib"]`. It fills `Guest` of `fixes-plugin` and calls
  `fixes_plugin::export!`, never `wit_bindgen::generate!`: only code of a macro from another crate passes the lint `unsafe_code`.
- Planned: `plugins/`.

## Code rules

- Follow `_bmad/custom/locality-of-behaviour.md`: code that changes together stays together. One folder in `server/src/` for each module, with its
  handlers, logic, SQL and tests. No `utils/`, `helpers/` or `common/`.
- A module calls only the modules that `mise-tasks/check/modules.json` permits. That file copies the
  dependency diagram of the architecture. Change the architecture first, with Daniel's agreement.
- A module that changes a role, a setting or a credential, or does a Run, a Runtime action, an approval or a Fix PR,
  calls `access::audit::record` in the transaction of that change. A new action goes in `Action` and in `AuditAction`.
  A test names each module without a call (`server/src/access/audit/tests.rs`). The entry names what the change is about (`Subject`): the install,
  a person, a person in a Project, or a Project. The last two entries belong to that Project.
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
- Each source file opens with one comment line that says what it is for. Keep it below 300 lines; the gate warns above
  300 and refuses more than 500. Split at a natural boundary, never into `part2` or `misc`.

## Limits

- Use jj, never git (`_bmad/custom/jj-vcs.md`).
- Never switch off or weaken a check to finish. If a check is wrong, tell Daniel, or ask for Vera.
- This repository is public. `_bmad-output/` holds the plans and stays private: never copy text from
  it that describes an attack or a customer.
