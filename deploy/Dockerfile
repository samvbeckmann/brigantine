# The Brigantine Relay with everything it needs to work out logic: a pinned
# Archipelago checkout, Universal Tracker and Python. From the repo's root:
#   docker build -f deploy/Dockerfile -t brigantine-relay .
# See docs/HOSTING.md.

FROM node:22-slim AS admin
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --ignore-scripts
COPY tsconfig.json svelte.config.js vite.config.js vite.admin.config.ts vite.room.config.ts ./
COPY src src
COPY static static
RUN npm run build:admin

FROM rust:1-slim-bookworm AS relay
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY bridge bridge
COPY static static
COPY src-tauri src-tauri
COPY crates crates
COPY --from=admin /src/crates/brigantine-relay/admin-dist crates/brigantine-relay/admin-dist
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked -p brigantine-relay && cp target/release/brigantine-relay /brigantine-relay

FROM python:3.12-slim-bookworm AS archipelago
# Match the version seeds are generated with. The commit is what the tag was
# when this was written; a moved tag fails the build.
ARG AP_VERSION=0.6.8
ARG AP_COMMIT=54803be064fc7e80c4628777ed0b46a9390f255f
ARG UT_VERSION=0.3.8
ARG UT_SHA256=2661cac9e4e337ab260f514c068724e15532d0500dcbc48616b0a26d6ac5b466
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates g++ git && rm -rf /var/lib/apt/lists/*
RUN git clone -q --depth 1 --branch "$AP_VERSION" https://github.com/ArchipelagoMW/Archipelago.git /opt/archipelago \
    && cd /opt/archipelago && test "$(git rev-parse HEAD)" = "$AP_COMMIT" && rm -rf .git
WORKDIR /opt/archipelago
RUN python -m venv /opt/venv
ENV PATH=/opt/venv/bin:$PATH
# Without the packages for windows and clients, which a server never opens;
# requests normally comes with those, and some worlds use it.
# A world whose own package can't be installed is left out, not fatal.
RUN grep -v -i '^kivy\|^pyshortcuts' requirements.txt > /tmp/core.txt \
    && pip install --no-cache-dir -r /tmp/core.txt requests "setuptools>=75,<81" \
    && for f in worlds/*/requirements.txt; do \
         pip install --no-cache-dir -r "$f" --constraint /tmp/core.txt || echo "WARNING: $f was not installed"; \
       done \
    && cythonize -b -i _speedups.pyx && rm -rf build _speedups.c _speedups.cpp _speedups.pyx*
ADD https://github.com/FarisTheAncient/Archipelago/releases/download/Tracker_v${UT_VERSION}/tracker.apworld /tmp/tracker.apworld
RUN echo "$UT_SHA256  /tmp/tracker.apworld" | sha256sum -c - && python -m zipfile -e /tmp/tracker.apworld worlds/ \
    && find worlds/tracker -name __pycache__ -prune -exec rm -rf {} + \
    && python -m compileall -q . || true
# Uploads live on the volume, so they outlast the container.
RUN rm -rf custom_worlds Players && ln -s /data/custom_worlds custom_worlds && ln -s /data/Players Players

FROM python:3.12-slim-bookworm
RUN useradd --uid 1000 --create-home relay && install -d -o relay -g relay -m 700 /data
COPY --from=archipelago /opt/venv /opt/venv
# Archipelago writes its settings and logs beside itself.
COPY --from=archipelago --chown=relay:relay /opt/archipelago /opt/archipelago
COPY --from=relay /brigantine-relay /usr/local/bin/brigantine-relay
COPY deploy/relay.toml /etc/brigantine/relay.toml
COPY --chmod=755 deploy/entrypoint.sh /usr/local/bin/entrypoint.sh
ENV BRIGANTINE_PYTHON=/opt/venv/bin/python SKIP_REQUIREMENTS_UPDATE=1 PYTHONUNBUFFERED=1
USER relay
WORKDIR /data
VOLUME /data
EXPOSE 8787
HEALTHCHECK --interval=60s --timeout=10s --start-period=30s \
    CMD ["python", "-c", "import urllib.request as u; u.urlopen('http://127.0.0.1:8787/health', timeout=8)"]
ENTRYPOINT ["entrypoint.sh"]
