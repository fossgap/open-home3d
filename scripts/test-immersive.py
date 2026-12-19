#!/usr/bin/env python3
"""Exercise optional headset controls without requiring a physical headset.

Run after test-viewer.py has exported the rooms fixture. Uses a real WebGL 2
context, separate asymmetric projections and a two-eye colour/depth target.
"""
from pathlib import Path
import math
import os
import sys
from playwright.sync_api import sync_playwright


def exercise(page, path):
    page.add_init_script(path=Path(__file__).with_name("xr-fixture.js"))
    page.goto(path.as_uri())
    page.locator('#view[data-renderer="WebGL 2"]').wait_for()
    button = page.locator("#vr")
    button.wait_for()
    js = page.evaluate
    assert js("xrTest.requests") == 0
    for width in (320, 390, 720, 980, 1240):
        page.set_viewport_size({"width":width, "height":700})
        assert js("document.body.scrollWidth <= innerWidth"), width
    js("xrTest.support(false)")
    button.wait_for(state="hidden")
    js("xrTest.support(true)")
    button.wait_for()
    js("xrTest.denied=true")
    button.click()
    page.locator("#vrMessage").wait_for()
    assert button.get_attribute("aria-pressed") == "false"
    assert page.locator("#orbit").get_attribute("aria-pressed") == "true"
    js("xrTest.denied=false")
    button.click()
    page.wait_for_function("() => !!xrTest.callback")
    state = js("xrTest.render()")
    assert state["space"] == "local-floor"
    assert state["submitted"] == 2, state
    left, right = state["eyes"]
    assert abs(math.dist(left, right)-.064) < .00001
    assert abs(left[1]-1.64) < .001
    assert state["offsets"][0] < -.11 and state["offsets"][1] > .11
    pixels = js("xrTest.pixels()")
    print("Stereo", state, pixels, flush=True)
    assert min(pixels["colors"]) > 60 and pixels["difference"] > .8 and not pixels["error"]
    js("xrTest.translation[2] = -.12")
    walked = js("xrTest.render()")["eyes"][0]
    assert .1199 < math.dist(left, walked) < .1201
    js("xrTest.tracking=false")
    assert not js("xrTest.render()")["eyes"]
    js("xrTest.translation[0]=4; xrTest.tracking=true")
    resumed = js("xrTest.render()")["eyes"][0]
    assert math.dist(walked, resumed) < .0001
    js("xrTest.session.dispatchEvent(new Event('select'))")
    stepped = js("xrTest.render()")["eyes"][0]
    assert .349 < math.dist(stepped, resumed) < .351
    js("xrTest.left[3]=-1")
    crossed = js("xrTest.render(55)")["eyes"][0]
    js("xrTest.left[3]=0")
    assert 6.93 < crossed[0] < 7.03, crossed
    js("xrTest.right[2]=1")
    turned = js("xrTest.render()")["eyes"][0]
    assert .015 < math.dist(turned,crossed) < .018
    assert js("xrTest.render()")["eyes"][0] == turned
    js("xrTest.right[2]=0")
    button.click()
    page.locator('#view[data-position]').wait_for()
    assert 6.93 < float(page.locator('#view').get_attribute('data-position').split(',')[0]) < 7.03
    page.locator("#reset").click()
    js("xrTest.hasFloor=false; xrTest.translation=[0,.18,0]")
    button.click()
    page.wait_for_function("() => !!xrTest.callback")
    local = js("xrTest.render()")
    assert local["space"] == "local" and abs(local["eyes"][0][1]-1.6) < .0001
    js("xrTest.session.end()")
    page.locator('#vr[aria-pressed="false"]').wait_for()
    js("xrTest.loss=xrTest.gl.getExtension('WEBGL_lose_context'); xrTest.loss.loseContext()")
    page.locator('#view[data-renderer="Restoring"]').wait_for()
    page.wait_for_timeout(300)
    js("xrTest.loss.restoreContext()")
    page.locator('#view[data-renderer="WebGL 2"]').wait_for()
    button.click()
    page.wait_for_function("() => !!xrTest.callback")
    assert len(js("xrTest.render()")["eyes"]) == 2
    assert min(js("xrTest.pixels()")["colors"]) > 60
    page.keyboard.press("Escape")
    page.locator('#vr[aria-pressed="false"]').wait_for()
    print("Denied and restored sessions, tracked movement, doorway, wall collision, snap turn and context recovery passed.")


with sync_playwright() as pw:
    path = Path(sys.argv[1]).resolve() / "rooms.html"
    browser = pw.chromium.launch(executable_path=os.environ.get("CHROMIUM_BIN"),
        args=["--enable-unsafe-swiftshader", "--disable-background-networking"])
    try:
        page = browser.new_page(offline=True)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("request", lambda r: errors.append(r.url) if not r.url.startswith("file:") else None)
        page.set_default_timeout(12000)
        exercise(page,path)
        assert not errors, errors
    finally:
        browser.close()
