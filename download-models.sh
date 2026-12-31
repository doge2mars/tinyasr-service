#!/usr/bin/env bash
set -euo pipefail

MODELS_DIR="${ASR_MODELS_DIR:-./models}"
SOURCE="hf"
FORCE=0
MODELS=("zh.tzf" "en-es-it-pt.tzf" "silero_vad.onnx")
MODELS_OVERRIDE=""

usage() {
  cat <<'USAGE'
Usage: ./download-models.sh [options]

Download and decompress tinyasr model files into ./models (or --dir / $ASR_MODELS_DIR).

Options:
  --dir <path>         Target directory (default: $ASR_MODELS_DIR or ./models)
  --source <hf|github> Download source: hf (default) or github
  --models <list>      Space- or comma-separated filenames (without .gz)
                       Default: zh.tzf en-es-it-pt.tzf silero_vad.onnx
  --force              Re-download even if the file already exists
  -h, --help           Show this help message

Environment:
  HF_ENDPOINT          Override Hugging Face base URL (e.g. https://hf-mirror.com)
  ASR_MODELS_DIR       Default target directory when --dir is not specified
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dir)
      [[ $# -ge 2 ]] || { echo "Error: --dir requires a path" >&2; exit 1; }
      MODELS_DIR="$2"
      shift 2
      ;;
    --source)
      [[ $# -ge 2 ]] || { echo "Error: --source requires hf or github" >&2; exit 1; }
      SOURCE="$2"
      shift 2
      ;;
    --models)
      [[ $# -ge 2 ]] || { echo "Error: --models requires a file list" >&2; exit 1; }
      MODELS_OVERRIDE="$2"
      shift 2
      ;;
    --force)
      FORCE=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: unknown argument '$1'" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$SOURCE" in
  hf)
    HF_BASE="${HF_ENDPOINT:-https://huggingface.co}"
    HF_BASE="${HF_BASE%/}"
    BASE_URL="${HF_BASE}/TelegramMessenger/TinyASR/resolve/main/models"
    ;;
  github)
    BASE_URL="https://raw.githubusercontent.com/dkaraush/tinyasr/main/models"
    ;;
  *)
    echo "Error: invalid --source '$SOURCE' (expected 'hf' or 'github')" >&2
    exit 1
    ;;
esac

if [[ -n "$MODELS_OVERRIDE" ]]; then
  MODELS=()
  IFS=', ' read -r -a parsed_models <<< "$MODELS_OVERRIDE"
  for item in "${parsed_models[@]}"; do
    [[ -n "$item" ]] && MODELS+=("$item")
  done
  if [[ ${#MODELS[@]} -eq 0 ]]; then
    echo "Error: --models produced an empty list" >&2
    exit 1
  fi
fi

mkdir -p "$MODELS_DIR"

TMP_GZ=""
TMP_OUT=""
cleanup() {
  [[ -n "$TMP_GZ" && -f "$TMP_GZ" ]] && rm -f "$TMP_GZ" || true
  [[ -n "$TMP_OUT" && -f "$TMP_OUT" ]] && rm -f "$TMP_OUT" || true
}
trap cleanup EXIT

echo "Model directory : ${MODELS_DIR}"
echo "Download source : ${SOURCE} (${BASE_URL})"

for model in "${MODELS[@]}"; do
  dest="${MODELS_DIR}/${model}"
  if [[ -s "$dest" && "$FORCE" -eq 0 ]]; then
    echo "[skip] ${model} already exists (${dest})"
    continue
  fi

  url="${BASE_URL}/${model}.gz"
  TMP_GZ="${dest}.gz.tmp.$$"
  TMP_OUT="${dest}.tmp.$$"

  echo "[download] ${url}"
  curl -fL --retry 3 --retry-delay 2 -o "$TMP_GZ" "$url"

  echo "[extract] ${model}"
  gzip -dc "$TMP_GZ" > "$TMP_OUT"
  mv -f "$TMP_OUT" "$dest"
  rm -f "$TMP_GZ"
  TMP_GZ=""
  TMP_OUT=""

  size="$(du -h "$dest" | awk '{print $1}')"
  echo "[done] ${dest} (${size})"
done

echo "All requested models are ready."
