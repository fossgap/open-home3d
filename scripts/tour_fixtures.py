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
