#!/usr/bin/env bash
# Runs `pnpm tauri "$@"` for the release workflow (#19). The workflow hands the Apple signing
# secrets to its build step only, and a secret that isn't set arrives as an empty variable. The
# bundler treats a variable that exists as set: an empty APPLE_CERTIFICATE makes it try (and
# fail) to import a certificate. So with no certificate, every Apple variable is removed and the
# build is ad-hoc signed and not notarized.
set -euo pipefail
apple=(APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID)
if [ -z "${APPLE_CERTIFICATE:-}" ]; then
  for v in "${apple[@]}"; do unset "$v"; done
  if [ "$(uname -s)" = Darwin ]; then export APPLE_SIGNING_IDENTITY=-; fi
fi
exec pnpm tauri "$@"
