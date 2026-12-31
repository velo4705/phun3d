#!/usr/bin/env bash
# Build and run Phun3D.
#
# winit/wgpu dlopen X11, xkbcommon, GL and Vulkan libraries at runtime, so the
# cargo-built binary needs those directories on LD_LIBRARY_PATH. On a normal
# distro they are in the default loader path; on NixOS / minimal shells they
# live under /nix/store and are not linked globally. This script collects the
# needed directories from:
#   1. the existing LD_LIBRARY_PATH,
#   2. the freedesktop/Flatpak runtime multiarch directory (/usr/lib/...),
#   3. the exact versioned SONAMEs inside /nix/store/*/lib.
set -euo pipefail
cd "$(dirname "$0")"

cargo build -p phun3d-app

LP="${LD_LIBRARY_PATH:-}"
add_path() {
  local d="$1"
  [ -d "$d" ] || return 0
  case ":$LP:" in
    *":$d:"*) : ;;
    *) LP="${LP:+$LP:}$d" ;;
  esac
}

# 1) Flatpak / Debian-style runtime directories.
HAVE_USR_MULTIARCH=0
if [ -d /usr/lib/x86_64-linux-gnu ]; then
  HAVE_USR_MULTIARCH=1
fi
for d in /usr/lib/x86_64-linux-gnu /usr/lib64 /usr/lib; do
  add_path "$d"
done

# NixOS exposes the active GPU userspace under /run/opengl-driver.
if [ -d /run/opengl-driver/lib ]; then
  add_path /run/opengl-driver/lib
fi

# 2) Nix store: locate the exact runtime SONAMEs winit/wgpu open.
if [ -d /nix/store ]; then
  shopt -s nullglob
  SONAMES=(
    libX11.so.6 libX11-xcb.so.1 libxcb.so.1 libxcb-cursor.so.0
    libxkbcommon.so.0 libXcursor.so.1 libXrandr.so.2 libXi.so.6
    libXext.so.6 libXxf86vm.so.1 libXrender.so.1 libXinerama.so.1
    libXfixes.so.3 libXcomposite.so.1 libXdamage.so.1
    libvulkan.so.1 libGL.so.1 libEGL.so.1 libGLESv2.so.2
    libwayland-client.so.0 libwayland-cursor.so.0 libwayland-egl.so.1
  )
  for son in "${SONAMES[@]}"; do
    for f in /nix/store/*/lib/"$son"; do
      add_path "$(dirname "$f")"
    done
  done

  # Best-effort software/GL DRI drivers for bare NixOS shells.
  if [ -z "${LIBGL_DRIVERS_PATH:-}" ]; then
    DRI=""
    for d in /run/opengl-driver/lib/dri /nix/store/*-mesa-*/lib/dri; do
      [ -d "$d" ] && DRI="${DRI:+$DRI:}$d"
    done
    [ -n "$DRI" ] && export LIBGL_DRIVERS_PATH="$DRI"
  fi

  # On a pure NixOS host (no Debian multiarch dir), point the Vulkan loader at
  # the active driver ICDs if the environment does not already configure one.
  if [ "$HAVE_USR_MULTIARCH" = "0" ] && [ -z "${VK_ICD_FILENAMES:-}" ]; then
    ICDS=""
    for j in /run/opengl-driver/share/vulkan/icd.d/*.json \
             /nix/store/*-mesa-*/share/vulkan/icd.d/*.json; do
      [ -f "$j" ] && ICDS="${ICDS:+$ICDS:}$j"
    done
    [ -n "$ICDS" ] && export VK_ICD_FILENAMES="$ICDS"
  fi
fi

export LD_LIBRARY_PATH="$LP"

exec ./target/debug/phun3d "$@"
