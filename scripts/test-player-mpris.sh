#!/usr/bin/env bash
# ewe Player's MPRIS server (org.mpris.MediaPlayer2.<name>) end to end on a PRIVATE
# session bus: dbus-run-session starts its own bus, so neither the test player nor
# playerctl ever sees the person's session (their real players, the live shell).
set -euo pipefail
cd "$(dirname "$0")/.."
exec dbus-run-session -- env EWE_TEST_PRIVATE_BUS=1 \
  cargo test -p ewe-player-core --lib mpris_on_a_private_bus -- --ignored --nocapture
