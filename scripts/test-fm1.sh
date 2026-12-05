#!/usr/bin/env bash
# org.freedesktop.FileManager1 in ewe Files (the libewe app), on a private bus.
#
# Under dbus-run-session — never the real session bus:
#   1. another file manager holds the name: ewe Files does not take it;
#   2. the name is free: ewe Files claims it, and ShowItems / ShowFolders /
#      ShowItemProperties reach the app with their file URIs decoded.
# The code under test is apps/files-native/src/services/devices.rs and
# crates/files-core/src/dbus.rs.
#
#   scripts/test-fm1.sh
set -euo pipefail
cd "$(dirname "$0")/.."
command -v dbus-run-session >/dev/null || { echo "skip  no dbus-run-session"; exit 0; }
exec dbus-run-session -- env EWE_FILES_TEST_BUS=private \
  cargo test -p ewe-files-native --test fm1 -- --ignored --nocapture
