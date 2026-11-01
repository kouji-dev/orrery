# syntax=docker/dockerfile:1.7
# Orrery Cloud: the control plane (`orrery-cloud`, serving the built web app)
# and the relay (`orrery-relay`) in one image. Build from the repo root:
#
#   docker build -f cloud/Dockerfile -t orrery-cloud .
#
# The Rust workspace and the pnpm workspace both live at the root, so the
# context is the whole repo; cloud/Dockerfile.dockerignore keeps it small.

# ---------------------------------------------------------------- web app
FROM node:22-bookworm-slim AS web
WORKDIR /src
RUN corepack enable && corepack prepare pnpm@11 --activate
COPY . .
RUN --mount=type=cache,id=pnpm-store,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile --filter "@getorrery/cloud-web..." \
 && pnpm --filter @getorrery/cloud-web build

# ---------------------------------------------------------------- server + relay
# Latest stable: the workspace needs >= 1.86 (edition 2024) and the lockfile may ask for more.
FROM rust:1-bookworm AS server
WORKDIR /src
COPY . .
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=cargo-target,target=/src/target \
    cargo build --release --locked -p orrery-cloud -p orrery-relay \
 && mkdir -p /out \
 && cp target/release/orrery-cloud target/release/orrery-relay /out/

# ---------------------------------------------------------------- runtime
FROM debian:bookworm-slim
# sqlite3: online backups (`.backup`); ca-certificates: Stripe, Hetzner, SMTP, push services;
# curl: `/metrics` from loopback inside the container (`docker compose exec cloud curl …`).
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl sqlite3 tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /data --shell /usr/sbin/nologin orrery \
 && mkdir -p /data /backups && chown orrery:orrery /data /backups
COPY --from=server /out/orrery-cloud /out/orrery-relay /usr/local/bin/
COPY --from=web /src/cloud/web/dist/cloud-web/browser /app/web
ENV CLOUD_BIND=0.0.0.0:8787 \
    CLOUD_DATABASE_URL=sqlite:///data/orrery-cloud.db \
    CLOUD_WEB_DIST=/app/web \
    CLOUD_TRUST_PROXY=1 \
    RUST_LOG=orrery_cloud=info,info
USER orrery
VOLUME ["/data"]
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD ["orrery-cloud", "healthcheck"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["orrery-cloud"]
CMD ["serve"]
