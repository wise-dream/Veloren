#!/usr/bin/env bash
# Builds the distributable archive of one platform from an already compiled client binary.
#
#   package.sh <platform> <binary> <out-dir> <tag|--dev> [rustc-version-file] [third-party-licenses]
#
# Archive layout (files at the zip root, like upstream's builds, so the zip can later be served
# to an Airshipper-style updater as is):
#   veloren-voxygen[.exe]   the game
#   assets/                 game assets, exported with `git archive` from the release commit
#   BUILD_INFO.json         version, commit, build details
#   README.txt              how to run it and connect
#   LICENSE                 GPL-3.0
#   THIRD-PARTY-LICENSES.txt  licenses of the libraries compiled into the binary
#                           (third_party_licenses.py; required for tagged releases)
# Entries are sorted and carry the commit time; only BUILD_INFO.json's build_time differs between
# two packagings of the same binary.
set -euo pipefail

PLATFORM=${1:?platform (linux-x86_64|windows-x86_64)}
BIN=${2:?binary}
OUT=${3:?out dir}
TAG=${4:?tag or --dev}
RUSTC_FILE=${5:-}
TPL_FILE=${6:-}

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(git -C "$HERE" rev-parse --show-toplevel)
# shellcheck source=../release.env
source "$ROOT/distribution/release.env"
eval "$("$HERE/version.sh" "$TAG")"   # tag version channel commit commit_time veloren_git_version ...
# Dev builds record the profile and features they were really built with (build-client.sh,
# client-dev.yml); a release always uses the ones from release.env.
if [[ $TAG == --dev ]]; then
    cargo_profile=${PACKAGE_PROFILE:-$cargo_profile}
    client_features=${PACKAGE_FEATURES:-$client_features}
fi

case $PLATFORM in
    linux-x86_64) exe=veloren-voxygen; os=linux; arch=x86_64 ;;
    windows-x86_64) exe=veloren-voxygen.exe; os=windows; arch=x86_64 ;;
    *) echo "unknown platform $PLATFORM" >&2; exit 1 ;;
esac

name="${archive_prefix}-${version}-${PLATFORM}"
zip_path="$(mkdir -p "$OUT" && cd "$OUT" && pwd)/${name}.zip"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stage="$work/root"
mkdir -p "$stage"

# Game files exactly as committed (no untracked or ignored files can slip in). Local dev builds
# (--dev with PACKAGE_WORKTREE=1) take the working tree instead: tracked and new, not ignored files.
if [[ $TAG == --dev && ${PACKAGE_WORKTREE:-} == 1 ]]; then
    (cd "$ROOT" && git ls-files -z --cached --others --exclude-standard -- assets LICENSE \
        | xargs -0 cp --parents -t "$stage")
else
    git -C "$ROOT" archive --format=tar "$commit" assets LICENSE | tar -x -C "$stage"
fi
install -m 0755 "$BIN" "$stage/$exe"
if [[ -n $TPL_FILE && -s $TPL_FILE ]]; then
    install -m 0644 "$TPL_FILE" "$stage/THIRD-PARTY-LICENSES.txt"
elif [[ $TAG != --dev ]]; then
    echo "package.sh: a release needs the third-party licenses file (6th argument)" >&2; exit 1
fi

rustc_version=$( [[ -n $RUSTC_FILE && -s $RUSTC_FILE ]] && head -1 "$RUSTC_FILE" || rustc -V 2>/dev/null || echo unknown )
commit_iso=$(date -u -d "@$commit_time" +%FT%TZ)
build_iso=$(date -u +%FT%TZ)
run_url=""
if [[ -n ${GITHUB_RUN_ID:-} ]]; then
    run_url="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}"
fi
source_ref=${tag:-$commit}

python3 - "$stage/BUILD_INFO.json" <<EOF
import json, sys
info = {
    "project": "$PROJECT_NAME",
    "based_on": "Veloren (https://veloren.net), GPL-3.0",
    "version": "$version",
    "tag": "$tag",
    "channel": "$channel",
    "platform": "$PLATFORM",
    "os": "$os",
    "arch": "$arch",
    "commit": "$commit",
    "commit_time": "$commit_iso",
    "veloren_git_version": "$veloren_git_version",
    "build_time": "$build_iso",
    "cargo_profile": "$cargo_profile",
    "features": "$client_features".split(","),
    "rustc": "$rustc_version",
    "source": "$SOURCE_REPO/tree/$source_ref",
    "ci_run": "$run_url" or None,
}
with open(sys.argv[1], "w") as f:
    json.dump(info, f, indent=2)
    f.write("\n")
EOF

if [[ $os == windows ]]; then
    run_text='Запуск: распакуйте архив в отдельную папку (например, C:\Games\Veldria) и запустите
veloren-voxygen.exe. При первом запуске Windows SmartScreen может показать предупреждение
«Система Windows защитила ваш компьютер»: сборка не подписана сертификатом. Нажмите
«Подробнее» → «Выполнить в любом случае».'
    run_text_en='Run: extract the archive into its own folder and start veloren-voxygen.exe. Windows SmartScreen
may warn about an unsigned app: "More info" -> "Run anyway".'
else
    run_text='Запуск: распакуйте архив в отдельную папку и запустите ./veloren-voxygen
(из файлового менеджера или терминала):
    mkdir -p ~/Games/veldria && unzip FILE.zip -d ~/Games/veldria
    cd ~/Games/veldria && ./veloren-voxygen
Нужны драйверы с поддержкой Vulkan (или OpenGL), libasound2 и libudev (есть в любом
настольном дистрибутиве).'
    run_text_en='Run: extract the archive into its own folder and start ./veloren-voxygen (needs Vulkan or OpenGL
drivers, libasound2 and libudev).'
fi
run_text=${run_text//FILE/$name}

# The login screen opens with the main world in stable builds and with the test world (the same
# name with the tag "Test") in the others (project.rs: default_preset). Login: own account per player
# (docs/design/ACCOUNTS.md); the main login server switches to accounts at the 0.1.1 release.
account_text='В первый раз выберите «Новый игрок», придумайте имя (3–32 символа: латиница, цифры,
_ и -) и пароль (не короче 8 знаков) и нажмите «Создать и играть». В следующий раз — «Вход».
Восстановить пароль нельзя: сохраните его. Учётная запись на veloren.net не нужна.'
account_text_en='The first time choose "New player", pick a name (3-32 characters: Latin letters, digits,
_ and -) and a password (8+ characters), then "Create and play"; later use "Log in". A lost
password cannot be recovered. Settings and saves live in ./userdata next to the game.'
if [[ $channel == stable ]]; then
    login_text="Вход: на экране входа уже выбран «Мир Veldria».
$account_text"
    login_text_en="Log in on the start screen: \"World of Veldria\" is selected.
$account_text_en"
else
    login_text="Вход: это тестовая сборка, на экране входа выбран тестовый мир (метка «Тест»):
его персонажи и сам мир могут быть сброшены. Основной мир — «Сменить ›» над формой.
$account_text"
    login_text_en="Log in on the start screen: this test build has the test world selected (tag
\"Test\"): its characters and the world itself may be reset. \"Change\" switches to the main world.
$account_text_en"
fi

cat >"$stage/README.txt" <<EOF
$PROJECT_NAME $version ($channel) — $PLATFORM
Неофициальная сборка Veloren, изменённая версия. Не связана с командой Veloren.
Unofficial, modified build of Veloren. Not affiliated with the Veloren project.

Коммит / commit: $commit ($commit_iso)
Исходный код / source code: $SOURCE_REPO/tree/$source_ref

$run_text

$login_text
Версия игры должна совпадать с версией сервера: обновления — на сайте $SITE_URL/

Настройки, логи и сохранения хранятся в папке userdata рядом с игрой. При обновлении
распакуйте новую версию в новую папку и скопируйте туда userdata из старой.
Если игра не запускается, обновите драйвер видеокарты; причина ошибки — в userdata/voxygen/logs.

$run_text_en
$login_text_en

Лицензия / license: GNU GPL v3 (LICENSE). Это изменённая версия Veloren (Veloren contributors,
https://veloren.net), не официальная сборка; изменения форка с датами перечислены в
distribution/CHANGELOG.md репозитория (ссылка на исходный код выше), версия собрана из коммита
от $commit_iso. Авторы и лицензии ресурсов игры: assets/credits.ron и раздел «Авторы» в игре.
Лицензии библиотек, вкомпилированных в программу: THIRD-PARTY-LICENSES.txt.
This is a modified version of Veloren, not an official build. Library licenses:
THIRD-PARTY-LICENSES.txt; asset credits: assets/credits.ron.
EOF

# Reproducible archive: fixed times, sorted entries, no extra attributes.
rm -f "$zip_path"
python3 -I "$HERE/mkzip.py" "$stage" "$zip_path" "$commit_time"

# Integrity: the archive tests clean and holds every staged file.
unzip -tq "$zip_path" >/dev/null
staged=$(cd "$stage" && find . -type f | wc -l)
zipped=$(unzip -Z1 "$zip_path" | grep -vc '/$')
[[ $staged -eq $zipped ]] || { echo "package.sh: $zipped files in zip, $staged staged" >&2; exit 1; }
unzip -Z1 "$zip_path" | grep -qx "$exe" || { echo "package.sh: $exe missing in zip" >&2; exit 1; }

echo "$zip_path"
