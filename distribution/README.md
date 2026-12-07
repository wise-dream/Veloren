# Wise Dream — сборка, релизы и сайт

Как устроено распространение нашего форка Veloren (рабочее название — Wise Dream): от тега в
git до архива, который игрок скачивает с сайта. Всё, что здесь описано, лежит в репозитории:

| Путь | Что это |
|---|---|
| `.github/workflows/client-release.yml` | CI: сборка, проверки, упаковка, GitHub-релиз |
| `distribution/release.env` | общие настройки: префикс тегов, профиль cargo, фичи, обязательные платформы |
| `distribution/CHANGELOG.md` | список изменений форка; для стабильной версии раздел обязателен |
| `distribution/build/` | `version.sh`, `check-binary.sh`, `package.sh`, `mkzip.py`, `release_json.py` |
| `distribution/server/` | `vdist.py` (публикация на сервере), nginx, systemd, `install.sh` |
| `distribution/site/` | сайт: шаблон, рендер, стили, шрифты, картинки |

## Архитектура

```
 git tag wd-v0.2.0 ──push──▶ GitHub Actions (client-release.yml)
                              ├─ Validate tag   формат тега; стабильный — только с master и с записью в CHANGELOG
                              ├─ Build linux-x86_64   (ubuntu-22.04)   ┐ cargo build --profile release-thinlto
                              ├─ Build windows-x86_64 (windows-2022)   ┘ + запуск бинарника, проверка версии
                              ├─ Package and verify   зависимости бинарников, zip, CRC, release.json, SHA256SUMS
                              └─ Publish   черновик релиза → проверка загрузок → публикация
                                              │
 игровой сервер 95.216.13.167                  ▼  (опрос раз в 2 минуты, без входящих доступов)
   vdist-sync.timer ─ vdist sync: скачивает файлы релиза в staging/, сверяет размер и SHA-256 с
   │                  release.json и SHA256SUMS, проверяет CRC всех файлов архива и BUILD_INFO,
   │                  сверяет коммит тега, одним rename переносит в public/downloads/<версия>/
   │                  стабильный релиз → state/server_target = его коммит
   ├─ veloren-cd.service (deploy.sh, TRACK=release): собирает сервер из того же коммита,
   │                  перезапускает его; при неудаче откатывает userdata и образ
   ├─ vdist sync видит, что сервер работает на коммите релиза → релиз «live» → сайт обновлён
   ├─ vdist-status.timer ─ раз в минуту probe.py (настоящий протокол игры) → public/status.json
   └─ nginx: https://95-216-13-167.sslip.io/  →  /opt/veloren/dist/public
```

Почему так:

- **Сборка в GitHub Actions**, а не на сервере: нативный Windows (MSVC) без кросс-компиляции,
  чистые воспроизводимые окружения, ноль нагрузки на игровой сервер и другие проекты на машине.
  Репозиторий публичный, поэтому минуты CI бесплатны. Сборка занимает около 15 минут (Linux)
  и 40–70 минут (Windows).
- **Раздача с нашего сервера**, а не ссылками на GitHub: кто может подключиться к игровому серверу,
  тот достучится и до сайта на том же IP; нет зависимости от доступности GitHub у игроков; nginx
  отдаёт большие файлы через sendfile и поддерживает докачку (Range). GitHub-релизы остаются
  промежуточным хранилищем и внешним архивом всех версий.
- **Сервер забирает релизы сам** (pull, как и `veloren-cd`): в GitHub не хранится ни одного ключа
  от сервера, а сервер не принимает входящих загрузок.
- **Клиент и сервер из одного коммита.** Клиент сравнивает git-хеш и время коммита с сервером
  (`client/src/lib.rs`), сетевой протокол — `VELOREN_NETWORK_VERSION`. Поэтому сервер теперь
  разворачивается из коммита последнего стабильного релиза, а не из каждого пуша в `master`
  (`TRACK=release` в `/opt/veloren/scripts/deploy.sh`; старое поведение — `TRACK=branch`).
- **Свой лаунчер не нужен.** Официальный Airshipper скачивает только официальные сборки (адреса
  серверов в нём зашиты), так что перезаписать нашу сборку он не может. Наш архив — обычная папка
  с игрой: распаковал и играешь.

### Версии и каналы

- Тег `wd-vMAJOR.MINOR.PATCH` — **стабильная** версия (`wd-v0.1.0`). Префикс `wd-` отделяет наши
  версии от тегов Veloren (`v0.17.0`), которые могут прийти при слиянии с upstream.
- Тег с суффиксом — **экспериментальная** (`wd-v0.2.0-rc.1`, `wd-v0.2.0-test.3`). Она публикуется
  на сайте отдельным блоком и не трогает игровой сервер.
- В игре версия видна в главном меню: `Veloren wd-v0.1.0 [дата коммита]`. Строка задаётся при сборке
  переменной `VELOREN_GIT_VERSION=<тег>/<8 символов хеша>/<время коммита>`
  (`distribution/build/version.sh`), хеш и время — от коммита, поэтому сервер, собранный из того же
  коммита без тега, считается той же версией.
- В каждом архиве есть `BUILD_INFO.json`: версия, канал, платформа, полный хеш коммита, время
  коммита и сборки, rustc, профиль и фичи cargo, ссылка на исходники и на прогон CI.

### Что в архиве

`veloren-wd-<версия>-<платформа>.zip`, файлы в корне архива (как у официальных сборок):
`veloren-voxygen[.exe]`, `assets/` (выгружаются `git archive` из коммита релиза — посторонние файлы
попасть не могут), `BUILD_INFO.json`, `README.txt` (запуск и подключение), `LICENSE`.

Сборка отличается от официальной так:

- профиль `release-thinlto` (как `release`, но thin LTO — укладывается в CI);
- фичи `default-publish` без `discord` (Rich Presence работает от имени официального приложения
  Veloren) и с `shaderc-from-source`;
- `VELOREN_USERDATA_STRATEGY=executable`: настройки и миры в `userdata/` рядом с игрой, без
  пересечения с официальной установкой;
- Windows: статический CRT (`+crt-static`) — Visual C++ Redistributable не нужен; exe собран как
  GUI-приложение (как `#![windows_subsystem = "windows"]`), без консольного окна рядом с игрой —
  официальные сборки прячут его через лаунчер, а у нас лаунчера нет. Логи — в `userdata/voxygen/logs`,
  фатальные ошибки игра показывает диалогом;
- в меню «Мультиплеер» по умолчанию наш сервер, его сервер авторизации — доверенный
  (`voxygen/src/settings/networking.rs`).

### Проверки, которые не дают выпустить сломанный релиз

| Этап | Проверка |
|---|---|
| Validate tag | формат тега; стабильный тег — только на коммите из `master` и с разделом в `distribution/CHANGELOG.md` |
| Build | `cargo build --locked`; бинарник запускается (`list-wgpu-backends`); в нём зашита ожидаемая строка версии |
| Package | `check-binary.sh`: Linux — только системные библиотеки (libc, libasound, libudev и т. п.) и glibc ≤ 2.35; Windows — 64-битный GUI-exe без зависимостей от VCRUNTIME/MSVCP/MinGW; zip проходит `unzip -t`, число файлов совпадает; `BUILD_INFO.json` совпадает с релизом; есть все обязательные платформы; `sha256sum -c` |
| Publish | релиз создаётся черновиком; имена и размеры загруженных файлов сверяются с локальными; только потом он публикуется. Повторный запуск удаляет недоделанный черновик; уже опубликованный релиз не перезаписывается |
| Сервер (`vdist`) | только опубликованные релизы; release.json валиден и содержит все обязательные платформы; размер и SHA-256 каждого файла совпадают с release.json и SHA256SUMS; CRC каждого файла внутри zip; BUILD_INFO совпадает; тег указывает на коммит из release.json; файлы появляются на сайте одним `rename` |

## Как собрать клиент локально

Нужны Rust (версия из `rust-toolchain` ставится сама через rustup), cmake, ninja, python3 и
компилятор C/C++; на Linux ещё `libasound2-dev`, `libudev-dev`, `mold`.

```bash
eval "$(distribution/build/version.sh --dev)"        # или: version.sh wd-v0.1.0 для тега
source distribution/release.env
VELOREN_GIT_VERSION=$veloren_git_version VELOREN_USERDATA_STRATEGY=executable \
  cargo build --locked --profile "$CARGO_PROFILE" -p veloren-voxygen \
    --no-default-features --features "$CLIENT_FEATURES"
# архив как в релизе (для --dev берётся HEAD):
distribution/build/package.sh linux-x86_64 target/$CARGO_PROFILE/veloren-voxygen out --dev
```

Windows собирается в «x64 Native Tools Command Prompt» (MSVC) так же, как в CI:

```bash
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo rustc --locked --profile "$CARGO_PROFILE" -p veloren-voxygen --bin veloren-voxygen \
    --no-default-features --features "$CLIENT_FEATURES" \
    -- -C link-arg=/SUBSYSTEM:WINDOWS -C link-arg=/ENTRY:mainCRTStartup
```

Проверить бинарник:
`distribution/build/check-binary.sh <платформа> <файл> "$veloren_git_version"`.

Сборку без публикации можно запустить и в CI: Actions → Client release → Run workflow, тег,
`publish` выключен. Готовые архивы будут в артефакте `release-<тег>`.

## Как выпустить новую версию

1. Изменения в `master`. В `distribution/CHANGELOG.md` раздел `## 0.2.0 — <дата>`: что изменилось
   для игрока.
2. Тег и пуш:
   ```bash
   git checkout master && git pull
   git tag -a wd-v0.2.0 -m "Wise Dream 0.2.0"
   git push origin wd-v0.2.0
   ```
   Экспериментальная сборка — то же с тегом `wd-v0.2.0-rc.1`.
3. Дальше всё само: CI ~1 час → GitHub-релиз → в течение 2 минут сервер скачивает и проверяет
   файлы → разворачивает игровой сервер из того же коммита (сборка ~15–30 минут, игроки получают
   отсчёт перед перезапуском) → как только сервер поднялся на новом коммите, сайт показывает новую
   версию. Экспериментальная версия появляется на сайте сразу после проверки файлов.
4. Следить: `gh run watch` (CI), `journalctl -u vdist-sync -f`, `journalctl -u veloren-cd -f`,
   `vdist list`.

Если CI упал — релиза нет, сервер и сайт не тронуты. Исправьте, удалите тег
(`git push --delete origin wd-v0.2.0 && git tag -d wd-v0.2.0`) и поставьте заново, либо выпустите
`wd-v0.2.1`. Если не собрался или не поднялся игровой сервер — релиз получает статус
`server_failed`, на сайте остаётся предыдущая версия, сервер работает на прежней; после исправления
`vdist retry 0.2.0` или новый релиз.

## Как обновить игровой сервер

Сервер обновляется вместе со стабильным релизом (см. выше) — так версия на сервере всегда совпадает
с версией клиента на сайте. Вручную:

```bash
journalctl -u veloren-cd -f                          # ход развёртывания
/opt/veloren/scripts/deploy.sh --force               # пересобрать/перезапустить текущую целевую версию
cat /opt/veloren/dist/state/server_target            # какой коммит сервер должен запускать
```

Обновить сервер без нового клиента (например, срочно поменять только серверный код) нельзя без
расхождения версий: клиент сравнивает хеш коммита. Правильный путь — выпустить релиз (клиент
соберётся автоматически). Временно вернуть старое поведение «каждый пуш в master» —
`Environment=TRACK=branch` в `veloren-cd.service` (тогда клиенты на сайте будут отставать от
сервера до следующего релиза).

Настройки, авторизация, админы, бэкапы userdata — `/opt/veloren/README.md`.

## Как откатить релиз

```bash
vdist list                         # что опубликовано и в каком состоянии
vdist withdraw 0.2.0 --reason "вылетает на старте"
```

`withdraw` (он же `rollback`) убирает версию с сайта и из манифеста; актуальной становится
предыдущая. Для стабильной версии сервер возвращается на коммит предыдущего релиза: если его образ
ещё есть (хранятся 3 последних), это просто перезапуск, без сборки. Файлы отозванной версии
остаются на диске; вернуть — `vdist restore 0.2.0`. Удалённую очисткой версию можно скачать
с GitHub заново: `vdist import wd-v0.2.0`.

Хранится 5 последних стабильных и 3 экспериментальных версии (`KEEP` в `vdist.py`); текущая не
удаляется никогда. Все версии остаются в GitHub-релизах.

## Как управлять сайтом

- Шаблон: `distribution/site/index.html` (тексты, разделы), рендер блоков с версиями —
  `distribution/site/render.py`, стили — `static/css/site.css`, адреса и название —
  `distribution/site/site.json`. Картинки и шрифты пересобираются
  `python3 distribution/site/tools/build-images.py` из ресурсов игры.
- Выкатить изменения сайта или инструментов: на сервере
  `cd /root/Git/veloren && git pull && sudo distribution/server/install.sh`.
  Установщик проверяет конфиг nginx (`nginx -t`) и при ошибке выключает только наш сайт.
- Сайт перерисовывается сам после каждого импорта/отката и при смене статуса сервера;
  вручную — `vdist render`.
- Что отдаётся: `/` (без кеша, с ETag), `/static/*` (имена с хешем, кеш на год), `/downloads/<версия>/*`
  (неизменяемые, кеш на год, докачка), `/manifest.json` и `/status.json` (без кеша, CORS),
  `/update/*` (API для будущего автообновления). Всё остальное — 404, включая служебные
  dot-файлы; `state/` и `staging/` вне корня сайта.
- Логи: `/var/log/nginx/veloren-dist.{access,error}.log`.

### Домен

Сейчас сайт работает на `https://95-216-13-167.sslip.io/` — это имя уже было с сертификатом Let's
Encrypt (его использует сервер авторизации), DNS не нужен. Для постоянного адреса предлагается
`game.wise-dream.site`. DNS-зона wise-dream.site в Namecheap (dns1/dns2.registrar-servers.com),
доступа к ней у сервера нет, поэтому нужно вручную:

1. Namecheap → Domain List → wise-dream.site → Advanced DNS → Add New Record:
   `A Record`, Host `game`, Value `95.216.13.167`, TTL Automatic.
2. Когда `dig +short game.wise-dream.site` вернёт `95.216.13.167`, на сервере:
   ```bash
   certbot certonly --nginx -d game.wise-dream.site
   sudo distribution/server/install.sh            # добавит HTTPS-блок для нового домена
   ```
3. Сделать его основным: `"base_url": "https://game.wise-dream.site"` в
   `distribution/site/site.json`, закоммитить, `install.sh`. Старый адрес продолжит работать.

## Файлы на сервере

```
/opt/veloren/dist/
  bin/vdist                 инструмент (vdist.py), также /usr/local/bin/vdist
  release.env, site/        копии из репозитория (install.sh)
  public/                   корень сайта
    index.html manifest.json status.json robots.txt
    static/                 css/js/шрифты/картинки с хешем в имени
    downloads/<версия>/     *.zip, SHA256SUMS, release.json
    update/                 статическая копия API сервера Airshipper
  state/releases.json       все релизы и их история (не публикуется)
  state/server_target       коммит, который должен запускать игровой сервер
  staging/                  незавершённые загрузки
```

`manifest.json` — машиночитаемый список: каналы (`stable`, `experimental`) с последней версией и
все опубликованные версии с файлами (платформа, имя, размер, размер после распаковки, SHA-256,
ссылка), коммитом, датой, описанием и ссылкой на исходники.

## Автообновление клиента в будущем

Готово уже сейчас: неизменяемые zip-архивы с CRC в центральном каталоге, докачка по Range,
`manifest.json` и статическая копия API сервера Airshipper (официального лаунчера):

```
/update/version/{os}/{arch}/{channel}   → текст: тег последней версии (wd-v0.1.0)
/update/latest/{os}/{arch}/{channel}    → zip последней версии
/update/channels/{os}/{arch}            → ["stable", "experimental"]
/update/api/version, /update/announcement
```
(`os` = `windows`/`linux`, `arch` = `x86_64` — как `std::env::consts` в Rust.)

Airshipper умеет обновлять игру по частям: читает центральный каталог zip через Range-запросы,
сравнивает CRC32 с локальными файлами и докачивает только изменённые (крейт `remozipsy`). Наш формат
архивов совместим с этим. Самый дешёвый путь к автообновлению:

1. Форк Airshipper (GPL-3.0): в `client/src/profiles.rs` → `Server::url()` вернуть
   `https://<наш домен>/update`, поменять название/иконку, выключить самообновление с GitLab
   Veloren (или направить его на наши релизы лаунчера).
2. Добавить сборку лаунчера в `client-release.yml` (или отдельный workflow) и раздавать его на сайте
   вместо zip — сам лаунчер меняется редко.
3. Игровая папка лаунчера — его профиль; `userdata/` он сохраняет при обновлении (`KEEP_PATHS`).

Альтернатива без лаунчера — проверка обновлений в самом клиенте: при старте читать
`/manifest.json` и показывать в главном меню «Доступна версия X — скачать». Это небольшое изменение
в `voxygen`, но установку всё равно делает игрок.

Подпись: сейчас архивы проверяются по SHA-256 с того же сайта. Для автообновления стоит добавить
подпись `release.json` (например minisign/ed25519: закрытый ключ — секрет CI, открытый — в лаунчере),
чтобы взлом сайта не давал подменить обновление.

## Лицензии

Veloren — GPL-3.0. При распространении сборок:

- в каждом архиве `LICENSE` и `README.txt` со ссылкой на исходный код именно этого коммита
  (GPL-3.0 §6(d): исходники доступны по ссылке рядом с бинарником; GitHub-теги и релизы хранятся
  бессрочно — удалять теги опубликованных версий нельзя);
- изменённая версия помечена как изменённая (§5a): README в архиве, сайт, `distribution/CHANGELOG.md`;
- название проекта и сайт не выдают себя за официальный Veloren; логотип Veloren не используется;
- ресурсы игры (модели, звуки, шрифты) распространяются вместе с игрой как есть; авторы и лицензии
  отдельных ресурсов — `assets/credits.ron` (виден в игре в разделе «Авторы»);
- на сайте: скриншоты — из ресурсов игры (GPL-3.0); шрифты HaxrCorp 4089 Cyrillic AltGr
  (CC BY-SA 3.0, шрифт интерфейса игры) и Alegreya (SIL OFL 1.1), тексты лицензий отдаются с сайта.
- Discord SDK не включается в сборку (фича `discord` выключена).
