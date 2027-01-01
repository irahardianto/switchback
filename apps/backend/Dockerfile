# syntax=docker/dockerfile:1.7

# Switchback Backend Multi-Stage Production Dockerfile
# Build from repository root:
#   docker build -f apps/backend/Dockerfile -t switchback-api:local apps/backend
#
# Uses Debian 12 (Bookworm) in the builder stage to match the glibc ABI of
# gcr.io/distroless/cc-debian12:nonroot in the runtime stage.

FROM rust:1.98.1-slim-bookworm@sha256:ff521445a372125ed4f76e1453a1f8098f2d05332d1601d30db1c1f62757e730 AS builder

WORKDIR /app

# Install minimal native build tooling required by aws-lc-rs (used via rustls).
# Zero OpenSSL (libssl-dev) or protobuf (protoc) dependencies are used.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        cmake=3.25.* \
        make=4.3-* \
    && rm -rf /var/lib/apt/lists/*

# Copy Cargo workspace manifests first to cache dependency compilation layers.
COPY Cargo.toml Cargo.lock clippy.toml rustfmt.toml ./
COPY crates/switchback-domain/Cargo.toml crates/switchback-domain/Cargo.toml
COPY crates/switchback-engine/Cargo.toml crates/switchback-engine/Cargo.toml
COPY crates/switchback-providers/Cargo.toml crates/switchback-providers/Cargo.toml
COPY crates/switchback-ai/Cargo.toml crates/switchback-ai/Cargo.toml
COPY crates/switchback-server/Cargo.toml crates/switchback-server/Cargo.toml

# Pre-compile third-party workspace dependencies using stub entrypoints.
RUN mkdir -p \
      crates/switchback-domain/src \
      crates/switchback-engine/src \
      crates/switchback-providers/src \
      crates/switchback-ai/src \
      crates/switchback-server/src \
    && printf 'pub fn _stub() {}\n' > crates/switchback-domain/src/lib.rs \
    && printf 'pub fn _stub() {}\n' > crates/switchback-engine/src/lib.rs \
    && printf 'pub fn _stub() {}\n' > crates/switchback-providers/src/lib.rs \
    && printf 'pub fn _stub() {}\n' > crates/switchback-ai/src/lib.rs \
    && printf 'pub fn _stub() {}\n' > crates/switchback-server/src/lib.rs \
    && printf 'fn main() {}\n' > crates/switchback-server/src/main.rs \
    && cargo build --release --locked -p switchback-server \
    && rm -rf crates/*/src

# Copy full workspace source and compile the production binary.
COPY crates/ crates/
RUN find crates -name '*.rs' -exec touch {} + \
    && cargo build --release --locked -p switchback-server \
    && strip /app/target/release/switchback-server

# Stage 2: Minimal non-root distroless runtime image (UID/GID 65532)
FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f

WORKDIR /app

COPY --from=builder --chown=65532:65532 /app/target/release/switchback-server /app/switchback-server

ENV PORT=8080
ENV RUST_LOG=info

EXPOSE 8080

USER 65532:65532

# Distroless omits shell/curl; Cloud Run manages HTTP /health and /ready probes directly.
HEALTHCHECK NONE

ENTRYPOINT ["/app/switchback-server"]
