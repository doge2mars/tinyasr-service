FROM rust:slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY Cargo.toml ./
COPY src ./src

ENV RUSTFLAGS="-C target-cpu=x86-64-v3"
RUN cargo build --release

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg ca-certificates curl && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /src/target/release/tinyasr-service /app/tinyasr-service

ENV ASR_HOST=0.0.0.0 \
    ASR_PORT=8891 \
    ASR_MODELS_DIR=/app/models \
    ASR_ZH_MODEL=zh.tzf \
    ASR_EN_MODEL=en-es-it-pt.tzf \
    ASR_VAD_MODEL=silero_vad.onnx \
    ASR_THREADS=4 \
    ASR_MAX_AUDIO_SECONDS=180 \
    ASR_MAX_UPLOAD_MB=25

EXPOSE 8891

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8891/health || exit 1

CMD ["/app/tinyasr-service"]
