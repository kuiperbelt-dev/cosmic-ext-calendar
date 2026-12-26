#!/bin/bash
# The private EDS rig of the shared code; see vendor/cosmic-ext-eds/tools/test-eds.sh. What it builds
# goes to this repository's target folder.
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HERE/../target}
exec "$HERE/../vendor/cosmic-ext-eds/tools/test-eds.sh" "$@"
