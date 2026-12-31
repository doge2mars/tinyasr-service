# tinyasr-service

Lightweight offline multilingual speech-to-text microservice (`v0.2.0`) wrapping [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) with **Rust**, **Axum 0.8**, and **ffmpeg**.

Supports both **HTTP batch transcription** and **WebSocket real-time streaming** ("speak and see words immediately"), plus a built-in Web test bench. Runs purely on CPU with **~112 MiB RAM** resident for Chinese + English + Silero VAD.

## Features

- **Low footprint & CPU-only**: ~112 MiB RAM with `zh.tzf`, `en-es-it-pt.tzf`, and `silero_vad.onnx` loaded (no GPU required).
- **WebSocket live streaming** (`GET /ws/transcribe`): ingests raw 16 kHz mono PCM (`i16` or `f32`) with zero `ffmpeg` overhead and emits progressive `committed` / `open` / `tail` updates plus a refined `final` result.
- **HTTP batch transcription** (`POST /transcribe`): accepts `.webm`, `.m4a`, `.mp3`, `.wav`, `.ogg`, etc. via `ffmpeg` pipe with hotword biasing and optional segment timestamps.
- **Built-in Web UI** (`GET /`): live streaming & batch recording modes, audio file upload, hotwords input, level meter, and one-click copy.
- **Optional token auth**: protects HTTP and WebSocket endpoints via `ASR_API_TOKEN`.
- **Clean container layout**: model weights are kept out of the Docker image and bind-mounted read-only (`./models:/app/models:ro`).

## Quick Start

```bash
git clone https://github.com/doge2mars/tinyasr-service.git
cd tinyasr-service

# 1. Download default models (zh, en, silero_vad) into ./models
./download-models.sh
# Tip: use a mirror if Hugging Face is slow, or switch to GitHub:
#   HF_ENDPOINT=https://hf-mirror.com ./download-models.sh
#   ./download-models.sh --source github

# 2. Configure environment (optional)
cp .env.example .env

# 3. Pull pre-built image from GHCR and start
docker compose pull && docker compose up -d
# Or build locally as a fallback:
#   docker compose up -d --build
```

Open `http://localhost:8891/` in your browser or check health:

```bash
curl http://localhost:8891/health
```

> `download-models.sh` also supports `--dir <path>`, `--source hf|github`, `--models "zh.tzf,en-es-it-pt.tzf,silero_vad.onnx"`, and `--force`.

## API Reference

### `GET /`

Built-in Web test bench with two modes: live WebSocket streaming (default) and whole-utterance recording, plus audio file upload and hotword input.

### Built-in Icons & Favicons

Public (unauthenticated) static assets for browser tabs and self-hosted navigation dashboards (`Cache-Control: public, max-age=86400`):

- `GET /favicon.ico` (`image/x-icon`)
- `GET /favicon.svg` (`image/svg+xml`)
- `GET /icon.png` / `GET /logo.png` (`image/png`, 192×192)
- `GET /apple-touch-icon.png` (`image/png`, 180×180)

### `GET /health`

Returns loaded languages, runtime configuration, and capabilities:

```json
{
  "ok": true,
  "service": "tinyasr-service",
  "tinyasr_version": 10,
  "languages": ["en", "zh"],
  "model_langs": {
    "en": ["en", "es", "it", "pt"],
    "zh": ["zh-Hans", "zh-Hant"]
  },
  "threads": 4,
  "max_concurrency": 2,
  "ws_streaming": true,
  "auth_enabled": false,
  "max_audio_seconds": 180
}
```

### `POST /transcribe`

Upload audio via `multipart/form-data`:

| Field | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `file` (or `audio`) | file | Yes | Any format readable by `ffmpeg` (`.webm`, `.m4a`, `.mp3`, `.wav`, `.ogg`, etc.) |
| `lang` | string | No | `zh` (default) or `en` |
| `hotwords` | string | No | Comma-separated or JSON array of biasing phrases (max 120) |
| `include_segments` | string | No | `1` / `true` to include segment timestamps |

Example:

```bash
curl -F "file=@sample.m4a" \
     -F "lang=zh" \
     -F "hotwords=keyword1,keyword2" \
     -F "include_segments=true" \
     http://localhost:8891/transcribe
```

Response fields: `ok`, `text`, `lang`, `audio_duration_ms`, `elapsed_ms`, `rtf`, `hotwords_count`, and optional `segments` (`[{ text, start_ms, end_ms }]`).

### `GET /ws/transcribe`

WebSocket endpoint for real-time streaming transcription of **16 kHz mono PCM** audio.

**Query parameters:**

- `lang`: `zh` (default) or `en`
- `format`: `i16` (default, little-endian signed 16-bit PCM) or `f32` (little-endian float32 PCM)
- `hotwords`: optional comma-separated or JSON array of biasing phrases
- `token`: optional API token when `ASR_API_TOKEN` is enabled

**Client → Server messages:**

- **Binary frame**: raw 16 kHz mono PCM chunk (`i16` or `f32` matching `format`)
- **Text JSON commands**:
  - `{"type": "config", "hotwords": ["term1", "term2"]}` — update hotwords mid-session
  - `{"type": "stop"}` (or `{"type": "finish"}`) — flush and finalize the session
  - `{"type": "ping"}` — keepalive ping (replies with `{"type": "pong"}`)

**Server → Client JSON events:**

- `ready`: `{ type, lang, sample_rate, format, max_audio_seconds, hotwords_count }`
- `update`: `{ type, committed, open, tail, text, is_final: false, audio_duration_ms }`
- `final`: `{ type, committed, open: "", tail: "", text, is_final: true, audio_duration_ms, elapsed_ms, rtf, hotwords_count }`
- `error`: `{ type: "error", error }`
- `pong`: `{ type: "pong" }`

## Environment Variables

| Variable | Default | Description |
| :--- | :--- | :--- |
| `ASR_HOST` | `0.0.0.0` | Bind address inside container |
| `ASR_PORT` | `8891` | HTTP / WebSocket listen port |
| `ASR_MODELS_DIR` | `/app/models` | Directory containing model files |
| `ASR_ZH_MODEL` | `zh.tzf` | Chinese model filename |
| `ASR_EN_MODEL` | `en-es-it-pt.tzf` | English model filename |
| `ASR_VAD_MODEL` | `silero_vad.onnx` | Silero VAD model filename |
| `ASR_THREADS` | `4` (capped to CPU count) | Inference worker threads |
| `ASR_MAX_CONCURRENCY` | `2` | Max concurrent transcription sessions |
| `ASR_API_TOKEN` | *(empty)* | Optional auth token; required before public exposure |
| `ASR_MAX_AUDIO_SECONDS` | `180` | Max duration per request/session (seconds) |
| `ASR_MAX_UPLOAD_MB` | `25` | Max multipart upload body size (MiB) |

## Reverse Proxy & Security

- **HTTPS for browser mic access**: Browsers only grant microphone permissions on `https://` origins (or `http://localhost`). Put this service behind a TLS-terminating reverse proxy such as Nginx or Nginx Proxy Manager.
- **WebSocket upgrade**: Enable WebSocket support (`Upgrade` / `Connection` headers) on the reverse proxy host. In Nginx Proxy Manager, toggle **Websockets Support** on the proxy host details page.
- **Authentication**: Set `ASR_API_TOKEN` in `.env` before exposing the service beyond a trusted LAN. Protected requests accept:
  - `Authorization: Bearer <token>` header
  - `X-API-Key: <token>` header
  - `?token=<token>` query parameter (for WebSocket clients)

## Build & CPU Notes

- Upstream `tinyasr` uses stabilized AVX-512 / AVX-VNNI intrinsics and requires **Rust >= 1.89** (`Dockerfile` uses `rust:slim-bookworm`).
- The default `Dockerfile` builds with `RUSTFLAGS="-C target-cpu=x86-64-v3"`, which works on modern x86_64 CPUs with AVX2 and allows runtime AVX-VNNI dispatch. Adjust or remove `RUSTFLAGS` when building for older x86_64 CPUs or ARM64 hosts.

## Benchmark Reference

Measured on **Intel N150** (4C/4T, AVX-VNNI, CPU-only, 4 threads, `ASR_MAX_CONCURRENCY=2`):

- **Resident memory**: `112.4 MiB` (`zh.tzf` + `en-es-it-pt.tzf` + `silero_vad.onnx`)
- **HTTP batch (`POST /transcribe`)**:
  - Chinese `8.2s` `.m4a`: `593 ms` (`RTF 0.072`, ~14x realtime)
  - English `3.6s` `.m4a`: `178 ms` (`RTF 0.049`, ~20x realtime)
- **WebSocket streaming (`GET /ws/transcribe`)**:
  - Chinese `8.6s` (4 hotwords): 19 live updates, `wall_ms=5332 ms` (`RTF 0.609`)
  - English `4.0s` (1 hotword): 11 live updates, `wall_ms=1643 ms` (`RTF 0.395`)

## Credits & License

- Built on [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr)
- Pre-trained models from [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR)
- Voice activity detection via [Silero VAD](https://github.com/snakers4/silero-vad)

Licensed under the [Apache License 2.0](LICENSE).
