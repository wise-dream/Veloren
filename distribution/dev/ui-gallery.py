#!/usr/bin/env python3
"""Static gallery of interface screenshots for review (visual acceptance before a release).

    distribution/dev/ui-gallery.py MANIFEST.json OUTDIR

MANIFEST:
    {"title": "...", "intro": "...", "links": [{"href": "...", "text": "..."}],
     "facts": [["Версия", "0.1.1-rc.1"], ["Коммит", "b849444e"], ...],
     "sections": [{"id": "states", "title": "...", "note": "...",
                   "images": [{"src": "/path/shot.png", "caption": "..."}]}]}

Every image becomes a full-size JPEG and a thumbnail, so a gallery of 1440p screenshots stays
light. The page needs no scripts. "facts" (optional) is shown under the title: which build the
screenshots show.

File names carry a hash of the screenshot (`full/<name>.<hash>.jpg`): a new screenshot is a
new address, so no browser or proxy can show an old picture under a new page, whatever it has
cached. The page itself is served with `Cache-Control: no-cache` and is checked on every visit.
OUTDIR must be empty: publish by replacing /opt/veloren/dist/public/preview/<name>/ with it
(distribution/README.md, "Превью для приёмки").
"""
import hashlib
import html
import json
import pathlib
import re
import sys

from PIL import Image

THUMB_W = 720

CSS = """
:root { --sun:#f2c47e; --earth:#2a1f15; --raised:#3a2b1e; --soil:#1d150e; --bone:#f3e6ce;
  --dim:#c8b89c; --faint:#9a8c76; --line:#5a4632; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--soil); color: var(--bone);
  font: 17px/1.55 Georgia, 'Times New Roman', serif; }
header, section { max-width: 1680px; margin: 0 auto; padding: 32px 40px; }
header { padding-top: 48px; border-bottom: 2px solid var(--line); }
h1 { font-size: 40px; margin: 0 0 12px; font-weight: 700; }
h2 { font-size: 26px; margin: 0 0 6px; }
p { margin: 0 0 12px; max-width: 75ch; color: var(--dim); }
a { color: var(--sun); }
nav { display: flex; flex-wrap: wrap; gap: 8px 20px; margin-top: 16px; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(340px, 1fr)); gap: 20px;
  margin-top: 16px; }
figure { margin: 0; background: var(--earth); border: 2px solid var(--line); }
figure img { display: block; width: 100%; height: auto; }
figcaption { padding: 8px 12px 10px; font-size: 15px; color: var(--dim); }
figcaption small { display: block; color: var(--faint); font-size: 13px; }
figure a:focus-visible { outline: 3px solid var(--sun); outline-offset: 2px; }
dl.facts { display: grid; grid-template-columns: max-content 1fr; gap: 2px 16px; margin: 8px 0 12px;
  color: var(--dim); }
dl.facts dt { color: var(--faint); }
dl.facts dd { margin: 0; }
"""


def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-") or "img"


def main():
    manifest, out = json.load(open(sys.argv[1])), pathlib.Path(sys.argv[2])
    if out.exists() and any(out.iterdir()):
        sys.exit(f"{out} is not empty: old pictures would stay next to the new ones")
    (out / "full").mkdir(parents=True, exist_ok=True)
    (out / "thumb").mkdir(parents=True, exist_ok=True)
    esc = html.escape
    parts = [
        "<!DOCTYPE html><html lang='ru'><head><meta charset='utf-8'>",
        "<meta name='viewport' content='width=device-width, initial-scale=1'>",
        "<meta name='robots' content='noindex, nofollow'>",
        f"<title>{esc(manifest['title'])}</title><style>{CSS}</style></head><body>",
        f"<header><h1>{esc(manifest['title'])}</h1>",
    ]
    for para in manifest.get("intro", "").split("\n\n"):
        if para.strip():
            parts.append(f"<p>{esc(para.strip())}</p>")
    if manifest.get("facts"):
        parts.append("<dl class='facts'>" + "".join(
            f"<dt>{esc(k)}</dt><dd>{esc(v)}</dd>" for k, v in manifest["facts"]) + "</dl>")
    nav = [f"<a href='{esc(link['href'])}'>{esc(link['text'])}</a>" for link in manifest.get("links", [])]
    nav += [f"<a href='#{esc(s['id'])}'>{esc(s['title'])}</a>" for s in manifest["sections"]]
    parts.append(f"<nav>{''.join(nav)}</nav></header>")
    used = set()
    for section in manifest["sections"]:
        parts.append(f"<section id='{esc(section['id'])}'><h2>{esc(section['title'])}</h2>")
        if section.get("note"):
            parts.append(f"<p>{esc(section['note'])}</p>")
        parts.append("<div class='grid'>")
        for item in section["images"]:
            src = pathlib.Path(item["src"])
            name = f"{section['id']}-{slug(src.stem)}"
            while name in used:
                name += "-x"
            used.add(name)
            file = f"{name}.{hashlib.sha256(src.read_bytes()).hexdigest()[:10]}.jpg"
            image = Image.open(src).convert("RGB")
            image.save(out / "full" / file, quality=90, optimize=True)
            w, h = image.size
            thumb = image.resize((THUMB_W, round(h * THUMB_W / w)), Image.LANCZOS)
            thumb.save(out / "thumb" / file, quality=82, optimize=True)
            caption = item.get("caption") or src.stem
            parts.append(
                f"<figure><a href='full/{file}'><img src='thumb/{file}' loading='lazy' "
                f"width='{THUMB_W}' height='{thumb.size[1]}' alt='{esc(caption)}'></a>"
                f"<figcaption>{esc(caption)}<small>{w}×{h}</small></figcaption></figure>"
            )
        parts.append("</div></section>")
    parts.append("</body></html>")
    (out / "index.html").write_text("\n".join(parts), encoding="utf-8")
    print(f"{out / 'index.html'}: {len(used)} images")


if __name__ == "__main__":
    main()
