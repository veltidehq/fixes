# Fixes

Turns production errors, metric alerts and GitHub issues into a diagnosis and, where your rules permit it, a pull request that shows its proof.

- **Proof first.** Fixes tries to reproduce the bug before it fixes it. Every pull request says whether the fix is verified, what was checked and how confident Fixes is.
- **Your rules.** You decide when Fixes opens a pull request, opens a draft, waits for approval or gives a diagnosis only. You can turn reproduction off.
- **Runs anywhere.** Fixes needs a place to run code, such as Docker or Kubernetes, only for reproduction.
- **Every source is a plugin.** Planned for version 1: GitHub issues, Sentry, GlitchTip, Prometheus Alertmanager, Grafana and Datadog.
- **Free.** All of self-hosted Fixes uses Apache 2.0, including SSO, roles and audit export.

Fixes removes the cause permanently. Incidents handles the live response and hands over the cause.

**Later:** service-desk tickets, and removal of dead code and stale feature flags.

Status: early development. Fixes starts and shows its pages, but it has no sign-in and does no work yet. In Settings, Personal you can change the theme.

## Start Fixes

You need a container engine with Compose, for example Docker. From a checkout of this repository:

```sh
docker compose -f deploy/compose.yaml up --build
```

The first build takes several minutes. Then open <http://127.0.0.1:8080>. Only your own machine can open this address, because there is no sign-in yet.

- The database password is `FIXES_DATABASE_PASSWORD`, with the default `fixes`. Set it before the first start: PostgreSQL keeps the first password. The port of the database is not published.
- `GET /healthz` answers when the server runs. `GET /readyz` answers 200 only when the database answers too.
- When the database is not available at the start, the server stops, its log names the cause, and the container engine starts it again.

To run the server without a container, build the interface (`npm ci && npm run build` in `web/`) and start `cargo run --locked` with these settings:

| Setting | Meaning | Default |
| --- | --- | --- |
| `DATABASE_URL` | Address of PostgreSQL 18, for example `postgres://fixes@localhost/fixes` | none, required |
| `PGPASSWORD` | Database password, when it is not in `DATABASE_URL` | none |
| `FIXES_LISTEN` | IP address and port of the server | `127.0.0.1:8080` |
| `FIXES_WEB_DIR` | Folder of the built interface | `web/build` |
| `RUST_LOG` | Log level. `debug` and `trace` also show the logs of the libraries, which can contain private data | `info` |
