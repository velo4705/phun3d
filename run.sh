#!/usr/bin/env bash
# Build and run Phun3D. Adds the freedesktop runtime library directory to the
# loader path when present (needed in minimal/Nix-managed shells where X11 and
# Vulkan libraries are dlopen'd and not on the default loader path).
set -euo pipefail
cd "$(dirname "$0")"

cargo build -p phun3d-app

if [ -d /usr/lib/x86_64-linux-gnu ]; then
  export LD_LIBRARY_PATH="/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

exec ./target/debug/phun3d "$@"
