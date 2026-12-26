#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
  --help|-h) echo 'Uso: ./build-local.sh [--dir]'; exit 0 ;;
  --dir) args=(--no-bundle) ;;
  '') args=() ;;
  *) echo 'Argumento inválido. Use --help.' >&2; exit 2 ;;
esac
for tool in cargo node npm; do
  command -v "$tool" >/dev/null || { echo "Instale $tool antes de compilar." >&2; exit 1; }
done
npm ci
npm run check
npm test
if [ "$(uname -s)" = Darwin ]; then
  export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
fi
npm run dist -- "${args[@]}"
