# A stand-in for orrery-universal for `orrery node`'s container test
# (tests/node_container.rs), when the real image (10-15 GB) is not present.
# glibc (the Linux `orrery` the node mounts is a glibc build) and git; same
# contract as the universal image: user orrery (uid 1000), /work, /caches/*.
FROM debian:bookworm-slim
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends git ca-certificates >/dev/null \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 1000 orrery \
    && mkdir -p /work /caches/pnpm /caches/cargo-registry /caches/m2 /caches/pip \
    && chown orrery:orrery /work
LABEL orrery.node.test="standin"
USER orrery
ENV HOME=/home/orrery
WORKDIR /work
CMD ["sleep", "infinity"]
