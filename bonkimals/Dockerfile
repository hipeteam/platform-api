# Build stage
FROM rust:1.100-bookworm AS builder

WORKDIR /app

RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY crates/bm-protocol/Cargo.toml crates/bm-protocol/
COPY crates/bm-sim/Cargo.toml crates/bm-sim/
COPY crates/bm-server/Cargo.toml crates/bm-server/

RUN mkdir -p crates/bm-protocol/src crates/bm-sim/src crates/bm-server/src \
    && echo "fn main() {}" > crates/bm-server/src/main.rs \
    && echo "pub fn dummy() {}" > crates/bm-protocol/src/lib.rs \
    && echo "pub fn dummy() {}" > crates/bm-sim/src/lib.rs \
    && cargo build --release --workspace 2>/dev/null || true

COPY crates/bm-protocol/src crates/bm-protocol/src
COPY crates/bm-sim/src crates/bm-sim/src
COPY crates/bm-server/src crates/bm-server/src

RUN cargo build --release --bin bm-server

# Runtime stage
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/bm-server /app/bm-server

EXPOSE 3000

ENV RUST_LOG=info
ENV JWT_SECRET=change-me-in-production
ENV TICKET_SECRET=change-me-in-production

CMD ["/app/bm-server"]