# syntax=docker/dockerfile:1.7
# orrery-relay alone, for a relay run apart from Orrery Cloud (platform plan
# 02). Orrery Cloud's own image (cloud/Dockerfile) already carries the relay;
# use this one for a self-hosted relay. Runbook: README.md next to this file.
#
#   docker build -f cloud/deploy/relay/Dockerfile -t orrery-relay .
#
# Build from the repo root (the Cargo workspace is there). The binary is a
# static musl build made with cargo-zigbuild on the build host, so a
# multi-arch build (linux/amd64, linux/arm64) needs no emulation; the
# runtime is distroless (no shell, CA certificates only), as user nonroot.
#
# `--target bin --output type=local,dest=out` exports the binaries instead
# (with --build-arg PACKAGES="-p orrery-relay -p orrery-cli" for `orrery` too).

# The version rust-toolchain.toml pins.
ARG RUST_VERSION=1.97.0

FROM --platform=$BUILDPLATFORM rust:${RUST_VERSION}-bookworm AS build
ARG ZIG_VERSION=0.13.0
ARG ZIGBUILD_VERSION=0.23.4
ARG TARGETARCH
ARG PACKAGES="-p orrery-relay"
ARG FEATURES=""
ARG SOURCE_DATE_EPOCH
RUN apt-get update \
 && apt-get install -y --no-install-recommends xz-utils \
 && rm -rf /var/lib/apt/lists/* \
 && arch="$(uname -m)" \
 && curl -fsSL "https://ziglang.org/download/${ZIG_VERSION}/zig-linux-${arch}-${ZIG_VERSION}.tar.xz" \
    | tar -xJ -C /opt \
 && ln -s "/opt/zig-linux-${arch}-${ZIG_VERSION}/zig" /usr/local/bin/zig
RUN --mount=type=cache,id=relay-cargo-registry,target=/usr/local/cargo/registry \
    cargo install --locked cargo-zigbuild --version "${ZIGBUILD_VERSION}"
WORKDIR /src
COPY . .
ENV CARGO_PROFILE_RELEASE_STRIP=symbols \
    CARGO_INCREMENTAL=0 \
    RUSTFLAGS="--remap-path-prefix=/src=/build"
RUN --mount=type=cache,id=relay-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=relay-target-${TARGETARCH},target=/src/target \
    case "${TARGETARCH}" in \
      amd64) triple=x86_64-unknown-linux-musl ;; \
      arm64) triple=aarch64-unknown-linux-musl ;; \
      *) echo "no build for ${TARGETARCH}" >&2; exit 1 ;; \
    esac \
 && rustup target add "${triple}" \
 && if [ -n "${FEATURES}" ]; then set -- --features "${FEATURES}"; else set --; fi \
 && cargo zigbuild --release --locked --target "${triple}" ${PACKAGES} "$@" \
 && mkdir -p /out \
 && for b in orrery-relay orrery; do \
      if [ -f "target/${triple}/release/${b}" ]; then cp "target/${triple}/release/${b}" /out/; fi; \
    done

# The binaries alone: `docker build --target bin --output type=local,dest=out`.
FROM scratch AS bin
COPY --from=build /out/ /

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /out/orrery-relay /usr/local/bin/orrery-relay
# Plain HTTP behind a TLS proxy (compose.yml: Caddy). RELAY_TLS_CERT/KEY make
# it serve TLS itself. CLOUD_URL and RELAY_TOKEN are required at run time.
ENV RELAY_LISTEN=0.0.0.0:8790 \
    RUST_LOG=orrery_relay=info
EXPOSE 8790
USER nonroot
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/orrery-relay"]
