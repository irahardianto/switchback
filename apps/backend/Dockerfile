# syntax=docker/dockerfile:1.7

# Switchback Backend Multi-Stage Production Dockerfile
# Build from repository root:
#   docker build -f apps/backend/Dockerfile -t switchback-api:local apps/backend
#
# Uses Debian 13 (Trixie) in the builder stage to match the glibc ABI of
# gcr.io/distroless/cc-debian13:nonroot in the runtime stage.

FROM rust:1.101.0-slim-trixie@sha256:80ef3a39857119e38e07dec5b547e64e0834a0454a94786fd3b4addf82d18f97 AS builder

WORKDIR /app

# Install minimal native build tooling required by aws-lc-rs (used via rustls).
# Zero OpenSSL (libssl-dev) or protobuf (protoc) dependencies are used.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        cmake=3.31.* \
        make=4.4.* \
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
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd

WORKDIR /app

COPY --from=builder --chown=65532:65532 /app/target/release/switchback-server /app/switchback-server

ENV PORT=8080
ENV RUST_LOG=info

EXPOSE 8080

USER 65532:65532

# Distroless omits shell/curl; Cloud Run manages HTTP /health and /ready probes directly.
HEALTHCHECK NONE

ENTRYPOINT ["/app/switchback-server"]
