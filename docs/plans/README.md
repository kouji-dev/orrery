# Platform plans

One plan per part, in build order ([decision 0004](../decisions/0004-build-order.md)). Each has the
same sections:

- **Target**: what the part is when done.
- **Today**: what exists, with the code paths.
- **New**: what this part adds to the platform.
- **Work**: the remaining work, as a checklist ticked as it lands.
- **Depends on**: which parts come first.
- **Done when**: checked in both modes (interactive and `run -p`/`--json`), with the fixture provider and no paid API.

| # | Part | Status |
|---|---|---|
| [01](01-node.md) | Node: `orrery serve` → `orrery node` | not started |
| [02](02-relay.md) | Relay | not started |
| [03](03-cloud.md) | Orrery Cloud: control plane = web app | not started |
| [04](04-tui.md) | TUI on any machine | not started |
| [05](05-ade.md) | ADE chat on the harness | not started |
| [06](06-phone.md) | Web chat and phone | not started |
| [07](07-cloud-instance.md) | Cloud instance: provisioned VPS, sessions in containers | not started |
| 08 | Connectors, MCPs and skills (one feature) | not planned yet |
| [09](09-agent-mode-harness.md) | Agent mode on the Orrery Harness only (decision 0011) | in progress |
| [10](10-e2e-own-machine.md) | End to end: your own machine through Orrery Cloud, Agent mode alongside | in progress |
| [11](11-config-sync.md) | Configuration syncs with Cloud both ways (decision 0012) | not started |
| [12](12-sessions-in-cloud-and-handoff.md) | Sessions kept in Cloud, handoff, asker-answered questions, profiles (decisions 0013, 0014, 0016–0018) | built, verified locally (2026-10-18) |
| [13](13-pooled-cluster.md) | Pooled cluster tier: fresh pod per session (decisions 0015, 0019) | built, verified on kind (2026-10-18); not deployed |
| [14](14-machines-sessions-live.md) | Machines come back, sessions continue, every screen in step; hosts and identity (decisions 0022–0026) | built, specs pass (2026-10-24); live run left |
| [15](15-ade-in-its-own-repository.md) | The ADE in its own repository, `orrery-ade` (decision 0027) | cut done (2026-10-29); secrets, releases left |
| [16](16-cloud-deployment.md) | Deploy everything on getorrery.dev: sites, releases, control plane, pooled tier, dedicated machines (decisions 0029–0031) | not started |
| [17](17-metering-and-guards.md) | Agent-time metering, budgets, outbound allowlist, audit log, abuse checks (decisions 0030 §5, 0031) | not started |
| [18](18-sdks-on-npm-and-crates-io.md) | Publish the SDKs: `@getorrery/*` on npm, `orrery-*` on crates.io, with every harness release; the ADE drops `vendor/orrery` (decision 0032) | in progress |
| [19](19-releases-from-the-owners-pc.md) | Releases from the owner's PC, GitHub for Mac only | built; first releases done, upgrade test and paper open |
| [20](20-videos-pipeline.md) | Videos: docs clips, daily showcases and launch videos from YAML scripts (decisions 0036, 0037) | phases 0-2 built 2026-11-09 (5 docs clips on 4 pages, takes on a real model, voiced dailies in 3 aspects), uncommitted; phases 3-4 open |
| [21](21-the-repository-goes-public.md) | The repository goes public: cleaned, built only by GitHub Actions, locked down | validated 2026-12-26, in progress |
| [22](22-open-work.md) | Open work before each product ships: harness, releases, phone, Cloud | open |

Release readiness and the log of decisions taken during the build: [`../release-readiness.md`](../release-readiness.md).

A part's internals still follow its own docs. Work in the harness also follows `harness/docs`: its
vision, decisions and plans, and the docs-before-features rule.
