"""Regenerate the README screenshots in docs/screenshots/ from the sample-data preview.

    npm run dev                      # in another terminal (serves http://localhost:1420)
    pip install playwright pillow    # once; then: python -m playwright install chromium
    python scripts/screenshots.py            # all screenshots
    python scripts/screenshots.py tasks      # only the named ones

The preview uses src/dev/mockBackend.ts, so no real tasks or settings are shown or touched.
"""

import io
import sys
import time
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

BASE = "http://localhost:1420"
OUT = Path(__file__).resolve().parent.parent / "docs" / "screenshots"


def select_ask_step(pg):
    pg.get_by_text("Ask me", exact=True).first.click()


def open_review(pg):
    pg.get_by_role("button", name="Review").first.click()


def open_failed_run(pg):
    pg.locator("tbody tr", has_text="Nightly backup").first.click()


def scroll_to_updates(pg):
    pg.get_by_text("Updates", exact=True).first.evaluate("e => e.scrollIntoView({block: 'start'})")
    pg.evaluate("document.querySelector('main')?.scrollBy(0, -48); window.scrollBy(0, -48)")


# name, path, viewport (the app's own window sizes for the popups), colour scheme, action
SHOTS = [
    ("dashboard", "/#/", (1280, 800), "light", None),
    ("dashboard-dark", "/#/", (1280, 800), "dark", None),
    ("tasks", "/#/tasks", (1280, 800), "light", None),
    ("workflow-builder", "/#/workflows/t8", (1280, 800), "light", select_ask_step),
    ("approval-review", "/#/tasks/t4/edit", (1280, 800), "light", open_review),
    ("action-library", "/#/actions", (1280, 800), "light", None),
    ("triggers", "/#/triggers", (1280, 800), "light", None),
    ("history", "/#/history", (1280, 800), "light", open_failed_run),
    ("settings-updates", "/#/settings", (1280, 800), "light", scroll_to_updates),
    ("launcher", "/?window=launcher", (640, 440), "light", None),
    ("ask-me", "/?window=prompt-demo", (460, 250), "light", None),
]


def save(png: bytes, path: Path):
    # A 256-colour palette keeps flat UI sharp at about a third of the size.
    im = Image.open(io.BytesIO(png)).convert("RGB")
    im.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(path, optimize=True)


def main():
    only = set(sys.argv[1:])
    OUT.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for name, path, (w, h), scheme, action in SHOTS:
            if only and name not in only:
                continue
            ctx = browser.new_context(viewport={"width": w, "height": h}, device_scale_factor=2, color_scheme=scheme)
            pg = ctx.new_page()
            errors = []
            pg.on("pageerror", lambda e: errors.append(str(e)))
            pg.goto(BASE + path, wait_until="networkidle")
            time.sleep(1.0)
            if action:
                action(pg)
                time.sleep(0.8)
            save(pg.screenshot(), OUT / f"{name}.png")
            print(f"{name}.png" + (f"  page errors: {errors}" if errors else ""))
            ctx.close()
        browser.close()


if __name__ == "__main__":
    main()
