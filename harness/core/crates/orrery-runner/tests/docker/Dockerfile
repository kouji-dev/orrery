# A tiny stand-in for orrery-universal, for the runner's Docker tests when the
# real image (10-15 GB) is not present. Same contract: user orrery (uid 1000),
# /work, /caches/*. No mise: setup skips the toolchain step.
FROM alpine:latest
RUN adduser -D -u 1000 orrery \
    && mkdir -p /work /caches/pnpm /caches/cargo-registry /caches/m2 /caches/pip \
    && chown orrery:orrery /work
LABEL orrery.runner.test="standin"
USER orrery
WORKDIR /work
CMD ["sleep", "infinity"]
