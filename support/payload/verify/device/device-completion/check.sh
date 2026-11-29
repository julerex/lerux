#!/usr/bin/env bash
set -euo pipefail
dir="$(cd "$(dirname "$0")" && pwd)"
exec "$dir/../../agent/implicit/run.sh" "$dir" DeviceCompletion device \
  "CopyChecks:TRUE" \
  "CopyAfterDone"
