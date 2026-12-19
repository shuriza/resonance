# Aplikasi web statis. Alamat API ditanam saat build:
#   docker build -f deploy/web.Dockerfile --build-arg VITE_API_URL=https://api.contoh.id -t nada-web .

FROM rust:1.95-bookworm AS wasm
WORKDIR /src
RUN rustup target add wasm32-unknown-unknown && cargo install wasm-pack --version 0.15.2 --locked
COPY Cargo.toml Cargo.lock ./
COPY api/catalog.rs api/
COPY core core
COPY infra/Cargo.toml infra/
COPY ytmusic/Cargo.toml ytmusic/
COPY server/Cargo.toml server/
COPY worker/Cargo.toml worker/
COPY app/src-tauri/Cargo.toml app/src-tauri/build.rs app/src-tauri/
COPY app/src-tauri/media/Cargo.toml app/src-tauri/media/build.rs app/src-tauri/media/
RUN for crate in infra ytmusic server worker app/src-tauri app/src-tauri/media; do mkdir -p $crate/src && touch $crate/src/lib.rs $crate/src/main.rs; done
RUN wasm-pack build core --target web --release --no-pack --out-dir /wasm --out-name nada_core -- --no-default-features --features wasm

FROM node:24-bookworm-slim AS build
WORKDIR /src
RUN corepack enable
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY app app
COPY --from=wasm /wasm app/src/lib/wasm/nada-core
RUN pnpm install --frozen-lockfile
ARG VITE_API_URL
RUN test -n "$VITE_API_URL" || (echo "VITE_API_URL wajib diisi" >&2; exit 1)
RUN pnpm build

FROM caddy:2-alpine
COPY deploy/Caddyfile /etc/caddy/Caddyfile
COPY --from=build /src/app/build /srv
