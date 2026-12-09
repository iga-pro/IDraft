#!/usr/bin/env bash
# System packages needed to build, bundle and e2e-test IDraft on Ubuntu 22.04+.
set -euo pipefail
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev \
  patchelf libxdo-dev file rpm webkit2gtk-driver xvfb
