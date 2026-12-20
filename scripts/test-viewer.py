#!/usr/bin/env python3
"""Exercise exported HTML with real browsers, no web server or network.

Requires Python Playwright, Pillow, Chromium and Firefox. Pass a directory with the four
fixtures, or let this script create them using the specified executable.
"""
from pathlib import Path
import argparse
import json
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
    for name in ("alder", "rooms", "duplex", "townhouse"):
        fixture = root / (name + ".oh3d")
        flags = {"alder": [], "rooms": ["--prototype"], "duplex": ["--duplex"],
                 "townhouse": ["--townhouse"]}[name]
        subprocess.run([args.binary, "example", fixture, *flags, "--force"], check=True)
        levels = ["--all"] if name in ("duplex", "townhouse") else []
        subprocess.run([args.binary, "export", fixture, root / (name + ".html"), *levels, "--force"], check=True)

    edits = root / "spiral.json"
    edits.write_text(json.dumps([
        {"op": "resize", "id": 44, "width": 2200, "depth": 2600, "height": 2800},
        {"op": "configure", "id": 44, "settings": {
            "type": "stairs", "layout": "spiral_left", "risers": 17,
            "flight_width": 880, "open_risers": True, "railing": "spindles"}},
        {"op": "rotate", "id": 44, "degrees": 22}
    ]))
    fixture = root / "spiral.oh3d"
    subprocess.run([args.binary, "apply", root / "townhouse.oh3d", edits, fixture, "--force"], check=True)
    subprocess.run([args.binary, "export", fixture, root / "spiral.html", "--all", "--force"], check=True)

    from tour_fixtures import service_lift, measured_stairs, mapped_panel, lamp_panel
    source, fixture = root / "wood.sh3d", root / "wood.oh3d"
    measured_stairs(source)
    subprocess.run([args.binary, "convert", source, fixture, "--force"], check=True)
    subprocess.run([args.binary, "export", fixture, root / "wood.html", "--all", "--force"], check=True)
    source, fixture = root / "lift.sh3d", root / "lift.oh3d"
    service_lift(source)
    subprocess.run([args.binary, "convert", source, fixture, "--force"], check=True)
    subprocess.run([args.binary, "export", fixture, root / "lift.html", "--level", "2", "--force"], check=True)

    # A rotated ellipse and the empty returns of an L desk and a sofa
    # exercise the actual obstacle table loaded by the embedded WebAssembly.
    empty = root / "blank.oh3d"
    fixture = root / "clearance.oh3d"
    edits = root / "clearance.json"
    edits.write_text(json.dumps([
        {"op": "place", "kind": "oval", "at": [0, 0], "angle": 37},
        {"op": "place", "kind": "corner-desk", "at": [4000, 0]},
        {"op": "place", "kind": "corner-sofa", "at": [8000, 0]},
        {"op": "add_floor", "name": "Courtyard", "points": [[10000,0], [15000,0], [15000,4000], [10000,4000]]},
        {"op": "cut_floor", "id": 5, "points": [[11000,1000], [14000,1000], [14000,3000], [11000,3000]]},
        {"op": "add_floor", "name": "Garden room", "points": [[12500,1400], [13500,1400], [13500,2600], [12500,2600]]}
    ]))
    subprocess.run([args.binary, "example", empty, "--blank", "--force"], check=True)
    subprocess.run([args.binary, "apply", empty, edits, fixture, "--force"], check=True)
    subprocess.run([args.binary, "export", fixture, root / "clearance.html", "--force"], check=True)
    lamp_panel(root / "alder.oh3d", root / "rail.oh3d")
    subprocess.run([args.binary, "export", root / "rail.oh3d", root / "rail.html", "--force"], check=True)
    mapped_panel(fixture, root / "panel.oh3d")
    subprocess.run([args.binary, "export", root / "panel.oh3d", root / "panel.html", "--force"], check=True)


def test_languages(page, root, kind):
    """Change tour language without leaving a saved camera or losing focus."""
    assert page.locator("html").get_attribute("lang") == "fr"
    assert "Z Q S D" in page.locator("#view").get_attribute("aria-label")
    assert page.locator("#walk").inner_text() == "Visite"
    assert page.evaluate("Object.values(labels).every(row=>row.length===4 && row.every(Boolean))")
    initial = page.evaluate("[meta.index, shot, position, heading, look, document.title]")
    for code, name, menu, direction in [
        ("de", "Gehen", "Gespeicherte Ansichten", "Vorwärts"),
        ("es", "Paseo", "Vistas guardadas", "Avanzar"),
        ("en", "Walk", "Saved views", "Walk forward"),
        ("fr", "Visite", "Vues enregistrées", "Avancer"),
    ]:
        page.locator("#info").click()
        assert page.locator("#info").get_attribute("aria-expanded") == "true"
        assert page.evaluate("document.activeElement.id") == "language"
        page.locator("#language").select_option(code)
        assert page.locator("html").get_attribute("lang") == code
        assert page.locator("#walk").inner_text() == name
        assert page.locator("#shots option").first.text_content() == menu
        assert page.locator("[data-key=w]").get_attribute("aria-label") == direction
        assert page.locator("#shots").input_value() == "0"
        if code == "de":
            page.screenshot(path=root / f"{kind}-help.png")
        page.keyboard.press("Escape")
        assert page.locator("#about").is_hidden()
        assert page.evaluate("document.activeElement.id") == "info"
        assert page.evaluate("[meta.index, shot, position, heading, look, document.title]") == initial
        for width in (320, 390, 550, 940, 941, 1024, 1240):
            page.set_viewport_size({"width": width, "height": 780})
            assert page.evaluate("document.body.scrollWidth <= innerWidth"), (code, width)
            assert page.evaluate("""() => {
                const controls=document.querySelectorAll('header button:not([hidden]), #browse select:not([hidden])');
                return [...controls].every(node=>{
                    const rect=node.getBoundingClientRect();
                    return rect.left>=0 && rect.right<=innerWidth && rect.height>=29;
                });
            }"""), (code, width)
    print("French browser, all four translations, keyboard focus and camera state passed", flush=True)


def test(browser, kind):
    errors, requests = [], []
    context = browser.new_context(offline=True, locale="fr-FR", viewport={"width": 1240, "height": 780})
    page = context.new_page()
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    page.on("request", lambda r: requests.append(r.url) if not r.url.startswith("file:") else None)
    if args.software:
        page.add_init_script("""const real = HTMLCanvasElement.prototype.getContext;
            HTMLCanvasElement.prototype.getContext = function(kind,...args) {
              return kind === 'webgl2' ? null : real.call(this,kind,...args);
            }""")
    for name in ("alder", "rooms", "duplex", "townhouse"):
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
            assert page.locator("#place").get_attribute("role") == "status"
            assert page.locator("#room").inner_text() == "Living room"
            before = x()
            page.locator("[data-key=w]").press("Enter")
            deadline = time.monotonic() + 5
            while x() == before and time.monotonic() < deadline:
                page.wait_for_timeout(70)
            assert abs(x()-before-.25) < .002, (before, x())
            page.keyboard.down("w")
            # With a collision radius of 160 mm the far wall stops the user near x=7.02.
            deadline = time.monotonic() + 18
            while x() <= 6.95 and time.monotonic() < deadline:
                page.wait_for_timeout(70)
            page.wait_for_timeout(350)
            page.keyboard.up("w")
            assert 6.95 < x() <= 7.03
            assert page.locator("#room").inner_text() == "Bedroom"
            print("Passed the shared doorway and stopped at", x(), flush=True)
            page.locator("#reset").click()
            page.wait_for_timeout(400)
            assert x() < 3.9
            assert page.locator("#room").inner_text() == "Living room"
        if name == "townhouse":
            floor = page.locator("#floors")
            shots = page.locator("#shots")
            assert floor.locator("option").count() == 3
            def walk_until(key, predicate):
                page.keyboard.down(key)
                try:
                    deadline = time.monotonic() + 25
                    while time.monotonic() < deadline:
                        at = list(map(float, canvas.get_attribute("data-position").split(",")))
                        if predicate(*at):
                            break
                        page.wait_for_timeout(35)
                    else:
                        raise AssertionError((key, at, canvas.get_attribute("data-elevation")))
                finally:
                    page.keyboard.up(key)
                page.wait_for_timeout(180)
            walk_until("w", lambda x,z: z < 3.02)
            assert canvas.get_attribute("data-elevation") == "1.400"
            walk_until("d", lambda x,z: x > 7.17)
            assert floor.input_value() == "1"
            assert canvas.get_attribute("data-elevation") == "2.800"
            page.screenshot(path=root / f"{name}-{kind}-studio.png")
            walk_until("a", lambda x,z: x < 4.65)
            assert canvas.get_attribute("data-elevation") == "1.400"
            walk_until("s", lambda x,z: z > 5.57)
            assert floor.input_value() == "0"
            assert canvas.get_attribute("data-elevation") == "0.000"
            beneath = page.evaluate("""() => {
                const before=position;
                position=[6.70,3.8];
                let high=0;
                for(let k=0;k<90;k++){step(0,-.02);high=Math.max(high,ground())}
                const result=[meta.index,+position[1].toFixed(3),high];
                position=before;
                return result;
            }""")
            assert beneath == [0, 2, 0], beneath
            print("Turned on the landing, returned downstairs and crossed below the upper flight", flush=True)
        elif name == "duplex":
            floor = page.locator("#floors")
            shots = page.locator("#shots")
            assert floor.input_value() == "0" and shots.locator("option").count() == 3
            page.keyboard.down("w")
            page.locator("#view[data-elevation='2.800']").wait_for(timeout=25000)
            page.keyboard.up("w")
            assert floor.input_value() == "1"
            page.screenshot(path=root / f"{name}-{kind}-upstairs.png")
            page.keyboard.down("s")
            page.locator("#view[data-elevation='0.000']").wait_for(timeout=25000)
            page.keyboard.up("s")
            assert floor.input_value() == "0"
            print("Walked upstairs and downstairs", flush=True)
            floor.select_option("1")
            shots.select_option("0")
            assert page.locator("#map").is_hidden()
            page.wait_for_timeout(300)
            page.screenshot(path=root / f"{name}-{kind}-view.png")
            assert shots.input_value() == "0"
            test_languages(page, root, kind)
            page.locator("#walk").click()
            assert shots.input_value() == ""
            assert floor.input_value() == "1"
            floor.select_option("0")
            page.locator("#view").focus()
            def press_until_changed(key, measure):
                old = page.evaluate(measure)
                page.keyboard.down(key)
                try:
                    deadline = time.monotonic() + 6
                    while abs(page.evaluate(measure)-old) < .09:
                        if time.monotonic() > deadline:
                            raise AssertionError((key, measure, old))
                        page.wait_for_timeout(70)
                finally:
                    page.keyboard.up(key)

            press_until_changed("j", "heading")
            press_until_changed("i", "look")
            page.locator("#reset").click()
            press_until_changed("z", "position[1]")
            page.locator("#reset").click()
        else:
            assert page.locator("#floors").is_hidden()
        page.screenshot(path=root / f"{name}-{kind}-walk.png")
        page.set_viewport_size({"width": 390, "height": 680})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        if name in ("duplex", "townhouse"):
            page.wait_for_timeout(200)
            page.screenshot(path=root / f"{name}-{kind}-phone.png")
            for width in (320, 720, 851, 880, 1024):
                page.set_viewport_size({"width": width, "height": 640})
                assert page.evaluate("document.body.scrollWidth <= innerWidth")
                assert floor.bounding_box()["width"] > 85
                assert shots.bounding_box()["width"] > 85
        page.set_viewport_size({"width": 1240, "height": 780})
        page.locator("#orbit").click()
        assert page.locator("#map").is_hidden()
        assert not errors, errors
        assert not requests, requests
    if (root / "panel.html").exists():
        from io import BytesIO
        from PIL import Image
        page.goto((root / "panel.html").as_uri())
        canvas = page.locator("#view[data-renderer]")
        canvas.wait_for(timeout=18000)
        page.locator("#shots").select_option("0")
        page.wait_for_timeout(600)
        screen = Image.open(BytesIO(canvas.screenshot())).convert("RGB")
        left, right = [screen.getpixel((screen.width*x//4, screen.height//2)) for x in (1, 3)]
        assert left[2] > max(130, left[0]*2, left[1]*2), (left, right)
        assert right[0] > max(130, right[1]*2, right[2]*2), (left, right)
        print(kind, "material maps", canvas.get_attribute("data-renderer"), left, right)
        assert not errors and not requests, (errors, requests)
    if (root / "rail.html").exists():
        from io import BytesIO
        from PIL import Image
        page.goto((root / "rail.html").as_uri())
        canvas = page.locator("#view[data-renderer]")
        canvas.wait_for(timeout=18000)
        page.locator("#shots").select_option("0")
        page.wait_for_timeout(600)
        assert page.evaluate("meta.lightTree.filter(x=>x[3]>=0).length") == 1281
        screen = Image.open(BytesIO(canvas.screenshot())).convert("RGB")
        colour = screen.getpixel((screen.width//2, screen.height//2))
        assert colour[0] > max(135, 1.5*colour[1], 1.5*colour[2]), colour
        print(kind, "last of 1,281 bulbs", canvas.get_attribute("data-renderer"), colour)
        assert not errors and not requests, (errors, requests)
    if (root / "clearance.html").exists():
        page.goto((root / "clearance.html").as_uri())
        page.locator("#view[data-renderer]").wait_for(timeout=18000)
        page.locator("#walk").click()
        probes = page.evaluate("""() => {
            const n = meta.boxes.length, ok = (x,z) => nav.clear(x,z,.16,n);
            const c = Math.cos(37*Math.PI/180), s = Math.sin(37*Math.PI/180);
            const oval = (u,v) => ok(c*u-s*v,s*u+c*v);
            return [n,oval(0,0),oval(.90,.46),oval(1.109,0),oval(1.111,0),
                ok(4.4,.4),ok(3.5,.4),ok(7.5,.45),ok(8.76,.45),
                ok(12,2),ok(10.839,2),ok(10.841,2),ok(10.8,.8),
                ok(13,2),ok(12.659,2),ok(12.661,2),ok(13.6,2)];
        }""")
        assert probes == [13, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0], probes
        print(kind, "ellipse, corner and floor clearances", probes, flush=True)
        assert not errors, errors
        assert not requests, requests
    if (root / "lift.html").exists():
        # A tour of the upper floor alone must retain the cut of a mirrored
        # service lift on the ground floor, without exposing the lower room.
        page.goto((root / "lift.html").as_uri())
        page.locator("#view[data-renderer]").wait_for(timeout=18000)
        page.locator("#walk").click()
        probes = page.evaluate("""() => {
            const ok = x => nav.clear(x,2,.16,meta.boxes.length);
            return [tour.floors.length,meta.index,meta.area.toFixed(2),ok(1.0),ok(1.219),ok(1.221),ok(2.0),ok(2.661)];
        }""")
        assert probes == [1, 1, "18.76", 1, 1, 0, 0, 1], probes
        print(kind, "upper storey lift opening", probes, flush=True)
        assert not errors, errors
        assert not requests, requests
    if (root / "spiral.html").exists():
        page.goto((root / "spiral.html").as_uri())
        page.locator("#view[data-renderer]").wait_for(timeout=18000)
        page.locator("#walk").click()
        probes = page.evaluate("""() => {
            const yaw = 22*Math.PI/180, c=Math.cos(yaw), s=Math.sin(yaw);
            const at=(u,v)=>[5.55+c*u-s*v,3.90+s*u+c*v];
            const bottom=at(.66,.36),top=at(.36,.78);
            position=bottom.slice();
            let worst=0, dz=0;
            const walk=(target,elevation)=>{
                const [x,y]=target,dx=x-position[0],dy=y-position[1];
                const n=Math.max(1,Math.ceil(Math.hypot(dx,dy)/.03));
                for(let k=0;k<n;k++){step(dx/n,0);step(0,dy/n)}
                worst=Math.max(worst,Math.hypot(position[0]-x,position[1]-y));
                dz=Math.max(dz,Math.abs(ground()-elevation));
            };
            const sample=k=>{
                const t=k/135, a=1.5*Math.PI*t;
                walk(at(.66*Math.cos(a),-.78*Math.sin(a)),t*2.8);
            };
            for(let k=0;k<=135;k++)sample(k);
            walk(top,2.8);
            const upper=meta.index;
            for(let k=135;k>=0;k--)sample(k);
            walk(bottom,0);
            return [upper,meta.index,worst,dz];
        }""")
        assert probes[:2] == [1, 0] and max(probes[2:]) < .00001, probes
        print(kind, "rotated spiral ascent and descent", probes, flush=True)
        assert not errors, errors
        assert not requests, requests
    if (root / "wood.html").exists():
        page.goto((root / "wood.html").as_uri())
        page.locator("#view[data-renderer]").wait_for(timeout=18000)
        page.locator("#walk").click()
        probes = page.evaluate("""() => {
            position=[2.5,4.7];
            let dz=0;
            const walk=sign=>{
                for(let k=0;k<170;k++){
                    step(0,sign*.02);
                    const z=position[1];
                    if(z>1.92&&z<4.08)dz=Math.max(dz,Math.abs(ground()-(4.3-z)));
                }
                return [meta.index,+position[1].toFixed(3),+ground().toFixed(3)];
            };
            const up=walk(-1),down=walk(1);
            // Approaching from the side must not jump to the seventh tread.
            position=[1.6,3];
            for(let k=0;k<45;k++)step(.02,0);
            const stop=position[0];
            position=[1.6,1.96];
            let highest=0;
            for(let k=0;k<90;k++){step(.02,0);highest=Math.max(highest,ground())}
            return [...up,...down,stop,dz,meta.index,+position[0].toFixed(3),highest];
        }""")
        assert probes[:6] == [1, 1.3, 2.4, 0, 4.7, 0], probes
        assert probes[6] < 2.05 and probes[7] < .00001, probes
        assert probes[8:] == [0, 3.4, 0], probes
        print(kind, "measured treads, clearance over chest and under the high steps", probes, flush=True)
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
