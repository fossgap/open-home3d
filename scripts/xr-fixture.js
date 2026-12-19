// Test-only adapter for Playwright. Keep the tour, shaders, navigator and
// depth testing real. Emulate only the browser's hardware-facing WebXR API.
(()=>{
  const api=window.xrTest={
    supported:true,denied:false,hasFloor:true,tracking:true,time:100,
    translation:[0,1.64,0],left:[0,0,0,0],right:[0,0,0,0],
    yaw:0,requests:0,submitted:0,
  };
  const names=new WeakMap(),gl2=WebGL2RenderingContext.prototype;
  const get=gl2.getUniformLocation,set=gl2.uniform3fv,project=gl2.uniformMatrix4fv;
  gl2.getUniformLocation=function(p,k){
    const value=get.call(this,p,k);
    if(value)names.set(value,k);
    return value;
  };
  gl2.uniform3fv=function(loc,value,...args){
    if(names.get(loc)==='eye')api.eyes.push(Array.from(value));
    return set.call(this,loc,value,...args);
  };
  gl2.uniformMatrix4fv=function(loc,t,value,...args){
    if(names.get(loc)==='projection')api.offsets.push(value[8]);
    return project.call(this,loc,t,value,...args);
  };
  api.eyes=[];api.offsets=[];
  gl2.makeXRCompatible=async function(){api.gl=this};
  const system=new EventTarget();
  system.isSessionSupported=async mode=>api.supported && mode==='immersive-vr';
  system.requestSession=async(mode,options)=>{
    api.requests++;
    if(api.denied)throw new DOMException('Denied','NotAllowedError');
    if(mode!=='immersive-vr'||!options.optionalFeatures.includes('local-floor'))throw Error('wrong mode');
    const session=api.session=new EventTarget();
    session.visibilityState='visible';
    session.updateRenderState=state=>session.renderState=state;
    session.requestReferenceSpace=async name=>{
      if(name==='local-floor'&&!api.hasFloor)throw Error('No floor');
      api.space=name;return api.reference=new EventTarget();
    };
    session.inputSources=['left','right'].map(handedness=>({handedness,
      gamepad:{mapping:'xr-standard',axes:api[handedness]}}));
    session.requestAnimationFrame=callback=>api.callback=callback;
    session.end=async()=>{api.callback=null;session.dispatchEvent(new Event('end'))};
    return session;
  };
  Object.defineProperty(navigator,'xr',{value:system});
  api.support=state=>{api.supported=state;system.dispatchEvent(new Event('devicechange'))};
  const width=192,height=192;
  window.XRWebGLLayer=class {
    constructor(session,gl){
      const texture=gl.createTexture(),depth=gl.createRenderbuffer();
      gl.bindTexture(gl.TEXTURE_2D,texture);
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,2*width,height,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
      gl.bindRenderbuffer(gl.RENDERBUFFER,depth);
      gl.renderbufferStorage(gl.RENDERBUFFER,gl.DEPTH_COMPONENT24,2*width,height);
      this.framebuffer=gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER,this.framebuffer);
      gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,texture,0);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.RENDERBUFFER,depth);
      if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)throw Error('incomplete target');
      gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    }
    getViewport(lens){api.submitted++;return {x:lens.eye==='left'?0:width,y:0,width,height}}
  };
  function transform(side=0){
    const [x,y,z]=api.translation,s=Math.sin(api.yaw),c=Math.cos(api.yaw);
    return {matrix:new Float32Array([c,0,s,0, 0,1,0,0, -s,0,c,0, x+.032*side*c,y,z+.032*side*s,1])};
  }
  api.pose=()=>!api.tracking?null:{transform:transform(),views:[-1,1].map(side=>({
    eye:side<0?'left':'right',transform:transform(side),
    projectionMatrix:new Float32Array([1,0,0,0, 0,1,0,0, side*.12,.02,-1.0001,-1, 0,0,-.07,0])
  }))};
  api.render=(n=1)=>{
    for(let i=0;i<n;i++){
      api.time+=100;api.eyes=[];api.offsets=[];
      const cb=api.callback;api.callback=null;
      cb(api.time,{getViewerPose:api.pose});
    }
    return {eyes:api.eyes,offsets:api.offsets,submitted:api.submitted,space:api.space};
  };
  api.pixels=()=>{
    const gl=api.gl,pixels=new Uint8Array(2*width*height*4);
    gl.bindFramebuffer(gl.FRAMEBUFFER,api.session.renderState.baseLayer.framebuffer);
    gl.readPixels(0,0,width*2,height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    const colors=[new Set(),new Set()];
    let difference=0;
    for(let y=0;y<height;y++)for(let x=0;x<width;x++){
      const left=(y*width*2+x)*4,right=left+width*4;
      for(let j=0;j<3;j++)difference+=Math.abs(pixels[left+j]-pixels[right+j]);
      [left,right].forEach((i,side)=>colors[side].add(65536*pixels[i]+256*pixels[i+1]+pixels[i+2]));
    }
    return {colors:colors.map(c=>c.size),difference:difference/width/height/3,error:gl.getError()};
  };
})();
