# Fixes

Turns production errors, metric alerts and GitHub issues into a diagnosis and, where your rules permit it, a pull request that shows its proof.

- **Proof first.** Fixes tries to reproduce the bug before it fixes it. Every pull request says whether the fix is verified, what was checked and how confident Fixes is.
- **Your rules.** You decide when Fixes opens a pull request, opens a draft, waits for approval or gives a diagnosis only. You can turn reproduction off.
- **Runs anywhere.** Fixes needs a place to run code, such as Docker or Kubernetes, only for reproduction.
- **Every source is a plugin.** Planned for version 1: GitHub issues, Sentry, GlitchTip, Prometheus Alertmanager, Grafana and Datadog.
- **Free.** All of self-hosted Fixes uses Apache 2.0, including SSO, roles and audit export.

Fixes removes the cause permanently. Incidents handles the live response and hands over the cause.

**Later:** service-desk tickets, and removal of dead code and stale feature flags.

Status: the [PRD](_bmad-output/planning-artifacts/prds/prd-Fixes-2026-12-23/prd.md) is written. There is no code yet.
