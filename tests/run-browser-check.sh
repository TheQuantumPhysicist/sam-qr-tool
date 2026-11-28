#!/bin/sh
# Runs the Chromium end-to-end check against a built dist/ directory.
# Locally and in CI; see HANDOFF.md for the Podman socket setup on macOS.
set -e
repo=docker.io/selenium/standalone-chromium
# The manifest-LIST digest: covers linux/amd64 (CI) and linux/arm64 (macOS).
digest=sha256:63b48b7cfab51ae3604bd11f83d62146961f707bebbce4f98ac542e0be29b645
runtime=${CONTAINER_RUNTIME:-docker}
exec "$runtime" run --rm --pull=missing --network=none \
  -v "$PWD/dist:/site:ro" \
  -v "$PWD/tests/browser.py:/check.py:ro" \
  --entrypoint python3 "$repo@$digest" /check.py
