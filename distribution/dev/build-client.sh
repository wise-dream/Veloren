#!/usr/bin/env bash
# Fast local build of the Linux client from the working tree, packaged like a release zip
# (version 0.0.0-dev.<hash>, or 0.0.0-dev.<hash>.dirty with uncommitted changes).
#
#   distribution/dev/build-client.sh [OUTDIR]      default OUTDIR: target/dev-zips
#
# Incremental: the cargo target dir is kept, so after the first build (~15-25 min on 12 cores)
# a change in the game's own crates rebuilds in a few minutes. Profile `no_overflow` (optimized,
# no LTO, incremental), egui debug UI on. Environment: PROFILE, FEATURES_EXTRA, JOBS,
# CARGO_TARGET_DIR. Then for example:
#   distribution/dev/client-smoke.sh --connect 95.216.13.167:14104 <zip> /tmp/smoke
# (the test server must run the same commit: veloren-test deploy <commit>; with uncommitted
# changes the commit hash matches but the client still contains your local changes).
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(git -C "$HERE" rev-parse --show-toplevel)
OUT=${1:-$ROOT/target/dev-zips}
PROFILE=${PROFILE:-no_overflow}
JOBS=${JOBS:-$(( $(nproc) > 2 ? $(nproc) - 2 : 1 ))}
source "$ROOT/distribution/release.env"
FEATURES="$CLIENT_FEATURES,egui-ui${FEATURES_EXTRA:+,$FEATURES_EXTRA}"
eval "$("$HERE/../build/version.sh" --dev)"

cd "$ROOT"
dirty=""
git diff --quiet HEAD -- . ':!distribution' || dirty=1
start=$SECONDS
VELOREN_GIT_VERSION=$veloren_git_version VELOREN_USERDATA_STRATEGY=executable \
    nice -n 15 cargo build --locked --profile "$PROFILE" -j "$JOBS" -p veloren-voxygen --bin veloren-voxygen \
        --no-default-features --features "$FEATURES"
echo "build: $((SECONDS - start)) s (profile $PROFILE, features $FEATURES)" >&2
bin=${CARGO_TARGET_DIR:-$ROOT/target}/$PROFILE/veloren-voxygen
zip=$(PACKAGE_WORKTREE=1 PACKAGE_PROFILE=$PROFILE PACKAGE_FEATURES=$FEATURES \
    "$HERE/../build/package.sh" linux-x86_64 "$bin" "$OUT" --dev)
if [[ -n $dirty ]]; then
    mv "$zip" "${zip%.zip}.dirty.zip" && zip=${zip%.zip}.dirty.zip
    echo "note: built with uncommitted changes (code and assets from the working tree)" >&2
fi
echo "$zip"
