#!/usr/bin/env python3
"""Round-trip a furnished home and optionally validate exports with Assimp and XML schemas."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess as sp
import tempfile
from xml.etree import ElementTree as ET
import zipfile


def schemas(root):
    if not root:
        return lambda *_: None
    from lxml import etree

    class Local(etree.Resolver):
        def resolve(self, url, pubid, context):
            name = root / url.split("/")[-1]
            if name.is_file():
                return self.resolve_filename(str(name), context)
            raise IOError(url)
    parser = etree.XMLParser(no_network=True, resolve_entities=False)
    parser.resolvers.add(Local())
    readers = {ext: etree.XMLSchema(etree.parse(str(root / path), parser))
               for ext, path in [(".kml", "ogckml22.xsd"), (".dae", "collada_schema_1_4_1.xsd")]}

    def validate(file):
        doc = etree.fromstring(file.read_bytes(), parser)
        readers[file.suffix].assertValid(doc)
    return validate


def inspect_mesh(file):
    output = sp.check_output(["assimp", "info", file.resolve(), "-r"], text=True, timeout=90)
    faces = int(re.search(r"^Faces:\s+(\d+)", output, re.M)[1])

    def point(label):
        coords = re.search(rf"^{label} point\s+\(([^)]+)\)", output, re.M)[1]
        return tuple(float(x) for x in coords.split())

    textures = set(re.findall(r"T\d{7}\.PNG", output, re.I))
    return faces, point("Minimum"), point("Maximum"), textures


def collada(file, validate):
    validate(file)
    tree = ET.parse(file)
    images = {i.text for i in tree.findall(".//{*}image/{*}init_from")}
    assert all((file.parent / name).is_file() for name in images)
    unit = tree.find("{*}asset/{*}unit")
    assert float(unit.get("meter")) == 1
    assert tree.find("{*}asset/{*}up_axis").text == "Z_UP"
    faces = 0
    for part in tree.findall(".//{*}triangles"):
        count = int(part.get("count"))
        assert len(part.find("{*}p").text.split()) == 3 * count
        faces += count
    return faces, images


def check(args, root):
    def run(*cmd):
        return sp.check_output([args.binary, *cmd], timeout=180, text=True)
    file = root / "Home.oh3d"
    run("example", file)
    original = file.read_bytes()
    run("export", file, root / "Home.json")
    sun = json.loads((root / "Home.json").read_bytes())["sun"]
    validate = schemas(args.schemas)
    expected = None
    scene_faces = 0
    for ext in ["glb", "dae", "3ds", "dae.zip", "3ds.zip", "kmz"]:
        output = root / f"Home.{ext}"
        dest = root / f"Imported {ext}.oh3d"
        run("export", file, output, "--all")
        models = [output]
        textures = set()
        if ext == "glb":
            data = output.read_bytes()
            length, name = struct.unpack_from("<I4s", data, 12)
            assert name == b"JSON"
            doc = json.loads(data[20:20+length])
            scene_faces = sum(doc["accessors"][p["attributes"]["POSITION"]]["count"] // 3
                              for m in doc["meshes"] for p in m["primitives"])
            assert scene_faces > 21845, "Choose a home that crosses one KML model"
        elif ext.endswith("zip") or ext == "kmz":
            folder = root / ext
            with zipfile.ZipFile(output) as z:
                assert len(z.namelist()) == len(set(z.namelist()))
                assert all(not Path(name).is_absolute() and ".." not in Path(name).parts for name in z.namelist())
                z.extractall(folder)
            textures = {p.name for p in folder.rglob("*.PNG")}
            assert textures
            if ext == "kmz":
                kml = folder / "doc.kml"
                validate(kml)
                doc = ET.parse(kml)
                models = [folder / h.text for h in doc.findall(".//{*}Model/{*}Link/{*}href")]
                assert len(models) > 1
                for loc in doc.findall(".//{*}Location"):
                    assert float(loc.find("{*}latitude").text) == float(loc.find("{*}longitude").text) == 0.
                located = root / "With location.kmz"
                run("export", file, located, "--location")
                with zipfile.ZipFile(located) as z:
                    model = ET.fromstring(z.read("doc.kml"))
                    for name in ["latitude", "longitude"]:
                        assert {float(n.text) for n in model.findall(".//{*}"+name)} == {
                            sun[name]}
            else:
                models = [folder / ("scene.dae" if ext == "dae.zip" else "SCENE.3DS")]
        if models[0].suffix == ".dae":
            parts = [collada(m, validate) for m in models]
            assert sum(n for n, _ in parts) == scene_faces
            assert set.union(*(maps for _, maps in parts)) == textures
            if ext == "kmz":
                assert all(n <= 21845 for n, _ in parts)
        if args.assimp:
            info = [inspect_mesh(m) for m in models]
            assert sum(row[0] for row in info) == scene_faces
            if ext != "glb":
                assert set.union(*(row[3] for row in info)) == textures
            bounds = [fn(row[index][axis] for row in info)
                      for index, fn in [(1, min), (2, max)] for axis in range(3)]
            if ext == "glb":
                reference = bounds
            assert max(abs(x - y) for x, y in zip(bounds, reference)) < .00002, (ext, bounds, reference)
        report = json.loads(run("model", output, dest))
        if expected is None:
            expected = report["size_mm"]
        assert report["size_mm"] == expected, (ext, report)
        digest = hashlib.sha256(output.read_bytes()).hexdigest()
        with zipfile.ZipFile(dest) as z:
            p = json.loads(z.read("project.json"))
            source, = p["levels"][0]["items"]
            assert source["model"] == digest
            assert z.read("assets/" + digest) == output.read_bytes()
            assert [source[k] for k in ("width", "depth", "height")] == expected
            if textures:
                assert "assets/" + source["surface"]["texture"] in z.namelist()
        output.rename(root / f"Moved.{ext}")
        run("check", dest)
        print(f"{ext:9} {scene_faces} triangles, {len(textures)} external maps, {expected} mm", flush=True)

    source = root / "In centimetres.obj"
    source.write_text("v 0 0 0\nv 120 0 0\nv 0 33 0\nv 0 0 84\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n")
    result = json.loads(run("model", source, root / "Measured.oh3d", "--unit", "cm", "--up", "z"))
    assert result["size_mm"] == [1200, 330, 840]
    result = json.loads(run("model", source, root / "Override.oh3d", "--size", "318,211,97"))
    assert result["size_mm"] == [318, 211, 97]
    for cmd in [
        ("export", file, root / "Bad.dae", "--location"),
        ("model", source, root / "Bad.oh3d", "--unit", "m"),
        ("model", source, root / "Bad.oh3d", "--unit", "mm", "--size", "1,2,3"),
        ("model", source, file, "--unit", "cm"),
    ]:
        proc = sp.run([args.binary, *cmd], capture_output=True, timeout=20)
        assert proc.returncode != 0 and b"panicked" not in proc.stderr, cmd
    assert not list(root.glob("Bad.*"))
    assert file.read_bytes() == original
    print("Source files, explicit units, orientation, dimensions and overwrite protection passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", type=Path, default=Path("target/release/open-home3d"))
    parser.add_argument("--assimp", action="store_true", help="Compare Assimp mesh bounds, counts and texture references")
    parser.add_argument("--schemas", type=Path, help="Local COLLADA 1.4.1 and OGC KML 2.2 schemas with their imports")
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    with tempfile.TemporaryDirectory() as work:
        check(args, Path(work))
