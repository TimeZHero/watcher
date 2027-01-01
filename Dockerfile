FROM node:26-trixie-slim AS node

FROM rust:1.101.0-trixie

ARG USER=sail
ARG WWWUSER=1000

ENV SERVER_HOST=0.0.0.0
ENV SERVER_PORT=8080

WORKDIR /app

# Node restarts the server on changes and builds the pages
COPY --link --from=node /usr/local/bin/node /usr/local/bin/node
COPY --link --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm; \
    ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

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
