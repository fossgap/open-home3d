"""Shared synthetic homes for desktop and exported walkthrough probes."""
import zipfile


def service_lift(source):
    with zipfile.ZipFile(source, "w") as data:
        data.writestr("Home.xml", """<home name="Stairwell">
<level name="Ground" id="0" elevation="0" floorThickness="12" height="245"/>
<level name="Loft" id="1" elevation="260" floorThickness="15" height="230"/>
<room level="0" name="Hall">
<point x="0" y="0"/><point x="500" y="0"/><point x="500" y="420"/><point x="0" y="420"/>
</room>
<room level="1" name="Gallery">
<point x="0" y="0"/><point x="500" y="0"/><point x="500" y="420"/><point x="0" y="420"/>
</room>
<pieceOfFurniture name="Service lift" level="0" x="170" y="210" width="160" depth="200" height="310" modelMirrored="true" staircaseCutOutShape="M0,0 v1 h0.7 v-1 Z" />
</home>""")


def measured_stairs(source):
    """12 horizontal treads, a 900 mm newel and an under-stair chest."""
    faces = ["v -45 0 120", "v -45 330 -120", "v -44 330 -120", "f 1 2 3"]
    for k in range(12):
        h, z = (k + 1) * 20, 120 - k * 20
        faces.extend([f"v -45 {h} {z}", f"v 45 {h} {z}", f"v 45 {h} {z-20}",
                      f"v -45 {h} {z-20}", "f -4 -3 -2 -1"])
    with zipfile.ZipFile(source, "w") as data:
        data.writestr("flight.obj", "\n".join(faces))
        data.writestr("Home.xml", """<home name="Workshop loft">
<level name="Ground" id="a" elevation="0" floorThickness="12" height="230"/>
<level name="Loft" id="b" elevation="240" floorThickness="10" height="230"/>
<room level="a" name="Workshop">
<point x="0" y="0"/><point x="500" y="0"/><point x="500" y="600"/><point x="0" y="600"/>
</room>
<room level="b" name="Studio">
<point x="0" y="0"/><point x="500" y="0"/><point x="500" y="600"/><point x="0" y="600"/>
</room>
<pieceOfFurniture name="Loft access" level="a" model="flight.obj" modelMirrored="true" x="250" y="300" width="90" depth="240" height="330" staircaseCutOutShape="M0,0 v1 h1 v-1 Z" />
<pieceOfFurniture name="Chest" level="a" x="250" y="300" width="65" depth="24" height="70" />
</home>""")


def mapped_panel(source, dest):
    """Four differently sized images with an unambiguous colour split in the dark."""
    import hashlib
    import io
    import json
    from PIL import Image

    with zipfile.ZipFile(source) as archive:
        project = json.loads(archive.read("project.json"))
    level = project["levels"][0]
    panel = level["items"][0]
    level["rooms"] = []
    level["items"] = [panel]
    level["shots"] = [{"pose": {"eye": [0, .45, 1], "target": [0, .45, 0],
                                "fov": .83}, "cutaway": False}]
    project["sun"]["hour"] = 0

    with zipfile.ZipFile(dest, "w") as archive:
        def layer(name, w, h, left, right):
            image = Image.new("RGB", (w, h), left)
            image.paste(right, ((w+1)//2, 0, w, h))
            out = io.BytesIO()
            image.save(out, format="PNG")
            key = hashlib.sha256(out.getvalue()).hexdigest()
            project["assets"][key] = dict(name=name+".png", media="image/png",
                                          source=name, credit="Test", license="Owned")
            archive.writestr("assets/"+key, out.getvalue())
            return key

        panel.update(name="Panel", kind="block", angle=0, width=1600, depth=60, height=900)
        panel["surface"] = dict(
            color=[255]*3, finish="matte", repeat=[1600, 900],
            texture=layer("base", 13, 17, (20,)*3, (20,)*3),
            optics=dict(roughness=255, metallic=255),
            maps=dict(normal=layer("normal", 7, 3, (90, 128, 250), (164, 108, 248)),
                      orm=layer("orm", 23, 5, (255, 245, 0), (130, 120, 125)),
                      emissive=layer("glow", 32, 16, (0, 0, 255), (255, 0, 0))))
        archive.writestr("project.json", json.dumps(project))


def lamp_panel(source, dest):
    """The last light is behind the camera. Only it can turn this white panel red."""
    import json
    with zipfile.ZipFile(source) as archive:
        project = json.loads(archive.read("project.json"))
    level = project["levels"][0]
    panel = dict(level["items"][0], name="Panel", kind="block", pos=[0, 0],
                 width=1600, depth=60, height=900, elevation=0, angle=0, group=None,
                 surface=dict(color=[245]*3, finish="matte"))
    level.update(rooms=[], walls=[], notes=[], items=[panel],
                 shots=[{"pose": {"eye": [0, .45, .84], "target": [0, .45, 0],
                                  "fov": .83}, "cutaway": False}])
    project["levels"] = [level]
    project["sun"]["hour"] = 0
    for i in range(21):
        near = i == 20
        color = [255, 0, 0] if near else [0, 0, 255]
        bulbs = [dict(offset=[0, 0, .5], color=color)] if near else [
            dict(offset=[(x-8)/18, (z-1.5)/4, .5], color=color) for x in range(16) for z in range(4)]
        level["items"].append(dict(
            panel, id=project["next_id"], kind="track", name="Rail", width=1400, depth=160,
            height=120, pos=[0 if near else -60000+1800*i, 1100], elevation=390,
            lamp=dict(power=230, color=color), bulbs=bulbs))
        project["next_id"] += 1
    with zipfile.ZipFile(dest, "w") as archive:
        archive.writestr("project.json", json.dumps(project))
