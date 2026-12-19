#!/usr/bin/env python3
"""Compare exported WebGL and Canvas views at the same camera and resolution."""
import argparse
import io
import os
from pathlib import Path
import statistics
from PIL import Image, ImageChops, ImageStat
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("directory",type=Path)
parser.add_argument("--browser",choices=["chromium","firefox"],default="chromium")
parser.add_argument("--frames",type=int,default=30)
args = parser.parse_args()
root = args.directory.resolve()


def test(browser, software):
    page = browser.new_page(offline=True, viewport={"width":1200,"height":780})
    errors = []
    page.on("pageerror", lambda e:errors.append(str(e)))
    if software:
        page.add_init_script("""const real = HTMLCanvasElement.prototype.getContext;
            HTMLCanvasElement.prototype.getContext = function(kind,...args) {
              return kind === 'webgl2' ? null : real.call(this,kind,...args);
            }""")
    # Inspect the actual source passed to the visible canvas, including on key release.
    page.add_init_script("""const drawImage = CanvasRenderingContext2D.prototype.drawImage;
      window.frameSizes = [];
      CanvasRenderingContext2D.prototype.drawImage = function(source,...args) {
        if(this.canvas.id==='view') frameSizes.push([source.width,source.height]);
        return drawImage.call(this,source,...args);
      }""")
    page.goto((root/"alder.html").as_uri())
    canvas=page.locator("#view[data-renderer]")
    canvas.wait_for(timeout=20000)
    name=canvas.get_attribute("data-renderer")
    if software:
        assert name=="Canvas"
    images=[]
    for mode in ("orbit","walk"):
        if mode=="walk":
            page.locator("#walk").click()
            page.locator("#view[data-position]").wait_for()
        page.wait_for_timeout(650)
        img=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
        img.save(root/f"compare-{args.browser}-{name}-{mode}.png")
        images.append(img)
    page.evaluate("window.frameSizes=[]")
    page.keyboard.down("w")
    try:
        samples=page.evaluate("""n=>new Promise(resolve=>{
          const times=[];let last;
          function frame(){
            const t=performance.now();
            if(last)times.push(t-last);
            if(times.length===n){resolve(times);return}
            last=t;requestAnimationFrame(frame);
          }
          requestAnimationFrame(frame);
        })""",args.frames)
    finally:
        page.keyboard.up("w")
    page.wait_for_timeout(700)
    if name=="Canvas":
        sizes=page.evaluate("window.frameSizes")
        viewport=canvas.evaluate("view=>[view.width,view.height]")
        assert len(sizes)>=2 and sizes[-1]==viewport,sizes
        assert min(w*h for w,h in sizes)<=440000,sizes
    assert not errors,errors
    print(args.browser,name,"Walk",round(1000/statistics.mean(samples),2),"fps",
          round(statistics.median(samples),1),"ms median",round(sorted(samples)[int(.95*len(samples))],1),"ms p95",flush=True)
    page.close()
    return images, name


with sync_playwright() as pw:
    config={"headless":False}
    if args.browser=="chromium":
        config.update(executable_path=os.environ.get("CHROMIUM_BIN"),
            args=["--enable-unsafe-swiftshader", "--disable-background-networking"])
    else:
        config.update(executable_path=os.environ.get("FIREFOX_BIN"),
                      firefox_user_prefs={"webgl.force-enabled":True})
    browser=getattr(pw,args.browser).launch(**config)
    try:
        primary,name=test(browser,False)
        if name=="WebGL 2":
            software,_=test(browser,True)
            for mode,a,b in zip(("orbit","walk"),primary,software):
                assert a.size==b.size
                assert max(ImageStat.Stat(a).stddev)>25 and max(ImageStat.Stat(b).stddev)>25
                delta=ImageStat.Stat(ImageChops.difference(a,b))
                print(mode,"mean absolute channel difference",[round(d,2) for d in delta.mean],flush=True)
                assert max(delta.mean)<10
    finally:
        browser.close()
