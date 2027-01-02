#!/usr/bin/env bash
# Build the GDExtension and stage it into the drop-in addon and the demo project.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
profile="${1:-debug}"
cd "$root"

if [[ "$profile" == "release" ]]; then
  cargo build -p helix_gdext --release
  src="$root/target/release/libhelix_gdext.so"
  linux_name="libhelix_gdext.linux.release.x86_64.so"
  win_src="$root/target/release/helix_gdext.dll"
  win_name="helix_gdext.windows.release.x86_64.dll"
else
  cargo build -p helix_gdext
  src="$root/target/debug/libhelix_gdext.so"
  linux_name="libhelix_gdext.linux.debug.x86_64.so"
  win_src="$root/target/debug/helix_gdext.dll"
  win_name="helix_gdext.windows.debug.x86_64.dll"
fi

stage() {
  local dest="$1"
  mkdir -p "$dest/bin"
  if [[ "$dest" != "$root/addons/helix_engine" ]]; then
    cp "$root/addons/helix_engine/helix_engine.gdextension" "$dest/helix_engine.gdextension"
  fi
  mkdir -p "$dest/materials" "$dest/editor" "$dest/shaders"
  if [[ "$dest" != "$root/addons/helix_engine" ]]; then
    cp "$root/addons/helix_engine/materials/"*.tres "$dest/materials/"
    cp "$root/addons/helix_engine/plugin.cfg" "$dest/plugin.cfg"
    cp "$root/addons/helix_engine/plugin.gd" "$dest/plugin.gd"
    cp "$root/addons/helix_engine/editor/"*.gd "$dest/editor/"
    cp "$root/addons/helix_engine/shaders/"* "$dest/shaders/"
  fi
  if [[ -f "$src" ]]; then
    cp "$src" "$dest/bin/$linux_name"
  fi
  if [[ -f "$win_src" ]]; then
    cp "$win_src" "$dest/bin/$win_name"
  fi
}

stage "$root/addons/helix_engine"
stage "$root/demo/addons/helix_engine"
echo "Staged HelixEngine addon ($profile)."
