# syntax=docker/dockerfile:1.7
# The node image, ghcr.io/kouji-dev/orrery (platform plan 13): `orrery` at
# /usr/local/bin/orrery, and its shipped extensions in the runtime user's
# ~/.orrery/extensions (decision 0069), built with the cluster runner, and what the node
# runs beside it: `git` (repositories, clones, handoff bundles), `tar` (a
# workspace into and out of a pod) and `sh`/`cp`/`mkdir` (every session pod's init step
# copies `orrery` out of this image: `node.k8s.orrery_image`). Build from the
# repo root:
#
#   docker build -f deploy/node.Dockerfile -t ghcr.io/kouji-dev/orrery .
#
# The Helm chart runs it as the node (`node.image`). glibc, as the universal
# image session pods run (Ubuntu 24.04 has a newer glibc than this one).

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=cargo-target-node,target=/src/target \
    cargo xtask dev-extensions --shipped --no-install --profile release \
 && cargo build --release --locked -p orrery-cli --features orrery-cli/k8s \
 && install -D target/release/orrery /out/orrery \
 && cp -R target/release/extensions /out/

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates git tar \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 1000 --create-home --shell /bin/sh orrery \
 && install -d -o orrery -g orrery /home/orrery/.orrery
COPY --from=build /out/orrery /usr/local/bin/orrery
COPY --from=build --chown=orrery:orrery /out/extensions /home/orrery/.orrery/extensions
USER orrery
ENV HOME=/home/orrery
WORKDIR /home/orrery
STOPSIGNAL SIGTERM
CMD ["orrery", "node", "run"]
