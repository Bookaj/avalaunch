#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
echo "=== 1. Frontend TypeScript + Vite Build ==="
npm run build

echo "=== 2. Rust Unit & IPC E2E Integration Tests ==="
nix develop -c bash -c "cd src-tauri && cargo test --test e2e_ipc -- --test-threads=1 -- --nocapture"
