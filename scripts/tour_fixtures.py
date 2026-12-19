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
