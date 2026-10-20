# 13 · A pooled cluster tier: one fresh pod per session

Decision [0015](../decisions/0015-a-pooled-cluster-later.md), settled with the owner on 2026-10-17.
It comes after plan 12.

## Target

Orrery Cloud also runs on Kubernetes (k3s on Hetzner, or any cluster). Each session runs in a fresh
pod taken from a warm pool. A session's state lives outside its pod: the log in Cloud, and the
workspace on a volume, then a bundle. The control plane and the relay run more than one replica.

## Today

- One VPS per user (`cloud/server/src/provider.rs`). Docker sessions are run by a concrete bollard
  `Runner` (`orrery-runner/src/runner.rs`).
- Cloud runs on SQLite behind one mutex (`cloud/server/src/db.rs`), and provisioning is a detached
  `tokio::spawn` (`routes/instances.rs`).
- The relay keeps one in-memory machine map (`orrery-relay/src/server.rs`).
- There are no manifests and no Helm chart.

## Work

- [x] Extract a `Runner` trait, and write a k8s runner (pod per session, native sidecars, a
      NetworkPolicy, a gVisor `runtimeClass`, quotas). `orrery_runner::SessionRunner`, implemented
      by the Docker `Runner` and by `k8s::K8sRunner` (`--features k8s`); keys `node.sessions =
      "k8s"` and `[node.k8s]` (`namespace`, `runtime_class`, `pool_size`, `hibernate_hours`,
      `storage_class`).
- [x] `orrery node` runs its sessions through `SessionRunner`, and starts `K8sRunner` on
      `node.sessions = "k8s"` (harness decision 0063). `orrery-cli --features k8s`, in the release
      build and the node image (`deploy/node.Dockerfile`, CI `node-image.yml`, built, not pushed
      yet); a build without it or a cluster that does not answer stops `node run` naming the fix,
      never a host fallback. A pod's `serve` watches its own `/work` (its changes come over the
      bridge); its state is on the volume beside it and copied to `container-state/<id>` at each
      hibernation, which the node replicates. Fixture directories are copied into each pod;
      `node.k8s.package_cache` mounts the package caches read-only; `node.k8s.orrery_image`.
      Tests: `orrery-cli cmd::node_sessions::runner_tests` (a mocked runner),
      `orrery-runner --features k8s --test k8s`, `--lib k8s`. Run on kind (2026-10-18, the chart,
      a stand-in session image, the fixture provider): a session claimed a warm pod and ran a
      turn; idle, its pod went and its volume and state stayed (copied to the node); the next
      message ran in a fresh pod; user B's pod, started after A's, held nothing of A (env, `/work`,
      `/orrery-state`) and could not reach A's pod; `sessions.end` left no pod, volume, Secret,
      policy or state; the pool refilled. Run again on kind 2026-10-20 with the end-of-session
      state copy (`save_state`): the same, all green. Found there and fixed: a pod's `/work` and
      `/orrery-state` are made by the init step as the session user (a kubelet-made subPath is
      root's, which git refuses), and a copy in sends entries, never `.`. The person's own actions on a pod session (Open file, Commit, Push: `workspace.read`,
      `.commit`, `.push`, decision 0011) go over the bridge to the pod's `serve`, which acts on
      `/work`; never on the node's stale copy; a pod asleep says to send it a message first
      (`NodeSession::workspace_via`; `runner_tests a_pod_sessions_workspace_actions_run_in_its_pod`).
      Live changes from a session pod
      (found 2026-10-18, harness decision 0064): the pod's `serve` publishes them and the bridge
      carries them; the kind probe, `orrery attach --json` with nothing submitted, ended at the
      session's replayed first run, before the file moved. Test: `runner_tests
      a_pod_sessions_changes_reach_the_nodes_clients_through_the_bridge`. A pod session's log
      reaches Cloud turn by turn: the node drives the outbox in the pod's own store over the
      bridge (`bridge.outbox`; `cloud_sync::tests a_pod_sessions_store_replicates_over_its_bridge`).
- [x] A warm pool. A claim renders the profile before the harness starts (the session's env
      Secret, which `spawn` waits for). Generic pods claimed by label under a `resourceVersion`
      guard, never reused, refilled.
- [x] Extensions and MCP are cached by profile hash: the node fills
      `<node.k8s.extension_cache_dir>/<hash>/extensions` with what it has installed (the hash of
      it), each pod mounts the volume read-only at `/opt/orrery-ext` and its `serve` line links its
      copy in (`ORRERY_EXTENSION_HASH`). Helm: `sessions.extensionCache`. MCP servers configured as
      commands are not cached (they run what they name).
- [x] Hibernate: keep the volume (it carries the pod), recreate a fresh pod on resume; volumes past
      `hibernate_hours` are listed (`K8sRunner::due_for_snapshot`).
- [x] Save a hibernated session's bundle to object storage (`SessionRunner::snapshot`, plan 12's
      bundle code). Resume is a handoff into a fresh pod. *Past `hibernate_hours` the node copies
      the workspace off the volume, bundles it (`handoff::snapshot` + `bundle`; an untracked file that looks like a secret stays
      out, as in a handoff, decision 0014 §4), places the bundle
      in its own clone, takes the state into `container-state/<id>` (replicated as the log),
      deletes the volume, and keeps the bundle in Cloud: `PUT /node/sessions/:id/snapshot?meta=`
      (the lease holder; sealed with the session key like a handoff bundle; the latest only;
      deleted with the session, so with its account and by the retention sweep; migration
      `0018_session_snapshots`, both stores). The next message here starts a fresh pod from the
      clone, `--resume`d. Any other machine of the account resumes it when its source is offline:
      the take-over job is `via = "snapshot"` with the snapshot's `meta`, the target reads `GET
      /node/sessions/:id/snapshot` and the log, and says "pc was offline: starting from its
      workspace as snapshotted 3 h ago, kept in Cloud"; a snapshot that does not apply there falls
      back to the offline start, saying why. Tests: `orrery-cloud --test handoffs` (`snapshot`: the
      route, latest only, the account's machines only, deleted with the session; the take-over
      from it; also on Postgres with `CLOUD_TEST_DATABASE_URL`), `orrery-cli` `cmd::handoff::tests::
      a_kept_snapshot_is_uploaded_and_an_offline_takeover_starts_from_it` (a fake Cloud). Not
      covered: the upload in `Boxed::snapshot_now` itself (it needs the process's joined node), a
      real cluster. A snapshot stays in Cloud after the session wakes (the next one replaces it). A pod killed
      or evicted before its last rows reached Cloud keeps them: when the session ends, its store
      is copied off the volume before the volume goes (`SessionRunner::save_state`, marked
      `pod-ended`), and the node pushes the rest from that copy (`cloud_sync::via_of`; `runner_tests
      an_ended_pod_sessions_store_is_saved_before_its_volume_goes`).*
- [x] Cloud: move to Postgres (one-time export); idempotent, labelled jobs with a reconcile loop.
      `CLOUD_DATABASE_URL=postgres://…` (SQLite stays for one node, self-host, dev, tests): one
      query layer over both (`cloud/server/src/sql.rs`, rusqlite's API over tokio-postgres; sqlx
      cannot join the workspace), `migrations/postgres` (the same schema), every call one
      SERIALIZABLE transaction retried on a conflict (the lease CAS, handoffs, outbox and presence
      keep SQLite's one-at-a-time semantics across replicas). `orrery-cloud migrate-to-postgres
      --from <sqlite> --to <url>` copies every table and checks the counts. Jobs (`jobs`, migration
      `0017_jobs`): provision, the handoff and retention sweeps and `reconcile` are leased rows
      (`FOR UPDATE SKIP LOCKED` on Postgres), a dead replica's job is claimed again and resumes; a
      resumed provision adopts what an earlier run made (labels `orrery-instance`, `orrery-cloud`);
      `reconcile` re-arms stuck provisions and deletes orphan servers and firewalls. Rate limits and
      `/metrics` stay per replica (documented). Helm: `cloud.replicas` > 1 on Postgres,
      `cloud.databaseUrlSecret`, `postgres.enabled` (off). Tests: `orrery-cloud --test jobs`,
      `--test postgres` and the suites with `CLOUD_TEST_DATABASE_URL`. Run on Postgres 17 2026-10-20:
      `api`, `sessions_sync`, `handoffs`, `jobs`, `postgres`, `relay_pool`, `production` pass.
- [x] Relay: route by machine id, by a registry: presence names the replica holding each machine
      (`--relay-id`, `--internal-url`; migration `0016_relay_presence`), a replica carries a client
      to the holder over a signed `/internal/client/…` (`RELAY_PEER_SECRET`), a node that moved has
      its old replica told to let go, hints and revokes go to the holder (`/relay/locate`). Helm:
      `relay.replicas` > 1. Tests: `orrery-relay --test pool`, `orrery-cloud --test relay_pool`.
- [x] A Helm chart, probes, a PodDisruptionBudget: `deploy/helm/orrery`, runbook `deploy/README.md`
      (k3s on Hetzner, any cluster).

## Depends on

Plan 12 (sessions in Cloud, handoff bundles, profiles).

## Done when

- User B's pod, started after user A's, shows nothing of A.
- Killing a pod mid-session resumes it elsewhere from Cloud.
- Two relay replicas route a client to its node.

All of it on the fixture provider.
