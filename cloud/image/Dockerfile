# orrery-universal — the one image every cloud session runs in (platform decision 0006).
#
# Ubuntu LTS + mise with the mainstream toolchains preinstalled. mise switches
# versions per directory from .tool-versions / .nvmrc / .python-version /
# mise.toml, which is what makes a monorepo work without a second image. The
# session runner (orrery node) mounts the workspace at /work and runs the
# harness inside; sub-agents share this container; sessions never share one.
#
#   docker build -t ghcr.io/kouji-dev/orrery-universal:2026.10 cloud/image
#   docker run --rm -it -v "$PWD:/work" ghcr.io/kouji-dev/orrery-universal:2026.10 mise ls
#
# Layers go from least to most churn so a toolchain bump never re-downloads apt.

FROM ubuntu:24.04 AS base
ARG DEBIAN_FRONTEND=noninteractive
ENV LANG=C.UTF-8 TZ=UTC
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates curl git git-lfs openssh-client gnupg xz-utils unzip zip \
      build-essential pkg-config cmake make \
      libssl-dev zlib1g-dev libffi-dev libsqlite3-dev libpq-dev \
      ripgrep fd-find jq sqlite3 postgresql-client redis-tools \
      python3 python3-venv python3-pip \
      autoconf bison re2c gettext libyaml-dev libreadline-dev libgdbm-dev libncurses-dev \
      libxml2-dev libcurl4-openssl-dev libonig-dev libzip-dev libgd-dev libicu-dev libedit-dev \
      locales tini sudo \
    && ln -s /usr/bin/fdfind /usr/local/bin/fd \
    && locale-gen en_US.UTF-8 \
    && rm -rf /var/lib/apt/lists/*

# One unprivileged user; the runner maps the workspace to it. ubuntu:24.04 ships a
# `ubuntu` user on uid 1000, which would make useradd fail: remove it first.
RUN userdel -r ubuntu 2>/dev/null; useradd -m -u 1000 -s /bin/bash orrery && echo 'orrery ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/orrery
USER orrery
WORKDIR /home/orrery
ENV HOME=/home/orrery PATH=/home/orrery/.local/share/mise/shims:/home/orrery/.local/bin:$PATH \
    MISE_DATA_DIR=/home/orrery/.local/share/mise MISE_CACHE_DIR=/home/orrery/.cache/mise MISE_YES=1

# mise: the version switcher. Pinned so the image is reproducible, and checked
# against that release's SHASUMS256.txt before it runs. Bump both together.
ARG MISE_VERSION=v2026.9.18
ARG MISE_SHA256=d24fe0bf7e613824ad99f7b8dac3f2b381a37b9f75f84dd250855217095a8de4
RUN mkdir -p ~/.local/bin && curl --proto '=https' -fsSL https://github.com/jdx/mise/releases/download/${MISE_VERSION}/mise-${MISE_VERSION}-linux-x64 -o /tmp/mise \
    && echo "${MISE_SHA256}  /tmp/mise" | sha256sum -c - \
    && install -m 755 /tmp/mise ~/.local/bin/mise && rm /tmp/mise && mise --version

# ---- toolchains: the mainstream set, each version mise can switch to -------
FROM base AS toolchains
COPY --chown=orrery:orrery mise.toml /home/orrery/.config/mise/config.toml
# Prebuilt toolchains first, then the two mise compiles from source (ruby, php),
# so a failure in a compile does not throw away the downloads.
RUN mise install node python java go rust dotnet bun deno maven gradle
RUN mise install ruby php && mise reshim && mise ls --installed

# Package managers and global CLIs the agents reach for.
RUN mise exec node@22 -- npm install -g pnpm@10 yarn@1 && mise reshim
RUN mise exec python@3.13 -- pip install --user --no-cache-dir uv pipx poetry
RUN mise exec rust@stable -- cargo install --locked cargo-nextest just

# Headless browsers for UI tests (Playwright's chromium only; the rest is a pull away).
# --with-deps installs the system libraries through the passwordless sudo above.
RUN mise exec node@22 -- pnpm dlx playwright@1.56.0 install --with-deps chromium

# ---- final ------------------------------------------------------------------
FROM toolchains AS final
# Shared read-only caches the runner bind-mounts from the host (pnpm store,
# cargo registry, maven .m2). Pre-created so the mounts have owners: / is
# root's, so through sudo, then handed to orrery.
# The runner runs installs with `sh -lc`, and Ubuntu's /etc/profile resets PATH
# for a login shell: profile.d puts mise's shims back in front.
RUN sudo mkdir -p /caches/pnpm /caches/cargo-registry /caches/m2 /caches/pip /work \
    && sudo chown -R orrery:orrery /caches /work \
    && printf '%s\n' 'export PATH="$HOME/.local/share/mise/shims:$HOME/.local/bin:$HOME/.cargo/bin:$PATH"' \
       | sudo tee /etc/profile.d/10-mise.sh >/dev/null \
    && mise exec node@22 -- pnpm config set store-dir /caches/pnpm
ENV PATH=$PATH:/home/orrery/.cargo/bin \
    CARGO_HOME=/home/orrery/.cargo CARGO_REGISTRIES_CRATES_IO_PROTOCOL=sparse \
    PIP_CACHE_DIR=/caches/pip MAVEN_OPTS=-Dmaven.repo.local=/caches/m2 \
    ORRERY_UNIVERSAL=2026.10
WORKDIR /work
LABEL org.opencontainers.image.title="orrery-universal" \
      org.opencontainers.image.description="Orrery Cloud session environment: Ubuntu 24.04 + mise + mainstream toolchains" \
      org.opencontainers.image.source="https://github.com/kouji-dev/orrery"
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["bash", "-l"]
