# Renders the concept prototypes at the logical sizes the game uses (height 1080):
#   python3 shoot.py OUTDIR
import sys, pathlib
from playwright.sync_api import sync_playwright
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
here = pathlib.Path(__file__).resolve().parent
sizes = {"4x3": (1440, 1080), "16x9": (1920, 1080), "21x9": (2580, 1080)}
with sync_playwright() as p:
    b = p.chromium.launch()
    for c in ["a-cinematic", "b-slab", "c-titlecard"]:
        for name, (w, h) in sizes.items():
            for bg in (["28", "21", "34"] if name == "16x9" else ["28"]):
                pg = b.new_page(viewport={"width": w, "height": h})
                pg.goto(f"file://{here}/{c}.html?bg={bg}")
                pg.wait_for_timeout(400)
                pg.screenshot(path=str(out / f"{c}-{name}-bg{bg}.png"))
                pg.close()
    b.close()
