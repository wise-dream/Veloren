#!/usr/bin/env bash
# Prints the release metadata of a tag as KEY=value lines (for $GITHUB_OUTPUT or `eval`).
#
#   distribution/build/version.sh wd-v0.1.0          # tag must exist in the local repository
#   distribution/build/version.sh --dev              # untagged local build of HEAD
#
# VELOREN_GIT_VERSION is what common/build.rs would compute ("<tag>/<hash8>/<commit time>"),
# except that the tag part carries our own tag: the client shows "Veloren wd-v0.1.0 [date]".
# The hash and timestamp are the commit's, so a server built from the same commit (without the
# variable) reports the same GIT_HASH/GIT_TIMESTAMP and the client sees no version mismatch.
set -euo pipefail

ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
# shellcheck source=../release.env
source "$ROOT/distribution/release.env"

die() { echo "version.sh: $*" >&2; exit 1; }

if [[ ${1:-} == --dev ]]; then
    COMMIT=$(git -C "$ROOT" rev-parse HEAD)
    TS=$(git -C "$ROOT" log -1 --format=%ct "$COMMIT")
    HASH8=${COMMIT:0:8}
    VERSION="0.0.0-dev.$HASH8"
    TAG=""
    CHANNEL=dev
else
    TAG=${1:?usage: version.sh <tag>|--dev}
    re="^${TAG_PREFIX}(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z][0-9A-Za-z.-]*)?$"
    [[ $TAG =~ $re ]] || die "tag '$TAG' does not match ${TAG_PREFIX}MAJOR.MINOR.PATCH[-SUFFIX]"
    VERSION=${TAG#"$TAG_PREFIX"}
    if [[ -n ${BASH_REMATCH[4]} ]]; then CHANNEL=experimental; else CHANNEL=stable; fi
    COMMIT=$(git -C "$ROOT" rev-parse --verify --quiet "refs/tags/$TAG^{commit}") \
        || die "tag $TAG not found in $ROOT"
    TS=$(git -C "$ROOT" log -1 --format=%ct "$COMMIT")
    HASH8=${COMMIT:0:8}
fi

cat <<EOF
tag=$TAG
version=$VERSION
channel=$CHANNEL
commit=$COMMIT
commit_short=${COMMIT:0:12}
commit_time=$TS
veloren_git_version=${TAG}/${HASH8}/${TS}
archive_prefix=$ARCHIVE_PREFIX
cargo_profile=$CARGO_PROFILE
client_features=$CLIENT_FEATURES
EOF
