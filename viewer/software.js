// The CPU renderer receives the exact same GLB vertex bytes as WebGL. The
// embedded module owns its scratch buffers. Reacquire memory after every
// allocation because growing WebAssembly memory invalidates existing views.
async function software(scenery){
  const raster=(await WebAssembly.instantiate(decode('@RASTER@'))).instance.exports;
  const target=view.getContext('2d',{alpha:false});
  const canvas=document.createElement('canvas'),g=canvas.getContext('2d',{alpha:false});
  const decodeCanvas=document.createElement('canvas');
  const decoder=decodeCanvas.getContext('2d',{willReadFrequently:true});
  let imageIndex=0;
  function upload(bitmap,maxSize,filter=false){
    const scale=min(1,maxSize/max(bitmap.width,bitmap.height));
    const w=decodeCanvas.width=max(1,Math.round(bitmap.width*scale));
    const h=decodeCanvas.height=max(1,Math.round(bitmap.height*scale));
    decoder.drawImage(bitmap,0,0,w,h);
    const offset=raster.image(w,h,filter);
    if(!offset)throw Error('Image exceeds the software renderer limit.');
    new Uint8Array(raster.memory.buffer,offset,w*h*4).set(decoder.getImageData(0,0,w,h).data);
    return imageIndex++;
  }
  const sky=upload(scenery,2048,true);
  for(const {contact} of tour.floors){
    if(contact)contact.software=upload(contact.bitmap,1024);
  }
  // Limit the decoded texture set for large user catalogues. The GLB still
  // contains the full embedded material for the accelerated viewer.
  const images=[];
  const maxSize=limit(Math.floor(Math.sqrt(32000000/max(1,model.images?.length||0))),64,2048);
  for(const image of model.images||[]){
    const v=model.bufferViews[image.bufferView],bytes=bin.subarray(v.byteOffset,v.byteOffset+v.byteLength);
    const bitmap=await createImageBitmap(new Blob([bytes],{type:image.mimeType}));
    try{images.push(upload(bitmap,maxSize,true))}finally{bitmap.close()}
  }
  const count=parts.reduce((sum,p)=>sum+p.count,0),offset=raster.vertices(count);
  if(!offset)throw Error('The model is too large for the software renderer.');
  let at=0;
  parts.forEach((p,index)=>{
    const bytes=bin.subarray(p.offset,p.offset+36*p.count);
    new Uint8Array(raster.memory.buffer,offset+at*36,bytes.length).set(bytes);
    raster.part(at,p.count,images[p.image]??-1,p.gloss,p.glass,images[p.relief]??-1,...p.emission,p.metal,images[p.properties]??-1,images[p.glow]??-1);
    p.software=index;at+=p.count;
  });
  raster.prepare(...tour.sun,sky,...tour.skyTint);
  let current,budget=210000,interval=0;
  return (c,selected)=>{
    if(current!==meta){
      current=meta;
      const map=meta.contact;
      raster.floor_view(...center,span*.79+1.5,meta.y,map?.software??-1,
                        ...(map?[...map.origin,...map.size]:[0,0,0,0]));
      if(meta.lightTree.length){
        const address=raster.lamps(meta.lightTree.length);
        if(!address)throw Error('Too many light sources on this floor.');
        const lights=new Float32Array(raster.memory.buffer,address,8*meta.lightTree.length);
        meta.lightTree.forEach((entry,i)=>lights.set(entry,i*8));
      }
    }
    const moving=interacting||keys.size>0;
    const started=performance.now();
    const ratio=min(1,1232/view.width,900/view.height,
                    moving?Math.sqrt(budget/(view.width*view.height)):1);
    const w=Math.ceil(view.width*ratio),h=Math.ceil(view.height*ratio);
    if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}
    const list=raster.visible(selected.length);
    const visible=new Uint32Array(raster.memory.buffer,list,selected.length);
    for(let i=0;i<selected.length;i++)visible[i]=selected[i].software;
    raster.camera(...c.eye,...c.right,...c.up,...c.forward,c.angle,walking||!!(shot&&!shot.cutaway),moving);
    const pixels=raster.draw(w,h);
    if(!pixels)throw Error('The view exceeds the software renderer limit.');
    const data=new Uint8ClampedArray(raster.memory.buffer,pixels,w*h*4);
    g.putImageData(new ImageData(data,w,h),0,0);
    target.drawImage(canvas,0,0,view.width,view.height);
    // Reduce work on slower machines only during motion. Accumulate several
    // frames between steps so the canvas does not resize on every event.
    if(moving){
      interval=interval*.72+(performance.now()-started)*.28;
      if(interval>30&&budget>105000){budget=max(105000,budget*.7);interval=23}
      else if(interval>0&&interval<16&&budget<430000&&ratio<1){
        budget=min(430000,budget*1.25);interval=23;
      }
    }else interval=23;
  };
}
