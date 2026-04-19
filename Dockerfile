FROM rust:1.78-slim AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev protobuf-compiler ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY . .

WORKDIR /app/wallet-service
RUN cargo build --release

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 appuser \
    && useradd -u 10001 -g appuser -M -s /usr/sbin/nologin appuser

WORKDIR /app
COPY --from=builder /app/target/release/titan-wallet /app/titan-wallet
COPY --from=builder /app/wallet-service/migrations /app/migrations

USER appuser
EXPOSE 50051 8081

ENTRYPOINT ["/app/titan-wallet"]
