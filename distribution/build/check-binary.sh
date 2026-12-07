#!/usr/bin/env bash
# Static checks of a built client binary (runs on Linux, for both platforms; needs binutils).
#
#   check-binary.sh linux-x86_64   path/to/veloren-voxygen      <veloren_git_version>
#   check-binary.sh windows-x86_64 path/to/veloren-voxygen.exe  <veloren_git_version>
#
# Fails when:
#  - the version string we passed to the build is not embedded in the binary;
#  - the binary needs a library a player's machine may not have (Windows: MSVC/MinGW runtime
#    DLLs; Linux: anything outside the base system or a glibc newer than MAX_GLIBC).
set -euo pipefail

PLATFORM=${1:?platform}
BIN=${2:?binary}
GIT_VERSION=${3:?veloren_git_version}
MAX_GLIBC=${MAX_GLIBC:-2.35}   # Ubuntu 22.04 / Debian 12 / Fedora 36 and newer

fail() { echo "check-binary: FAIL: $*" >&2; exit 1; }
ok() { echo "check-binary: ok: $*"; }

[[ -s $BIN ]] || fail "$BIN is missing or empty"
size=$(stat -c %s "$BIN")
ok "$BIN ($size bytes)"

# The string is a literal in the binary (env! in common/src/util/mod.rs).
grep -qaF -- "$GIT_VERSION" "$BIN" || fail "version string '$GIT_VERSION' not found in the binary"
ok "embedded version $GIT_VERSION"

case $PLATFORM in
linux-*)
    file -b "$BIN" | grep -q 'ELF 64-bit LSB pie executable, x86-64' \
        || file -b "$BIN" | grep -q 'ELF 64-bit LSB .*x86-64' || fail "not an x86-64 ELF: $(file -b "$BIN")"
    mapfile -t needed < <(objdump -p "$BIN" | awk '/NEEDED/ {print $2}' | sort)
    echo "check-binary: NEEDED: ${needed[*]}"
    allowed='^(libc\.so\.6|libm\.so\.6|libdl\.so\.2|libpthread\.so\.0|librt\.so\.1|libgcc_s\.so\.1|libstdc\+\+\.so\.6|ld-linux-x86-64\.so\.2|libasound\.so\.2|libudev\.so\.1)$'
    for lib in "${needed[@]}"; do
        [[ $lib =~ $allowed ]] || fail "unexpected shared library dependency: $lib"
    done
    glibc=$(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
    [[ -n $glibc ]] || fail "could not read glibc symbol versions"
    [[ $(printf '%s\n%s\n' "$glibc" "$MAX_GLIBC" | sort -V | tail -1) == "$MAX_GLIBC" ]] \
        || fail "needs glibc $glibc > $MAX_GLIBC"
    ok "dynamic dependencies, glibc >= $glibc"
    ;;
windows-*)
    file -b "$BIN" | grep -q 'PE32+ executable (GUI) x86-64' || fail "not a 64-bit Windows GUI executable: $(file -b "$BIN")"
    mapfile -t dlls < <(objdump -p "$BIN" | awk '/DLL Name:/ {print $3}' | sort -fu)
    echo "check-binary: imports: ${dlls[*]}"
    for dll in "${dlls[@]}"; do
        # Runtimes that are not part of Windows: the game must not depend on them being installed.
        # (api-ms-win-crt-* is the Universal CRT, a component of Windows 10+, so it is allowed.)
        if [[ ${dll,,} =~ ^(vcruntime|msvcp|concrt|vccorlib|ucrtbased|libgcc|libstdc|libwinpthread) ]]; then
            fail "depends on a C/C++ runtime DLL that a clean Windows may lack: $dll"
        fi
    done
    ok "no external C/C++ runtime DLLs"
    ;;
*) fail "unknown platform $PLATFORM" ;;
esac
