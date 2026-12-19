# Server API dan worker transcoding. Kodenya satu workspace, jadi dibangun sekali lalu dipisah:
#   docker build -f deploy/backend.Dockerfile --target server -t nada-server .
#   docker build -f deploy/backend.Dockerfile --target worker -t nada-worker .

FROM rust:1.95-bookworm AS build
WORKDIR /src
# Query sqlx diperiksa terhadap .sqlx/, tanpa database.
ENV SQLX_OFFLINE=true
COPY Cargo.toml Cargo.lock ./
COPY api/catalog.rs api/
COPY .sqlx .sqlx
COPY core core
COPY infra infra
COPY ytmusic ytmusic
COPY server server
COPY worker worker
# Aplikasi Tauri satu workspace tetapi tidak dibangun di sini; Cargo cukup melihat manifesnya.
COPY app/src-tauri/Cargo.toml app/src-tauri/build.rs app/src-tauri/
COPY app/src-tauri/media/Cargo.toml app/src-tauri/media/build.rs app/src-tauri/media/
RUN mkdir -p app/src-tauri/src app/src-tauri/media/src \
    && touch app/src-tauri/src/lib.rs app/src-tauri/src/main.rs app/src-tauri/media/src/lib.rs
RUN cargo build --release --locked -p nada-server -p nada-worker

FROM debian:bookworm-slim AS server
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/nada-server /usr/local/bin/
# Pemilik folder ini diwarisi volume baru, supaya pengguna nobody bisa menulis.
RUN install -d -o nobody -g nogroup /data/storage
USER nobody
EXPOSE 8080
CMD ["nada-server"]

FROM debian:bookworm-slim AS worker
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates ffmpeg && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/nada-worker /usr/local/bin/
RUN install -d -o nobody -g nogroup /data/storage
USER nobody
ENV WORK_DIR=/tmp/nada
CMD ["nada-worker"]
