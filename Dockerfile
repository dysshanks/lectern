# syntax=docker/dockerfile:1
# Lectern image: one binary, two services (server and worker), one data volume.

FROM node:22-bookworm-slim AS web
WORKDIR /src
COPY web ./web
# The compiler version is pinned so the image matches scripts/build-web.sh.
RUN npm install --global typescript@5.7.2 \
    && tsc -p web/tsconfig.json

FROM rust:1.96-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p lectern-cli

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /srv/lectern --shell /usr/sbin/nologin lectern

WORKDIR /srv/lectern
COPY --from=build /src/target/release/lectern /usr/local/bin/lectern
COPY --from=web /src/web /usr/local/share/lectern/web
COPY deploy/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
RUN chmod 0755 /usr/local/bin/docker-entrypoint.sh \
    && mkdir -p /srv/lectern/db /srv/lectern/staging /srv/lectern/quarantine \
       /srv/lectern/published /srv/lectern/covers /srv/lectern/thumbnails \
       /srv/lectern/temporary /srv/lectern/manifests \
    && chown -R lectern:lectern /srv/lectern /usr/local/share/lectern

USER lectern
ENV LECTERN_BIND=0.0.0.0:8080 \
    LECTERN_DB=/srv/lectern/db/lectern.sqlite \
    LECTERN_STORAGE_ROOT=/srv/lectern \
    LECTERN_STATIC_DIR=/usr/local/share/lectern/web/dist \
    LECTERN_MAX_UPLOAD_BYTES=209715200

EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/readyz || exit 1

ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["server"]
