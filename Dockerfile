FROM node:22-bookworm-slim AS ui
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-fund --no-audit
COPY ui ui
COPY index.html vite.config.ts tsconfig.json ./
RUN npm run build

FROM rust:1.100-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock build.rs ./
COPY src src
COPY migrations migrations
COPY --from=ui /app/dist dist
RUN cargo build --locked --release --bin inventra

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && useradd --system --create-home inventra
COPY --from=build /app/target/release/inventra /usr/local/bin/inventra
USER inventra
ENTRYPOINT ["inventra","--server"]
