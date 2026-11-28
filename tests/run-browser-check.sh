#!/bin/sh
# Runs the Chromium end-to-end check against a built dist/ directory.
# Locally and in CI; see HANDOFF.md for the Podman socket setup on macOS.
set -e
repo=docker.io/selenium/standalone-chromium
digest=sha256:0b6ec3db9dd0ed445c1faabec4ae11c6e97fb65bc5ef0cbcafd8ecf61dbbc58c
runtime=${CONTAINER_RUNTIME:-docker}
exec "$runtime" run --rm --pull=missing --network=none \
  -v "$PWD/dist:/site:ro" \
  -v "$PWD/tests/browser.py:/check.py:ro" \
  --entrypoint python3 "$repo@$digest" /check.py
