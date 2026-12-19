#!/usr/bin/env python3
"""Exercise WebGL on a distribution Firefox build with an offline test profile.

Use test-viewer.py to generate the fixtures and test both Playwright drivers.
This additional check uses real X11 keyboard events and reads the renderer,
coordinates and level from a temporary copy through its window title.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import time

root = Path(sys.argv[1]).resolve()
if "OH3D_FIREFOX_X11" not in os.environ:
    env = os.environ.copy()
    for key in ["DISPLAY","DBUS_SESSION_BUS_ADDRESS","WAYLAND_DISPLAY","WAYLAND_SOCKET"]:
        env.pop(key, None)
    env.update(OH3D_FIREFOX_X11="1")
    sys.exit(sp.call(["xvfb-run", "-a", "-s", "-screen 0 1440x900x24 -nolisten tcp",
                      sys.executable, *sys.argv], env=env))

# The probe reports state without changing the model or input handlers.
PROBE = """
<script>
const statusView=document.querySelector('#view');
function publish(){
  const walk=document.querySelector('#walk').getBoundingClientRect();
  const state=[
    statusView.dataset.renderer?.replace(' ','')||'loading',
    statusView.dataset.floor||'0',statusView.dataset.position||'-',
    Math.round(walk.x+walk.width/2),Math.round(outerHeight-innerHeight+walk.y+walk.height/2)];
  document.title='HomeTour '+state.join(' ');
}
setInterval(publish,90);publish();
</script>"""
firefox = os.environ.get("FIREFOX_ESR") or shutil.which("firefox-esr") or "firefox"
print(sp.check_output([firefox,"--version"],text=True).strip(),flush=True)


def x(*args):
    return sp.check_output(["xdotool", *map(str,args)], text=True, timeout=10).strip()


def check(name, base):
    profile = base / "profile"
    profile.mkdir()
    env = os.environ.copy()
    env.update(HOME=str(base), XDG_CONFIG_HOME=str(base), XDG_CACHE_HOME=str(base),
               XDG_RUNTIME_DIR=str(base), DBUS_SESSION_BUS_ADDRESS="unix:path="+str(base / "no-bus"),
               MOZ_NO_REMOTE="1", MOZ_DISABLE_AUTO_SAFE_MODE="1")
    options = {
        "webgl.force-enabled":True, "network.proxy.type":1, "network.proxy.http":"127.0.0.1",
        "network.proxy.http_port":9, "network.proxy.ssl":"127.0.0.1", "network.proxy.ssl_port":9,
        "network.trr.mode":5, "browser.shell.checkDefaultBrowser":False,
        "browser.startup.homepage_override.mstone":"ignore", "datareporting.policy.dataSubmissionEnabled":False,
        "toolkit.telemetry.enabled":False, "browser.tabs.warnOnClose":False,
        "browser.startup.page":0, "browser.aboutwelcome.enabled":False,
    }
    (profile / "user.js").write_text("".join(
        f'user_pref("{k}", {json.dumps(v)});\n' for k,v in options.items()))
    page = base / "tour.html"
    page.write_text((root / (name+".html")).read_text().replace("</body>", PROBE+"</body>"))
    app = sp.Popen([firefox,"--offline","--no-remote","--profile",profile,page.as_uri()],
                   env=env,stdout=sp.DEVNULL,stderr=sp.DEVNULL)
    try:
        window = sp.check_output(["xdotool","search","--sync","--onlyvisible","--name","^HomeTour "],
                                 text=True, timeout=25).splitlines()[0]
        x("windowsize",window,1280,800,"windowfocus",window)
        time.sleep(1)

        def until(predicate):
            end = time.monotonic() + 22
            while time.monotonic() < end:
                state = x("getwindowname",window).split()
                if len(state)>=6 and state[1]=="WebGL2" and predicate(state):
                    return state
                time.sleep(.15)
            raise AssertionError((name,state))

        def shot(mode):
            time.sleep(.45)
            sp.run(["import","-window",window,root/(name+"-esr-"+mode+".png")], check=True, timeout=10)

        initial=until(lambda s: s[3]=="-")
        shot("orbit")
        x("mousemove","--window",window,initial[4],initial[5],"click",1)
        first=until(lambda s: s[3]!="-")
        x("keydown","w")
        try:
            if name=="rooms":
                assert 0.2<float(first[3].split(",")[0])<3.9
                end=until(lambda s: float(s[3].split(",")[0])>6.95)
                assert float(end[3].split(",")[0])<=7.03
            else:
                end=until(lambda s: s[2]=="1")
        finally:
            x("keyup","w")
        shot("walk")
        print(name, initial[1], "from",first[3],"to",end[3],"on floor",end[2],flush=True)
    finally:
        app.terminate()
        app.wait(timeout=12)


for example in ("rooms","duplex"):
    with tempfile.TemporaryDirectory() as tmp:
        check(example,Path(tmp))
