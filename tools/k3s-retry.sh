#!/usr/bin/env bash
# Runs tools/k3s-test.sh, waiting and retrying while the cluster's CI quota is full.
#   tools/k3s-retry.sh LOG [k3s-test.sh args…]
log=$1; shift
for i in $(seq 1 90); do
  bash "$(dirname "$0")/k3s-test.sh" "$@" > "$log" 2>&1 && exit 0
  grep -q 'exceeded quota' "$log" || exit 1
  sleep $((45 + RANDOM % 60))
done
exit 1
