#!/usr/bin/env bash
# Proves the kernel in the current folder, which is a copy of the repo that try_mutants.py made.
# It builds in a folder of its own that stays, so only the first run proves the standard library, in about 6 minutes.
set -eu
cache=${COIL_FACTORY_CACHE:-$HOME/.cache/coil-factory}
mkdir -p "$cache/repo"
rm -rf "$cache/repo/crates"
cp -r . "$cache/repo/"
cd "$cache/repo"
exec bazel --output_base="$cache/bazel" build --symlink_prefix=/ --curses=no --color=no //crates/coil_kernel
