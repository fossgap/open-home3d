#!/usr/bin/env python3
"""Exercise exported HTML with real browsers, no web server or network.

Requires Python Playwright, Chromium and Firefox. Pass directory with the two
fixtures, or let this script create them using the specified executable.
"""
from pathlib import Path
import argparse
import os
import subprocess
import time
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("directory", type=Path)
parser.add_argument("--binary", type=Path)
parser.add_argument("--browser", choices=["chromium", "firefox", "all"], default="all")
parser.add_argument("--headed", action="store_true")
parser.add_argument("--software", action="store_true", help="Exercise the Canvas fallback")
args = parser.parse_args()
root = args.directory.resolve()
root.mkdir(parents=True, exist_ok=True)
if args.binary:
    for name in ("alder", "rooms"):
        fixture = root / (name + ".oh3d")
        subprocess.run([args.binary, "example", fixture,
                        *(["--prototype"] if name == "rooms" else []), "--force"], check=True)
        subprocess.run([args.binary, "export", fixture, root / (name + ".html"), "--force"], check=True)


def test(browser, kind):
    errors, requests = [], []
    context = browser.new_context(offline=True, viewport={"width": 1240, "height": 780})
    page = context.new_page()
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    page.on("request", lambda r: requests.append(r.url) if not r.url.startswith("file:") else None)
    if args.software:
        page.add_init_script("""const real = HTMLCanvasElement.prototype.getContext;
            HTMLCanvasElement.prototype.getContext = function(kind,...args) {
              return kind === 'webgl2' ? null : real.call(this,kind,...args);
            }""")
    for name in ("alder", "rooms"):
        page.goto((root / (name + ".html")).as_uri())
        try:
            page.locator("#view[data-renderer]").wait_for(timeout=18000)
        except Exception as e:
            raise RuntimeError([page.locator("#hint").inner_text(), errors]) from e
        canvas = page.locator("#view")
        engine = canvas.get_attribute("data-renderer")
        page.wait_for_timeout(500)
        page.screenshot(path=root / f"{name}-{kind}.png")
        print(kind, name, engine, page.title(), flush=True)
        assert page.title().endswith("Open Home 3D")
        assert page.evaluate("navigator.onLine") is False
        page.mouse.move(620, 380)
        page.mouse.down()
        page.mouse.move(675, 420, steps=4)
        page.mouse.up()
        page.locator("#walk").click()
        page.locator("#view[data-position]").wait_for(timeout=10000)
        if name == "rooms":
            def x():
                return float(canvas.get_attribute("data-position").split(",")[0])
            assert 0.2 < x() < 3.9
            page.keyboard.down("w")
            # With a collision radius of 160 mm the far wall stops the user near x=7.02.
            deadline = time.monotonic() + 18
            while x() <= 6.95 and time.monotonic() < deadline:
                page.wait_for_timeout(70)
            page.wait_for_timeout(350)
            page.keyboard.up("w")
            assert 6.95 < x() <= 7.03
            print("Passed the shared doorway and stopped at", x(), flush=True)
            page.locator("#reset").click()
            page.wait_for_timeout(400)
            assert x() < 3.9
        page.screenshot(path=root / f"{name}-{kind}-walk.png")
        page.set_viewport_size({"width": 390, "height": 680})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        page.set_viewport_size({"width": 1240, "height": 780})
        page.locator("#orbit").click()
        assert page.locator("#map").is_hidden()
        assert not errors, errors
        assert not requests, requests
    context.close()


with sync_playwright() as pw:
    for name in ("chromium", "firefox"):
        if args.browser not in ("all", name):
            continue
        options = {"headless": not args.headed}
        if name == "chromium":
            options["args"] = ["--enable-unsafe-swiftshader", "--disable-background-networking"]
            if os.environ.get("CHROMIUM_BIN"):
                options["executable_path"] = os.environ["CHROMIUM_BIN"]
        else:
            options["firefox_user_prefs"] = {"webgl.force-enabled": True}
            if os.environ.get("FIREFOX_BIN"):
                options["executable_path"] = os.environ["FIREFOX_BIN"]
        browser = getattr(pw, name).launch(**options)
        try:
            print(name, browser.version, flush=True)
            test(browser, name + ("-software" if args.software else ""))
        finally:
            browser.close()
