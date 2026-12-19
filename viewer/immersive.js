// Optional WebXR mode for the self-contained tour. No polyfill, device
// identifiers, tracking logs or external runtime are part of the export.
function enableImmersive(gl){
  const button=byId('vr'),message=byId('vrMessage');
  message.querySelector('button').onclick=()=>message.hidden=true;
  function notify(text){
    message.querySelector('span').textContent=text;
    message.hidden=false;
  }
  // An XR-compatible context can be backed by a different adapter. Recreate
  // textures, buffers and programs from the embedded scene after any switch.
  let rebuilding=null,resume;
  view.addEventListener('webglcontextlost',event=>{
    event.preventDefault();
    drawing=null;
    rebuilding=new Promise(resolve=>{resume=resolve});
    view.dataset.renderer='Restoring';
    notify('Restoring the 3D view…');
  });
  view.addEventListener('webglcontextrestored',async()=>{
    const done=resume;
    try{
      const renderer=await createRenderer(gl);
      if(done!==resume)return;
      drawing=renderer;message.hidden=true;
      view.dataset.renderer='WebGL 2';request();
    }catch{
      notify('Could not restore 3D graphics. Reopen this file to try again.');
      if(immersive)immersive.end().catch(()=>{});
    }finally{
      if(done===resume)rebuilding=null;
      done?.();
    }
  });
  if(!window.isSecureContext||!navigator.xr||!window.XRWebGLLayer||!gl.makeXRCompatible)return;

  let starting=false;
  async function check(){
    let supported=false;
    try{supported=await navigator.xr.isSessionSupported('immersive-vr')}catch{}
    if(immersive||starting)return;
    button.hidden=byId('vrHint').hidden=!supported;
    document.querySelector('header').classList.toggle('xr',supported);
  }
  navigator.xr.addEventListener('devicechange',check);
  check();
  button.onclick=async()=>{
    if(starting)return;
    if(immersive){
      try{await immersive.end()}catch{notify('Use the headset controls to exit VR.')}
      return;
    }
    message.hidden=true;
    starting=button.disabled=true;
    let session=null;
    try{
      // requestSession must run in the user's click handler.
      session=await navigator.xr.requestSession('immersive-vr',{optionalFeatures:['local-floor']});
      immersive=session;
      if(frame){cancelAnimationFrame(frame);frame=0}
      keys.clear();
      session.addEventListener('end',()=>{
        if(immersive!==session)return;
        immersive=null;
        button.textContent='Enter VR';button.setAttribute('aria-pressed','false');
        button.disabled=starting=false;
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
        gl.disable(gl.SCISSOR_TEST);keys.clear();request();
      },{once:true});
      await gl.makeXRCompatible();
      if(rebuilding)await rebuilding;
      if(immersive!==session)return;
      if(!drawing||gl.isContextLost())throw Error('Graphics unavailable');
      const layer=new XRWebGLLayer(session,gl,{alpha:false,depth:true,antialias:true});
      session.updateRenderState({baseLayer:layer,depthNear:.035,depthFar:1500});
      let space,floor=true;
      try{space=await session.requestReferenceSpace('local-floor')}
      catch{space=await session.requestReferenceSpace('local');floor=false}
      if(immersive!==session)return;
      setMode(true);feet=ground();
      button.textContent='Exit VR';button.setAttribute('aria-pressed','true');
      play(session,space,floor);
    }catch{
      if(session&&immersive===session){
        try{await session.end()}catch{immersive=null;request()}
      }
      notify('VR could not start. Check your headset and browser permissions. You can still explore in Walk.');
    }finally{
      button.disabled=starting=false;
    }
  };

  function play(session,space,floor){
    let lastHead=null,anchor=0,heightOffset=0,time=0,snapReady=true,takeStep=false,stopped=false;
    const recenter=()=>{lastHead=null;time=0;takeStep=false};
    session.addEventListener('visibilitychange',recenter);
    space.addEventListener('reset',recenter);
    session.addEventListener('select',()=>{if(session.visibilityState==='visible')takeStep=true});
    function rotate(v){
      return [cos(anchor)*v[0]-sin(anchor)*v[2],v[1],sin(anchor)*v[0]+cos(anchor)*v[2]];
    }
    function advance(dx,dz){
      const count=max(1,Math.ceil(hypot(dx,dz)/.04));
      for(let i=0;i<count;i++){step(dx/count,0);step(0,dz/count)}
    }
    function render(t,frame){
      if(session!==immersive)return;
      try{
        const layer=session.renderState.baseLayer;
        if(!drawing||!layer||session.visibilityState!=='visible'){recenter();return}
        const pose=frame.getViewerPose(space);
        if(!pose){recenter();return}
        const m=pose.transform.matrix,head=[m[12],m[13],m[14]];
        const yaw=Math.atan2(-m[8],m[10]);
        if(!lastHead){
          anchor=heading-yaw;
          heightOffset=floor?0:1.6-head[1];
          lastHead=head;
        }
        const dt=time?limit((t-time)*.001,0,.1):0;time=t;
        const delta=rotate(dir(head,lastHead));lastHead=head;
        // A runtime recenter must not move the visitor through a partition.
        if(hypot(delta[0],delta[2])<.6)advance(delta[0],delta[2]);
        let x=0,z=0,turn=0;
        for(const source of session.inputSources){
          const pad=source.gamepad;
          if(!pad||pad.mapping!=='xr-standard')continue;
          const i=pad.axes.length>=4?2:0;
          if(source.handedness==='right')turn=pad.axes[i]||0;
          else {x=pad.axes[i]||0;z=-(pad.axes[i+1]||0)}
        }
        if(abs(turn)<.35)snapReady=true;
        if(snapReady&&abs(turn)>.7){
          anchor+=Math.sign(turn)*Math.PI/6;snapReady=false;
        }
        heading=anchor+yaw;look=Math.asin(limit(-m[9],-1,1));
        const amount=hypot(x,z);
        const scale=amount>.18?min(1,(amount-.18)/.82)*dt*1.35/amount:0;
        const f=z*scale+(takeStep ? .35 : 0),r=x*scale;takeStep=false;
        if(f||r)advance(sin(heading)*f+cos(heading)*r,-cos(heading)*f+sin(heading)*r);
        feet=ground();
        const origin=[position[0],feet+heightOffset+head[1],position[1]];
        const selected=parts.filter(p=>neighbours.has(p.floor));
        for(const lens of pose.views){
          const a=lens.transform.matrix;
          const camera={
            eye:add(origin,rotate(dir([a[12],a[13],a[14]],head))),
            right:rotate([a[0],a[1],a[2]]),up:rotate([a[4],a[5],a[6]]),
            forward:rotate([-a[8],-a[9],-a[10]]),
            projection:lens.projectionMatrix
          };
          const viewport=layer.getViewport(lens);
          if(viewport)drawing(camera,selected,{viewport,framebuffer:layer.framebuffer});
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
      }catch{
        stopped=true;
        notify('VR rendering stopped. Return to Walk to continue exploring.');
        session.end().catch(()=>{});
        return;
      }finally{
        if(!stopped&&session===immersive)session.requestAnimationFrame(render);
      }
    }
    session.requestAnimationFrame(render);
  }
}
