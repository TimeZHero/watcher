FROM node:24-trixie-slim AS node

FROM rust:1.100.1-trixie AS toolchain

WORKDIR /app

COPY --link --from=node /usr/local/bin/node /usr/local/bin/node
COPY --link --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm; \
    ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

FROM toolchain AS build

COPY --link . .

# target/ lives in a cache mount, so the binary is copied out of it in the same step
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked && \
    cp target/release/watcher /usr/local/bin/app

RUN --mount=type=cache,target=/tmp/npm-cache \
    npm ci --cache /tmp/npm-cache && \
    npm run build

FROM toolchain AS development

ARG USER=sail
ARG WWWUSER=1000

ENV SERVER_HOST=0.0.0.0
ENV SERVER_PORT=8080
ENV RUN_MIGRATIONS=true

RUN rustup component add rustfmt clippy; \
    useradd --create-home --uid ${WWWUSER} ${USER}; \
    mkdir -p /app/target /usr/local/cargo/registry; \
    chown -R ${WWWUSER}:${WWWUSER} /app /usr/local/cargo

# Docker Desktop shows the bind mount as root-owned, which git refuses
RUN git config --system --add safe.directory /app

COPY --link --chmod=555 scripts/start-container.sh /usr/local/bin/start-container

USER ${WWWUSER}

EXPOSE 8080
ENTRYPOINT ["start-container"]
CMD ["npm", "run", "dev"]

FROM debian:trixie-slim AS production

ARG WWWUSER=65534
ARG COMMIT_SHA
ARG GIT_TAG
ARG BRANCH

ENV COMMIT_SHA=${COMMIT_SHA}
ENV GIT_TAG=${GIT_TAG}
ENV BRANCH=${BRANCH}
ENV SERVER_HOST=0.0.0.0
ENV SERVER_PORT=8080
ENV RUN_MIGRATIONS=true
ENV HOME=/tmp

WORKDIR /app

RUN apt-get update && \
    apt-get install --yes --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/*

COPY --link --chmod=555 scripts/start-container.sh /usr/local/bin/start-container
COPY --link --from=build /usr/local/bin/app /usr/local/bin/app
COPY --link --from=build /app/public public
COPY --link --from=build /app/resources/views resources/views

# Code stays root-owned: only storage/ is writable
RUN mkdir -p storage/app storage/logs && chown -R ${WWWUSER}:${WWWUSER} storage

USER ${WWWUSER}

EXPOSE 8080
HEALTHCHECK --timeout=10s CMD curl --silent --fail http://127.0.0.1:8080/up
ENTRYPOINT ["start-container"]
CMD ["app"]
