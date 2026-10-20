# Orrery on Kubernetes

The pooled cluster tier (platform [decision 0015](../docs/decisions/0015-a-pooled-cluster-later.md),
[plan 13](../docs/plans/13-pooled-cluster.md)): Orrery Cloud's control plane and relay, and a node
that runs **one fresh pod per session** from a warm pool. The chart is `deploy/helm/orrery`; every
value is described in its `values.yaml`.

The per-user VPS tier (`cloud/docker-compose.yml`, `cloud/README.md`) is unchanged and stays the
default.

## What it makes

| Object | Namespace | Why |
|---|---|---|
| `<release>-cloud` Deployment, Service, PDB, PVC | release | the API and web app; `/readyz`, `/healthz` probes; SQLite on the PVC (one replica), or Postgres and `cloud.replicas` of them |
| `<release>-postgres` StatefulSet, Service, Secret, NetworkPolicy | release | only with `postgres.enabled` (off by default): a Postgres for a trial or a small cluster |
| `<release>-relay` Deployment, Service, PDB | release | the live stream; `/info` probes; any number of replicas (each carries a client to the one holding its node) |
| `<release>-node` Deployment, PVC, ConfigMap, ServiceAccount, PDB | release | `orrery node run` with `node.sessions = "k8s"` |
| Role + RoleBinding | sessions | the node may manage pods (and exec), PVCs, Secrets, NetworkPolicies there, nothing else |
| Namespace, default NetworkPolicy, ResourceQuota, RuntimeClass (optional) | sessions | the floor every session pod sits on |
| Ingress | release | `domain` → cloud, `relayDomain` → relay (two hosts, no rewrites) |

Each session is then, in the sessions namespace and labelled `orrery.session=<id>`: a pod (the
universal image, `orrery` copied in by an init step, services as native sidecars, limits from
`[session]`, `runtimeClassName`), a workspace PVC, an env Secret (the profile and its keys, read
before `orrery serve` starts) and a NetworkPolicy (in: the node only; out: `session.network`).
Warm pool pods are generic, claimed by one session, and deleted when it ends.

The node's `config.toml` is the ConfigMap, and every value is a key (harness decision 0003):

```toml
[node]
sessions = "k8s"
image = "ghcr.io/kouji-dev/orrery-universal:latest"

[node.k8s]
namespace = "orrery-sessions"   # sessions.namespace
runtime_class = "gvisor"        # sessions.runtimeClass
pool_size = 2                   # sessions.poolSize
hibernate_hours = 72            # sessions.hibernateHours
storage_class = "hcloud-volumes" # sessions.storageClass
orrery_image = "ghcr.io/kouji-dev/orrery:latest"  # node.image: what pods copy `orrery` from
package_cache = "orrery-caches" # sessions.packageCache (optional)
extension_cache = "orrery-ext"  # sessions.extensionCache (optional), with
extension_cache_dir = "/var/lib/orrery/ext"      # where the node fills it
```

A pod's volume holds the workspace (`/work`) and the session's state beside it (`/orrery-state`);
its `orrery serve` watches `/work` itself. A hibernated pod's state is copied to the node
(`~/.orrery/node/container-state/<id>`), which replicates it to Cloud; past `hibernate_hours` the
workspace is snapshotted onto the node and the volume deleted, and the next message starts a fresh
pod from it. The node's `--provider fixture:<file>` directories are copied into each pod.

## Before you install

- **Kubernetes 1.29 or newer** (native sidecars). A CNI that enforces NetworkPolicy (k3s's default
  flannel + kube-router network policy controller does; so do Cilium and Calico).
- **metrics-server** for session CPU and memory (k3s ships it). Without it the node shows none.
- **Set the kubelet's `podPidsLimit`** to `session.pids` (4096): Kubernetes has no per-pod PID
  limit in the pod spec.
- **A Secret** with `CLOUD_MASTER_KEY` and `RELAY_TOKEN` (and the rest of `cloud/.env.example` you
  use): `kubectl -n orrery create secret generic orrery-env --from-env-file=cloud/.env`.
- **An ingress controller and certificates** for `domain` and `relayDomain` (cert-manager, or k3s's
  Traefik with its ACME resolver).

## k3s on Hetzner

1. Servers: one `cx32` (or larger) for the control plane, and workers sized like decision 0009's
   table. Install k3s on the first, join the others:

   ```sh
   curl -sfL https://get.k3s.io | INSTALL_K3S_EXEC="--kubelet-arg=pod-max-pids=4096" sh -
   # on each worker, with the token from /var/lib/rancher/k3s/server/node-token:
   curl -sfL https://get.k3s.io | K3S_URL=https://<first>:6443 K3S_TOKEN=<token> \
     INSTALL_K3S_EXEC="--kubelet-arg=pod-max-pids=4096" sh -
   ```

2. Volumes: install the [Hetzner CSI driver](https://github.com/hetznercloud/csi-driver) and use
   `sessions.storageClass=hcloud-volumes` (k3s's `local-path` also works, but a hibernated session
   then resumes only on the same machine).

3. gVisor (below), then the chart:

   ```sh
   helm install orrery deploy/helm/orrery -n orrery --create-namespace \
     --set domain=cloud.example.com --set relayDomain=relay.cloud.example.com \
     --set secrets.existingSecret=orrery-env \
     --set sessions.storageClass=hcloud-volumes
   ```

4. Enrol the node once (`helm install` prints the line):

   ```sh
   kubectl -n orrery exec deploy/orrery-node -- orrery node join wss://relay.cloud.example.com
   ```

## Any cluster

The same `helm install`; set what your cluster names differently:

- `ingress.className`, `ingress.annotations` (cert-manager's issuer), `ingress.tlsSecret`;
- `sessions.storageClass`, `cloud.storage.storageClass`, `node.storage.storageClass`;
- `networkPolicy.ingressNamespace`: the ingress controller's namespace, to admit only it;
- `sessions.quota`: a ResourceQuota from the sizes you sell (`pods`, `requests.memory`, ...).

On a managed cluster (GKE, EKS, AKS) gVisor comes as the provider's sandbox node pool
(`runtimeClassName: gvisor` on GKE Sandbox); set `sessions.runtimeClass` to its name.

## gVisor

Session pods ask for `runtimeClassName: gvisor` (decision 0015 §5). On k3s, on every worker:

```sh
# runsc and its containerd shim (https://gvisor.dev/docs/user_guide/install/)
curl -fsSL https://gvisor.dev/archive.key | gpg --dearmor -o /usr/share/keyrings/gvisor-archive-keyring.gpg
echo "deb [signed-by=/usr/share/keyrings/gvisor-archive-keyring.gpg] https://storage.googleapis.com/gvisor/releases release main" > /etc/apt/sources.list.d/gvisor.list
apt-get update && apt-get install -y runsc
# k3s's containerd: add the runtime (merge into a template you already
# have), then restart k3s (or k3s-agent).
# containerd 1.x key shown; on containerd 2 (newer k3s) the table is
# [plugins."io.containerd.cri.v1.runtime".containerd.runtimes.runsc].
cat > /var/lib/rancher/k3s/agent/etc/containerd/config.toml.tmpl <<'EOF'
{{ template "base" . }}
[plugins."io.containerd.grpc.v1.cri".containerd.runtimes.runsc]
  runtime_type = "io.containerd.runsc.v1"
EOF
systemctl restart k3s-agent || systemctl restart k3s
```

Check it with a throwaway pod (`runtimeClassName: gvisor`, `dmesg` prints gVisor's banner)
before the first session.

Then `--set sessions.createRuntimeClass=true` (the chart makes `gvisor` with handler `runsc`), or
make it yourself. Without gVisor, `--set sessions.runtimeClass=""` runs session pods on the default
runtime, still hardened (uid 1000, no capabilities, no privilege escalation, `RuntimeDefault`
seccomp, no service-account token, no host path).

## Checks

```sh
helm lint deploy/helm/orrery --set secrets.existingSecret=x
helm template orrery deploy/helm/orrery -n orrery --set secrets.existingSecret=x
kubectl auth can-i create pods/exec -n orrery-sessions --as system:serviceaccount:orrery:orrery-node
kubectl -n orrery-sessions get pods -l orrery.role=pool      # the warm pool
kubectl -n orrery-sessions get pods,pvc -l orrery.session=<id>
```

## Postgres: more than one control-plane replica

On SQLite (the default) the chart runs one control-plane pod, `Recreate` on upgrade. On Postgres it
runs `cloud.replicas` (2 by default): provisioning, the handoff and retention sweeps and the
reconcile loop are leased jobs in the store, so any replica runs them and one that dies leaves
nothing half done (`cloud/server/README.md` "Storage").

- **A Postgres you run** (an operator such as CloudNativePG, or a managed one on a private
  network: the connection has no TLS of its own). Put the URL in a Secret and name it:

  ```bash
  kubectl -n orrery create secret generic orrery-db \
    --from-literal=CLOUD_DATABASE_URL='postgres://orrery:<pw>@db.orrery:5432/orrery'
  helm upgrade --install orrery deploy/helm/orrery -n orrery \
    --set secrets.existingSecret=orrery-env --set cloud.databaseUrlSecret.name=orrery-db
  ```

- **The bundled one** (`--set postgres.enabled=true`): one pod on a volume, its password made once
  and kept in `<release>-postgres` (kept on uninstall too). Fine for a trial, not a production
  database: no replica, no backup of its own.

**Moving an existing install** from SQLite, once: scale the control plane to 0, run the export
from a pod that mounts the SQLite volume, then switch the store:

```bash
kubectl -n orrery scale deploy/orrery-cloud --replicas 0
# then, in a one-off pod of the same image with the `orrery-cloud-data` PVC at /data:
orrery-cloud migrate-to-postgres --from /data/orrery-cloud.db --to 'postgres://orrery:<pw>@db.orrery:5432/orrery'
helm upgrade orrery deploy/helm/orrery -n orrery --reuse-values --set cloud.databaseUrlSecret.name=orrery-db
```

It prints each table's row count, checked on both sides, and refuses a Postgres that already has
rows. The PVC stays until you delete it.

**Per replica, on purpose:** the rate limits (`CLOUD_RATE_LIMIT` and the others) are counted in
each pod's memory, so an address gets up to `replicas ×` a limit: set them per replica, or limit at
the ingress. `/metrics` is per pod; Prometheus sums the pods.

## Not yet

These are plan 13's later steps, and until they ship:

- **The images.** `ghcr.io/kouji-dev/orrery` (`deploy/node.Dockerfile`: the node, built with the
  cluster runner, and what session pods copy `orrery` from) is built by CI (`node-image.yml`) but
  not pushed yet: `docker build -f deploy/node.Dockerfile -t ghcr.io/kouji-dev/orrery .` and push
  it to a registry the cluster reads.
- **Bundles of hibernated sessions** stay on the node's volume: Cloud has no route for a snapshot
  bundle yet (only a handoff's).
- **A pod session's log** reaches Cloud when it hibernates, not turn by turn, and the person's own
  workspace actions (commit, push from a client) are refused on a pod session.
