#!/usr/bin/env python3
"""Verify local .sh3d archives through both readers. No downloads or source edits."""
import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile


PIECES = {"doorOrWindow", "pieceOfFurniture", "light", "shelfUnit"}
MM = 0.02  # The legacy format stores single-precision centimetres.


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_source(path, legacy):
    """Feed the binary Home to the ordinary CLI, without extracting any entries."""
    with zipfile.ZipFile(path) as src:
        entries = src.infolist()
        require(len(entries) <= 8192 and sum(e.file_size for e in entries) <= 512 << 20,
                "Archive too large for this test")
        if "Home.xml" not in src.namelist():
            return None
        require(src.getinfo("Home.xml").file_size <= 32 << 20, "Large XML manifest")
        root = ET.fromstring(src.read("Home.xml"))
        if "Home" in src.namelist():
            with zipfile.ZipFile(legacy, "x") as dst:
                for entry in entries:
                    if entry.filename == "Home.xml" or entry.is_dir():
                        continue
                    with src.open(entry) as a, dst.open(entry.filename, "w") as b:
                        shutil.copyfileobj(a, b)
        return root


def convert(binary, src, dest, test_door=False):
    def run(*cmd):
        r = subprocess.run([binary, *cmd], capture_output=True, timeout=300, text=True)
        require(not r.returncode, r.stderr or f"Exit {r.returncode}")
        return r

    converted = run("convert", src, dest)
    result = json.loads(run("check", dest, "--walk").stdout)
    with zipfile.ZipFile(dest) as f:
        p = json.loads(f.read("project.json"))
        for key in p["assets"]:
            with f.open(f"assets/{key}") as data:
                require(hashlib.file_digest(data, "sha256").hexdigest() == key, "Asset mismatch")
    require(result["assets"] == len(p["assets"]), "Mismatched asset count")
    require(len(result["levels"]) == len(p["levels"]), "Mismatched level count")
    flights = result["stair_access"]
    if test_door:
        # The source puts a closed door at the curved stair. Exercise
        # opening it in a copy with the public edit command.
        stops = [s for s in flights if s["blocked"]]
        require(len(stops) == 1, "Expected one closed landing door")
        stop = stops[0]["blocked"]
        require(not stop["descending"] and stop["level"] == 4 and
                math.dist(stop["position_mm"], [7065, 4788]) < 2, "Wrong landing obstacle")
        level = p["levels"][stop["level"] - 1]
        entries = [o for w in level["walls"] if w["id"] == 138
                   for o in w["openings"] if o["kind"] == "door"]
        require(len(entries) == 1, "Missing landing door")
        door = entries[0]
        require(door["joinery"]["open"] == 0, "Door should start closed")
        edit = dict(op="fit", id=door["id"], flip=door["flip"],
                    settings={**door["joinery"], "open": 100})
        command, opened = dest.with_suffix(".json"), dest.with_suffix(".open.oh3d")
        command.write_text(json.dumps([edit]), encoding="utf-8")
        run("apply", dest, command, opened, "--level", str(stop["level"]))
        changed = json.loads(run("check", opened, "--walk").stdout)["stair_access"]
        require(len(changed) == len(flights) and all(f["blocked"] is None for f in changed),
                "Opening the landing door should clear both flights")
    return p, converted.stderr.strip().splitlines(), flights


def records(project):
    """Resolve real fitted positions from wall-local coordinates, independent of Rust."""
    result = {}
    for floor, l in enumerate(project["levels"]):
        for i in l["items"]:
            result[i["id"]] = floor, i, (*i["pos"], i["width"], i["depth"], i["height"],
                                        i["elevation"], math.radians(i["angle"]))
        for w in l["walls"]:
            for o in w["openings"]:
                i = o.get("source", {})
                m = i.get("mount", {})
                a = o.get("alignment")
                x, y = w["a"]
                length = math.dist(w["a"], w["b"])
                theta = math.atan2(w["b"][1] - y, w["b"][0] - x)
                sign = -1 if o["flip"] else 1
                along = o["offset"]
                yaw = theta + (math.pi if o["flip"] else 0)
                if a:
                    along += a["along"]
                    normal = sign * a["normal"]
                    yaw += math.radians(a["yaw"])
                    depth = i["depth"]
                else:
                    depth = w["thickness"] / m.get("thickness", 1)
                    normal = sign * depth * (0.5 - m.get("distance", 0) - 0.5 * m.get("thickness", 1))
                if w["arc"] or not m:
                    i = dict(i, unmeasured=True)
                    # For curved spans or absent models only compare the two migrations.
                    point = (along, normal)
                else:
                    require(0 <= along <= length, "Centre outside fitted wall")
                    point = (x + along * math.cos(theta) - normal * math.sin(theta),
                             y + along * math.sin(theta) + normal * math.cos(theta))
                result[o["id"]] = floor, i, (*point, o["width"], depth, o["height"], o["sill"], yaw)
    return [result[k] for k in sorted(result)]


def summary(p):
    levels = p["levels"]
    walls = [w for l in levels for w in l["walls"]]
    rooms = [r for l in levels for r in l["rooms"]]
    fixed = [o for w in walls for o in w["openings"]]
    trim = [b for w in walls for b in w.get("baseboards", {}).values() if b]
    loose = [i for l in levels for i in l["items"]]
    items = [i for _, i, _ in records(p)]
    return dict(levels=len(levels), walls=len(walls), rooms=len(rooms), baseboards=len(trim),
                voids=sum(len(r.get("voids", [])) for r in rooms),
                hidden_floors=sum(bool(r.get("floor_hidden")) for r in rooms),
                fitted=len(fixed), standalone=sum(bool(i.get("mount")) for i in loose),
                placements=len(items), models=sum(bool(i.get("model")) for i in items),
                lamps=sum(bool(i.get("lamp") and not i.get("model")) for i in items),
                assets=len(p["assets"]))


def compare_position(name, a, b):
    # Compare modulo a full turn. A reversed hinge must not pass as equivalent.
    distance = math.dist(a[:2], b[:2])
    size = max(abs(x - y) for x, y in zip(a[2:6], b[2:6]))
    angle = abs(math.remainder(a[6] - b[6], 2 * math.pi))
    require(distance <= MM and size <= MM and angle <= 0.00001,
            f"{name} moved or resized by {distance:.4f} mm, {size:.4f} mm or {angle:.6g} rad")
    return max(size, distance)


def appearance(node, item, totals):
    def texture(material, saved):
        source = material.find("texture")
        if source is None:
            return
        require(saved.get("texture"), "Missing image for " + material.get("name", "material"))
        mapping = saved.get("mapping", {})
        scale = float(source.get("scale", 1))
        dimensions = [float(source.get(axis, "100")) for axis in ("width", "height")]
        if min(dimensions) <= 0:
            dimensions = [100, 100]
            totals["default_size"] += 1
        expected = [10 * scale * d for d in dimensions]
        require(math.dist(saved.get("repeat", [0, 0]), expected) <= MM, "Wrong tile dimensions")
        angle = math.radians(mapping.get("angle", 0))
        require(abs(math.remainder(angle - float(source.get("angle", 0)), 2 * math.pi)) <= 1e-5,
                "Incorrect texture rotation")
        offset = [float(source.get("xOffset", 0)), -float(source.get("yOffset", 0))]
        require(math.dist(mapping.get("offset", [0, 0]), offset) <= 1e-5, "Incorrect texture offset")
        totals["images"] += 1
        totals["rotated"] += int(bool(angle))
    if not item.get("model"):
        return
    surface, style = item["surface"], item.get("model_style", {})
    texture(node, surface)
    for t in node.findall("transformation"):
        values = [float(v) for v in t.get("matrix", "").split()]
        saved = style.get("poses", {}).get(t.get("name"))
        require(saved and len(values) == 12 and math.dist(values, saved) < 0.0001,
                "Missing component transform")
        totals["transforms"] += 1
    if "shininess" in node.attrib:
        require("optics" in surface, "Missing optical response for " + node.get("name"))
        totals["polished"] += 1
    for m in node.findall("material"):
        name = m.get("name")
        paint = style.get("materials", {}).get(name, {})
        colour = m.get("color", "").lstrip("#")
        if len(colour) == 8 and colour.startswith("00"):
            require(name in style.get("hidden", []), "Hidden material became visible")
            totals["invisible"] += 1
            continue
        if colour:
            require(paint.get("color") == list(bytes.fromhex(colour[-6:])), "Incorrect named paint")
            totals["colours"] += 1
        if "shininess" in m.attrib:
            require("optics" in paint or name in style.get("optics", {}),
                    "Missing finish for " + name)
            totals["polished"] += 1
        texture(m, paint)


def lighting(node, item, totals):
    bulbs = item.get("bulbs", [])
    sources = node.findall("lightSource")
    require("lamp" in item and len(bulbs) == len(sources), "Fixture lost a bulb")
    power = float(node.get("power", "0.5")) * 200
    require(abs(item["lamp"]["power"] - power) < .501, "Dimmer change")
    expected = sorted(m.get("name") for m in node.findall("lightSourceMaterial"))
    material = item.get("model_style", {}).get("diffusers", [])
    require(expected == material, f"Light material mismatch for {item['name']}")
    totals["fixtures"] += 1
    totals["diffusers"] += len(expected)
    totals["bulbs"] += len(bulbs)
    for s, b in zip(sources, bulbs):
        rgb = int(s.get("color"), 16)
        require(b["color"] == [(rgb >> shift) & 255 for shift in (16, 8, 0)], "Bulb colour")
        ratio = float(node.get("width")) / float(node.get("widthInPlan", node.get("width")))
        if s.get("diameter") is not None:
            require(abs(b["diameter"] - float(s.get("diameter")) * ratio) < 1e-5, "Bulb size")
        if not any(float(node.get(k, 0)) for k in ("pitch", "roll")):
            x, y, z = [float(s.get(key)) for key in ("x", "y", "z")]
            mirror = -1 if node.get("modelMirrored") == "true" else 1
            require(math.dist(b["offset"], [mirror * (x - .5), .5 - y, z]) <= 1e-5,
                    "Misplaced light source")


def compare_sources(root, p, strict):
    pieces = [n for n in root.iter() if n.tag in PIECES]
    saved = records(p)
    counts = summary(p)
    require(max(1, len(root.findall("level"))) == counts["levels"], "Level loss")
    require(len(saved) == len(pieces), "Placement count changed")
    walls = [w for w in root.findall("wall") if math.hypot(
        float(w.get("xEnd")) - float(w.get("xStart")),
        float(w.get("yEnd")) - float(w.get("yStart"))) >= 1 or w.get("arcExtent")]
    require(len(walls) == counts["walls"], "Wall count changed")
    kept = set(walls)
    joined = sum(len(w.findall("baseboard")) for w in root.findall("wall") if w not in kept)
    require(counts["baseboards"] + joined == len(root.findall("wall/baseboard")), "Trim count changed")
    ordered = sorted((w for level in p["levels"] for w in level["walls"]), key=lambda w: w["id"])
    for node, wall in zip(walls, ordered):
        for b in node.findall("baseboard"):
            side = b.get("attribute").split("Side")[0]
            board = wall.get("baseboards", {}).get(side)
            require(board, f"Missing {side} baseboard")
            for key in ("thickness", "height"):
                require(abs(float(b.get(key)) * 10 - board[key]) <= MM, f"Trim {key} mismatch")
            if b.find("texture") is not None:
                require(board.get("surface", {}).get("texture"), "Missing trim texture")
    require(len(root.findall("room")) <= counts["rooms"], "Missing room")
    expected = sum(n.tag == "doorOrWindow" or n.get("doorOrWindow") == "true" for n in pieces)
    require(expected == counts["fitted"] + counts["standalone"], "Opening count changed")
    measured, error = 0, 0
    finishes = Counter(trim_on_connectors=joined)
    for src, dst in zip(root.findall('level'), p['levels']):
        saved_storey = dst.get('storey', {})
        for original, output in [('floorThickness', 'slab'), ('height', 'ceiling')]:
            value = src.get(original)
            if value is not None:
                require(abs(float(value) * 10 - saved_storey.get(output, 100)) < MM,
                        f'Storey {original} changed')
        finishes['storeys'] += 1
    for node, (_, item, at) in zip(pieces, saved):
        name = node.get("name", "Furniture")
        if strict and node.get("model"):
            require(item.get("model") or item.get("lamp"), f"Missing mesh for {name}")
        if item.get("unmeasured"):
            require(not strict, f"No measured placement for {name}")
            continue
        require(name == item["name"], f"Expected {name}, got {item['name']}")
        expected = [10 * float(node.get(key, "0")) for key in ("x", "y")]
        expected.extend(10 * float(node.get(key + "InPlan", node.get(key, "50")))
                        for key in ("width", "depth", "height"))
        expected.extend([max(0, 10 * float(node.get("elevation", "0"))),
                         float(node.get("angle", "0"))])
        error = max(error, compare_position(name, expected, at))
        appearance(node, item, finishes)
        shape = node.get('staircaseCutOutShape')
        if shape and shape != 'false':
            shaft = item.get('shaft', {})
            require(shaft.get('enabled'), f'Missing floor opening on {name}')
            if shape.replace(' ', '') != 'M0,0v1h1v-1z':
                require(len(shaft.get('outline', [])) >= 3, f'Lost custom floor outline on {name}')
            finishes['shafts'] += 1
            if 'treads' in shaft:
                trace = shaft['treads']
                samples = trace['samples']
                require(trace['enabled'] and 4 <= len(samples) <= 64,
                        f'Invalid measured flight on {name}')
                require(all(s[2] < t[2] for s, t in zip(samples, samples[1:])),
                        f'Inconsistent risers on {name}')
                finishes['flights'] += 1
                finishes['treads'] += len(samples)
        if node.tag == 'light':
            lighting(node, item, finishes)
        measured += 1
    return {"version": root.get("version"), "measured": measured, "max_error_mm": error,
            "finishes": dict(finishes)}


def compare_legacy(p, q):
    require(summary(p) == summary(q), f"Binary summary differs: {summary(q)} vs {summary(p)}")
    require(set(p["assets"]) == set(q["assets"]), "Binary asset keys differ")
    for lvl, other in zip(p["levels"], q["levels"]):
        for key in ("slab", "ceiling"):
            one, two = (x.get("storey", {}).get(key, 0) for x in (lvl, other))
            require(abs(one - two) < MM, f"Binary {key} mismatch")
    error = 0
    for (floor, item, pos), (other, second, at) in zip(records(p), records(q)):
        name = item.get("name", "Opening")
        require(floor == other, f"Floor changed for {name}")
        for key in ("model", "name", "lamp"):
            require(item.get(key) == second.get(key), f"Binary {key} mismatch for {name}")
        shafts = [dict(x.get("shaft", {})) for x in (item, second)]
        profiles = [s.pop("treads", None) for s in shafts]
        require(shafts[0] == shafts[1], f"Binary shaft mismatch for {name}")
        if any(profiles):
            require(all(profiles), f"Missing measured stair path for {name}")
            first, last = profiles
            require(first["enabled"] == last["enabled"] and
                    abs(first["width"] - last["width"]) < 1e-5 and
                    len(first["samples"]) == len(last["samples"]) and
                    all(math.dist(a, b) < 1e-5 for a, b in zip(first["samples"], last["samples"])),
                    f"Binary measured path mismatch for {name}")
        for key in ("texture", "optics", "color"):
            require(item.get("surface", {}).get(key) == second.get("surface", {}).get(key),
                    f"Binary {key} mismatch for {name}")
        for key in ("hidden", "optics", "poses", "diffusers"):
            require(item.get("model_style", {}).get(key) == second.get("model_style", {}).get(key),
                    f"Binary {key} override mismatch for {name}")
        a, b = [v.get("bulbs", []) for v in (item, second)]
        require(len(a) == len(b), f"Binary light count for {name}")
        for one, two in zip(a, b):
            require(one["color"] == two["color"] and
                    math.dist(one["offset"], two["offset"]) < 1e-5 and
                    abs(one.get("diameter", 0) - two.get("diameter", 0)) < 1e-5,
                    f"Binary source mismatch for {name}")
        error = max(error, compare_position(name, pos, at))
    return error



def test(binary, path, strict):
    original = digest(path)
    with tempfile.TemporaryDirectory(prefix="oh3d-migration-") as tmp:
        folder = Path(tmp)
        legacy = folder / "binary.sh3d"
        root = read_source(path, legacy)
        door_check = strict and path.name.startswith("SweetHome3DExample15-")
        p, warnings, flights = convert(binary, path, folder / "converted.oh3d", door_check)
        result = dict(name=path.name, source_sha256=original, totals=summary(p), warnings=warnings,
                      stair_access=flights)
        if root is not None:
            result.update(compare_sources(root, p, strict))
        if legacy.is_file():
            q, notices, second = convert(binary, legacy, folder / "legacy.oh3d", door_check)
            def access(seq):
                return [(f["lower"], f["upper"], f["measured"], f["blocked"] is None) for f in seq]
            require(access(flights) == access(second), "Legacy stair access changed")
            result["legacy_error_mm"] = compare_legacy(p, q)
            result["legacy_warnings"] = notices
        require(digest(path) == original, "Source archive changed")
        return result


def gallery(results):
    homes = {}
    tutorials = []
    for r in results:
        m = re.fullmatch(r"SweetHome3DExample(\d*)(?:-.*)?\.sh3d", r["name"])
        if m:
            homes[int(m[1] or "1")] = r
        elif re.fullmatch(r"tutorial_slope_ch[234]\.sh3d", r["name"]):
            tutorials.append(r["name"])
    require(set(homes) == set(range(1, 21)), "Expected the twenty Sweet Home 3D examples")
    require(len(set(tutorials)) == 3, "Expected the three binary slope tutorials")
    routes = [f for r in homes.values() for f in r["stair_access"]]
    require(len(routes) == 17 and all(f["measured"] for f in routes), "Expected 17 measured stairs")
    require(sum(bool(f["blocked"]) for f in routes) == 1, "Unexpected stair obstruction")
    total, finishes = Counter(), Counter()
    for r in homes.values():
        require("legacy_error_mm" in r, f"Missing legacy record in {r['name']}")
        total.update(r["totals"])
        finishes.update(r["finishes"])
    for key, count in dict(placements=6064, models=6024, lamps=40, levels=60, walls=1047,
                           hidden_floors=23, voids=5, baseboards=818).items():
        require(total[key] == count, f"Gallery {key} {total[key]} differs from {count}")
    require(total["fitted"] + total["standalone"] == 474, "Missing doors or windows")
    for key, count in dict(images=2048, polished=1751, colours=1384, rotated=413,
                           fixtures=452, bulbs=451, diffusers=45, shafts=21, flights=16, treads=192, storeys=53,
                           invisible=384, default_size=167, transforms=77, trim_on_connectors=3).items():
        require(finishes[key] == count, f"Gallery {key} {finishes[key]} differs from {count}")
    print("20 homes + 3 tutorials", dict(total), dict(finishes))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", type=Path, help="Local .sh3d file or directory")
    parser.add_argument("--binary", type=Path, default=Path("target/release/open-home3d"))
    parser.add_argument("--gallery", action="store_true", help="Enforce public gallery counts")
    parser.add_argument("--report", type=Path, help="Write a new JSON report")
    args = parser.parse_args()
    files = sorted({f for p in args.paths
                    for f in (p.iterdir() if p.is_dir() else [p])
                    if f.is_file() and f.suffix.lower() == ".sh3d"})
    if not files:
        parser.error("No .sh3d files found")
    results, failures = [], []
    for path in files:
        try:
            r = test(args.binary, path, args.gallery)
        except (ValueError, KeyError, OSError, subprocess.TimeoutExpired,
                ET.ParseError, zipfile.BadZipFile) as exc:
            print("FAIL", path.name, str(exc), flush=True)
            failures.append(dict(name=path.name, error=str(exc)))
            continue
        results.append(r)
        print("PASS", path.name, r["totals"]["placements"], "placements,",
              "notices", len(r["warnings"]), flush=True)
    if args.report:
        with args.report.open("x") as f:
            json.dump(dict(results=results, failures=failures), f, indent=2)
            f.write("\n")
    if failures:
        raise SystemExit(f"{len(failures)} failed")
    if args.gallery:
        gallery(results)
    print(len(results), "archives,", sum("legacy_error_mm" in r for r in results), "paired reads")


if __name__ == "__main__":
    main()
