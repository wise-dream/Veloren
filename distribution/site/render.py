"""Renders index.html from the template and the release manifest. Called by vdist (render_page).

Template syntax: {{key}} inserts an HTML-escaped value, {{{key}}} inserts trusted HTML built here,
{{static:path}} inserts the content-hashed URL of a file from static/.
"""
import html
import re

PLATFORMS = {
    "windows-x86_64": {"title": "Windows", "detail": "Windows 10 и 11, 64-бит",
                       "run": "veloren-voxygen.exe"},
    "linux-x86_64": {"title": "Linux", "detail": "x86-64, glibc 2.35 и новее: Ubuntu 22.04, Debian 12, Fedora 36 и новее",
                     "run": "./veloren-voxygen"},
}
ORDER = ["windows-x86_64", "linux-x86_64"]


def e(value):
    return html.escape(str(value), quote=True)


def plural(n, one, few, many):
    n = abs(n) % 100
    if 11 <= n <= 19:
        return many
    n %= 10
    return one if n == 1 else few if 2 <= n <= 4 else many


def _files(release):
    files = {f["platform"]: f for f in release["files"]}
    return [files[p] for p in ORDER if p in files] + [f for p, f in files.items() if p not in ORDER]


def hero_download(stable, h):
    if not stable:
        return ('<p class="hero-meta">Первая версия ещё собирается. Загляните чуть позже: '
                'ссылка на скачивание появится здесь.</p>')
    files = {f["platform"]: f for f in stable["files"]}
    win, lin = files.get("windows-x86_64"), files.get("linux-x86_64")
    primary = win or lin
    other = lin if primary is win else win
    p = PLATFORMS[primary["platform"]]
    out = [f'<div class="cta" data-cta>'
           f'<a class="button button-big" href="{e(primary["url"])}" download data-primary '
           f'data-linux-href="{e(lin["url"]) if lin else ""}" data-linux-size="{e(h["human_size"](lin["size"])) if lin else ""}">'
           f'<span class="button-label" data-primary-label>Скачать для {p["title"]}</span></a>']
    out.append(f'<p class="hero-meta">Версия {e(stable["version"])} от {e(h["ru_date"](stable["release_time"]))}, '
               f'архив <span data-primary-size>{e(h["human_size"](primary["size"]))}</span>.')
    if other:
        q = PLATFORMS[other["platform"]]
        out.append(f' <a href="{e(other["url"])}" download data-secondary data-windows-href="{e(win["url"]) if win else ""}">'
                   f'<span data-secondary-label>Версия для {q["title"]}</span></a>,')
    out.append(' <a href="#download">все файлы и контрольные суммы</a>.</p></div>')
    return "".join(out)


def status_parts(status, stable):
    """(state, headline, details) for the server status block."""
    if not status:
        return "unknown", "Статус сервера проверяется", "Проверка идёт раз в минуту."
    if not status.get("online"):
        return "offline", "Сервер недоступен", "Игровой сервер не ответил на последнюю проверку. Обычно это перезапуск или обновление: попробуйте через несколько минут."
    version_note = ""
    if stable and status.get("git_hash"):
        if stable["commit"].startswith(status["git_hash"]):
            version_note = f"На сервере версия {stable['version']}: она совпадает с актуальной сборкой."
        else:
            version_note = (f"Сервер обновлён до коммита {status['git_hash']}, а последняя сборка — {stable['version']}. "
                            "Новая сборка игры обычно появляется в течение часа.")
    if status.get("auth_online") is False:
        return "degraded", "Сервер в сети, вход временно не работает", "Сервер авторизации не ответил на последнюю проверку. " + version_note
    return "online", "Сервер в сети", version_note


def status_block(status, stable, site):
    state, headline, details = status_parts(status, stable)
    checked = status.get("checked_at", "") if status else ""
    return (f'<div class="status" data-status data-state="{state}" data-checked="{e(checked)}">'
            f'<p class="status-head"><span class="status-dot" aria-hidden="true"></span>'
            f'<span data-status-head>{e(headline)}</span></p>'
            f'<p class="status-details" data-status-details>{e(details)}</p>'
            f'<dl class="status-facts">'
            f'<div><dt>Адрес</dt><dd><span class="pixel">{e(site["server_address"])}</span></dd></div>'
            f'<div><dt>Вход</dt><dd>своё имя и пароль: учётная запись создаётся в игре, «Новый игрок»</dd></div>'
            f'<div><dt>Проверено</dt><dd data-status-checked>{e(checked[11:16] + " UTC") if checked else "—"}</dd></div>'
            f'</dl></div>')


def sha_line(f):
    return (f'<div class="sha"><span class="sha-label">SHA-256</span>'
            f'<code class="sha-value" title="{e(f["sha256"])}">{e(f["sha256"])}</code>'
            f'<button type="button" class="copy" data-copy="{e(f["sha256"])}">Копировать</button></div>')


def download_rows(release, h):
    rows = []
    for f in _files(release):
        p = PLATFORMS.get(f["platform"], {"title": f["platform"], "detail": ""})
        rows.append(
            f'<li class="file" id="file-{e(f["platform"])}">'
            f'<div class="file-main"><h3 class="file-os">{e(p["title"])}</h3>'
            f'<p class="file-detail">{e(p["detail"])}</p></div>'
            f'<p class="file-size">{e(h["human_size"](f["size"]))}</p>'
            f'<a class="button" href="{e(f["url"])}" download>Скачать .zip</a>'
            f'{sha_line(f)}</li>')
    rows.append('<li class="file file-none"><div class="file-main"><h3 class="file-os">macOS</h3>'
                '<p class="file-detail">Сборки для macOS пока нет.</p></div></li>')
    return "\n".join(rows)


def experimental_block(exp_rel):
    links = ", ".join(f'<a href="{e(f["url"])}" download>{e(PLATFORMS.get(f["platform"], {"title": f["platform"]})["title"])}</a>'
                      for f in _files(exp_rel))
    return (f'<div class="experimental"><h3>Экспериментальная сборка {e(exp_rel["version"])}</h3>'
            f'<p>Для проверки нового до выхода стабильной версии. Её версия может не совпадать с сервером: '
            f'для обычной игры берите стабильную. Скачать: {links}; '
            f'<a href="{e(exp_rel["checksums_url"])}">SHA256SUMS</a>.</p></div>')


def downloads_block(manifest, stable, h):
    exp = (manifest["channels"].get("experimental") or {}).get("latest")
    exp_rel = next((r for r in manifest["releases"] if r["version"] == exp), None)
    if not stable:
        out = '<p class="lead">Стабильная сборка пока не опубликована.</p>'
        return out + ("\n" + experimental_block(exp_rel) if exp_rel else "")
    out = [f'<p class="download-version">Версия <strong>{e(stable["version"])}</strong> от {e(h["ru_date"](stable["release_time"]))}, '
           f'собрана из коммита <a href="{e(stable["source"])}">{e(stable["commit"][:7])}</a>.</p>',
           f'<ul class="files">{download_rows(stable, h)}</ul>',
           f'<p class="download-note">Архив содержит игру целиком: устанавливать Rust, драйверы разработчика '
           f'или что-то ещё не нужно. Проверить файл: <a href="{e(stable["checksums_url"])}">SHA256SUMS</a>, '
           f'все версии — в <a href="/manifest.json">manifest.json</a>.</p>']
    if exp_rel and exp_rel["release_time"] > stable["release_time"]:
        out.append(experimental_block(exp_rel))
    older = [r for r in manifest["releases"] if r["channel"] == "stable" and r["version"] != stable["version"]]
    if older:
        items = []
        for r in older:
            links = ", ".join(f'<a href="{e(f["url"])}" download>{e(PLATFORMS.get(f["platform"], {"title": f["platform"]})["title"])}</a>'
                              for f in _files(r))
            items.append(f'<li><strong>{e(r["version"])}</strong> от {e(h["ru_date"](r["release_time"]))}: {links}</li>')
        out.append(f'<details class="older"><summary>Предыдущие версии ({len(older)})</summary>'
                   f'<p>Для игры на нашем сервере нужна актуальная версия: со старой игра предупредит о несовпадении версий, а после крупных обновлений не подключится.</p>'
                   f'<ul>{"".join(items)}</ul></details>')
    return "\n".join(out)


def changes_block(manifest, h):
    # Pre-releases older than the current stable version (0.1.0-rc.3 once 0.1.0 is out) are
    # superseded by it: they stay in manifest.json and on GitHub but are not listed as changes.
    stable_v = (manifest["channels"].get("stable") or {}).get("latest")
    rels, after_stable = [], False
    for r in manifest["releases"]:                  # newest first (semver precedence)
        if r["version"] == stable_v:
            after_stable = True
        elif after_stable and r["channel"] != "stable":
            continue
        rels.append(r)
    rels = rels[:4]
    if not rels:
        return "<p>Изменений пока нет.</p>"
    out = []
    for r in rels:
        tag = ' <span class="tag">экспериментальная</span>' if r["channel"] != "stable" else ""
        out.append(f'<article class="change"><h3><span class="pixel">{e(r["version"])}</span>{tag}</h3>'
                   f'<p class="change-date">{e(h["ru_date"](r["release_time"]))}</p>'
                   f'<div class="change-notes">{h["md_to_html"](r["notes"] or "Описание изменений к этой сборке не добавлено.")}</div></article>')
    return "\n".join(out)


def unpacked_note(stable, h):
    sizes = [f.get("unpacked_size") for f in (stable or {}).get("files", []) if f.get("unpacked_size")]
    if not sizes:
        return "около 1 ГБ"
    gb = max(sizes) / (1 << 30)
    return f"{gb:.1f} ГБ после распаковки".replace(".", ",")


def render_page(template, manifest, status, static, site, helpers):
    stable_v = manifest["channels"]["stable"]["latest"]
    stable = next((r for r in manifest["releases"] if r["version"] == stable_v), None)
    values = {
        "project": site.get("project_name", manifest["project"]),
        "base_url": site.get("base_url", ""),
        "server_address": site["server_address"],
        "auth_server": site["auth_server"],
        "source_repo": site["source_repo"],
        "fork_commit": site["upstream_fork_point"]["commit"][:7],
        "fork_date": helpers["ru_date"](site["upstream_fork_point"]["date"]),
        "version": stable["version"] if stable else "—",
        "disk_space": unpacked_note(stable, helpers),
        "source_link": stable["source"] if stable else site["source_repo"],
    }
    raw = {
        "hero_download": hero_download(stable, helpers),
        "status_block": status_block(status, stable, site),
        "downloads_block": downloads_block(manifest, stable, helpers),
        "changes_block": changes_block(manifest, helpers),
    }

    def sub_raw(m):
        return raw[m.group(1)]

    def sub_static(m):
        return static[m.group(1)]

    def sub_value(m):
        return e(values[m.group(1)])

    page = re.sub(r"\{\{\{([a-z_]+)\}\}\}", sub_raw, template)
    page = re.sub(r"\{\{static:([^}]+)\}\}", sub_static, page)
    page = re.sub(r"\{\{([a-z_]+)\}\}", sub_value, page)
    return page
