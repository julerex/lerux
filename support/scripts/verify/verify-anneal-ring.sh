#!/usr/bin/env bash
# Prove the plain lerux-ring counters with Anneal 0.2.0-alpha.16.
#
# cargo-anneal and its toolchain cache live in deps/anneal, which is
# gitignored. The receipt is build/anneal/lerux-ring.receipt.json.
# This script does not use build/host or build/target, and it does not
# pass a sandbox bypass.
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
version="0.2.0-alpha.16"
anneal_root="${root}/deps/anneal"
receipt="${root}/build/anneal/lerux-ring.receipt.json"

export PATH="${anneal_root}/bin:${PATH}"
export XDG_CACHE_HOME="${anneal_root}/cache"

if ! command -v bwrap >/dev/null 2>&1; then
  if [[ ! -d /sys/kernel/security/landlock || ! -f /proc/sys/kernel/seccomp/actions_avail ]]; then
    echo "Anneal needs bubblewrap, or Landlock plus seccomp" >&2
    exit 1
  fi
fi

if [[ ! -x "${anneal_root}/bin/cargo-anneal" ]] \
  || ! cargo anneal --version | grep -q "cargo-anneal ${version}"; then
  mkdir -p "${anneal_root}"
  cargo install --locked --root "${anneal_root}" "cargo-anneal@${version}"
fi

cargo anneal setup --clear-old --color never

mkdir -p "${root}/build/anneal"

selects=()
for width in word16 word32 word64; do
  for fn in len is_empty is_full advance advance_tail advance_head; do
    selects+=(--select "${width}::${fn}")
  done
done

cd "${root}"
cargo anneal verify rustc userspace/crates/queue/lerux-ring/src/lib.rs \
  --crate-name lerux_ring \
  --edition 2024 \
  "${selects[@]}" \
  --spec-file Spec=userspace/crates/queue/lerux-ring/anneal/Spec.lean \
  --proof-file Proof=userspace/crates/queue/lerux-ring/anneal/Proof.lean \
  --color never \
  --lean-memory-mb 8192 \
  --child-timeout-secs 1800 \
  --receipt-out "${receipt}"

python3 - "${receipt}" <<'PY'
import json
import sys

receipt = json.load(open(sys.argv[1]))
if receipt.get("schema_version") != 3:
    raise SystemExit(f"schema_version is {receipt.get('schema_version')}, expected 3")
if receipt.get("status") != "selected_unit_verified":
    raise SystemExit(f"status is {receipt.get('status')}, expected selected_unit_verified")
if receipt.get("taint_reasons"):
    raise SystemExit(f"taint_reasons is {receipt.get('taint_reasons')}")
print("receipt schema 3, selected_unit_verified, untainted")
PY
