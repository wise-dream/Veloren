#!/usr/bin/env python3
"""Regenerates the site's images and fonts from the game's own files (needs Pillow, fontTools,
brotli). Output goes to distribution/site/static/ and is committed, so the server needs neither.

    python3 distribution/site/tools/build-images.py

Screenshots: assets/voxygen/background/bg_*.jpg (in-game screenshots shipped with Veloren,
GPL-3.0). Display font: assets/voxygen/font/haxrcorp_4089_cyrillic_altgr_extended.ttf
(the game's UI font, CC BY-SA 3.0). Alegreya (SIL OFL 1.1) is taken from Google Fonts' repository
if fonts/alegreya*.woff2 are missing (see FONTS below).
"""
import os
import subprocess
import sys
import urllib.request

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(SITE))
BG = os.path.join(ROOT, "assets", "voxygen", "background")
OUT = os.path.join(SITE, "static")

# name -> (source screenshot, widths)
IMAGES = {
    "hero": ("bg_28.jpg", (768, 1280, 1920)),
    "mountains": ("bg_21.jpg", (640, 1280)),
    "aurora": ("bg_14.jpg", (640, 1280)),
    "bridge": ("bg_12.jpg", (640, 1280)),
    "airships": ("bg_24.jpg", (640, 1280)),
    "dungeon": ("bg_37.jpg", (640, 1280)),
    "sunset-sea": ("bg_9.jpg", (640, 1280)),
}
SOCIAL = ("bg_28.jpg", (1200, 630))  # Open Graph preview

UNICODES = ("U+0020-007E,U+00A0-00FF,U+0131,U+0152-0153,U+02C6,U+02DA,U+02DC,U+0400-045F,"
            "U+0490-0491,U+2010-2027,U+2030-203A,U+20AC,U+20BD,U+2116,U+2122,U+2190-2193,U+2212,"
            "U+2248,U+2264-2265")
FONTS = {
    "alegreya.woff2": "https://raw.githubusercontent.com/google/fonts/main/ofl/alegreya/Alegreya%5Bwght%5D.ttf",
    "alegreya-italic.woff2": "https://raw.githubusercontent.com/google/fonts/main/ofl/alegreya/Alegreya-Italic%5Bwght%5D.ttf",
}


def images():
    os.makedirs(os.path.join(OUT, "img"), exist_ok=True)
    for name, (src, widths) in IMAGES.items():
        im = Image.open(os.path.join(BG, src)).convert("RGB")
        for w in widths:
            h = round(im.height * w / im.width)
            path = os.path.join(OUT, "img", f"{name}-{w}.webp")
            im.resize((w, h), Image.LANCZOS).save(path, "WEBP", quality=74 if w > 1000 else 78, method=6)
            print(f"{path}: {os.path.getsize(path) // 1024} KiB")
    src, (w, h) = SOCIAL
    im = Image.open(os.path.join(BG, src)).convert("RGB")
    scale = max(w / im.width, h / im.height)
    im = im.resize((round(im.width * scale), round(im.height * scale)), Image.LANCZOS)
    left, top = (im.width - w) // 2, (im.height - h) // 2
    im.crop((left, top, left + w, top + h)).save(os.path.join(OUT, "img", "social.jpg"), quality=82)


def fonts():
    fdir = os.path.join(OUT, "fonts")
    os.makedirs(fdir, exist_ok=True)
    subprocess.check_call([sys.executable, "-m", "fontTools.subset",
                           os.path.join(ROOT, "assets/voxygen/font/haxrcorp_4089_cyrillic_altgr_extended.ttf"),
                           "--unicodes=*", "--flavor=woff2", f"--output-file={os.path.join(fdir, 'haxrcorp.woff2')}"])
    for out, url in FONTS.items():
        dest = os.path.join(fdir, out)
        if os.path.exists(dest):
            continue
        ttf = dest + ".ttf"
        urllib.request.urlretrieve(url, ttf)
        subprocess.check_call([sys.executable, "-m", "fontTools.subset", ttf, f"--unicodes={UNICODES}",
                               "--layout-features=kern,liga,clig,calt,lnum,onum,pnum,tnum,case,ccmp,locl,mark,mkmk",
                               "--flavor=woff2", f"--output-file={dest}"])
        os.unlink(ttf)


if __name__ == "__main__":
    images()
    fonts()
