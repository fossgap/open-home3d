// Scene layout matches gpu.rs. All world distances are in metres.
struct Pane {
    center: vec4f, // width in w
    normal: vec4f, // height in w
}
struct Camera {
    eye: vec4f,
    forward: vec4f,
    right: vec4f,
    up: vec4f,
    sun: vec4f,
    tint: vec4f,
    image: vec4u,   // width, height, samples, panorama/cutaway flags
    tile: vec4u,    // pixel offset, length, root, lamp records
    batch: vec4u,   // first sample, number of samples
    panes: array<Pane,16>,
}
struct Node {
    lo: vec3f,
    left: u32,
    hi: vec3f,
    right: u32,
}
struct Face {
    a: vec3f,
    part: u32,
    u: vec4f,
    v: vec4f,
}
struct Vertex {
    uv: vec2f,
    normal: u32,
    rgb: u32,
}
struct Material {
    map: vec3u,
    flags: u32,
    reflection: f32,
    roughness: f32,
    emitter: u32,
    relief: u32,
    emission: vec4f, // RGB radiance, ambient multiplier
    properties: vec4u, // ORM offset + extent, normal width
    glow: vec4u, // emissive offset + extent, normal height
}
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<storage, read> nodes: array<Node>;
@group(0) @binding(2) var<storage, read> faces: array<Face>;
@group(0) @binding(3) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(4) var<storage, read> paints: array<Material>;
@group(0) @binding(5) var<storage, read> pixels: array<u32>;
@group(0) @binding(6) var<storage, read_write> radiance: array<vec4f>;

const EPS = 0.00045;
const INVALID = 0xffffffffu;
const TAU = 6.28318530718;
struct Hit {
    face: u32,
    t: f32,
    uv: vec2f,
}
// mode 0 sees glass. Mode 1 collects diffuse bounces through panes.
// Shadow rays (2) only need a single blocker before the light.
fn trace_ray(eye:vec3f, dir:vec3f, limit:f32, mode:u32, lamp:u32) -> Hit {
    var hit=Hit(INVALID,limit,vec2f(0.0));
    let inv=select(vec3f(-1.0),vec3f(1.0),dir>=vec3f(0.0)) / max(abs(dir),vec3f(1e-12));
    // Nodes are in postorder. Descending visits the right subtree
    // immediately. A missed box jumps directly past both children.
    var cursor=cam.tile.z;
    while cursor!=INVALID {
        let node=nodes[cursor];
        cursor-=1u;
        let b0=(node.lo-eye)*inv;
        let b1=(node.hi-eye)*inv;
        let lo=min(b0,b1);
        let hi=max(b0,b1);
        let leaf=(node.left&0x80000000u)!=0u;
        if max(max(lo.x,lo.y),max(lo.z,0.0))>min(min(hi.x,hi.y),min(hi.z,hit.t)) {
            if !leaf {cursor=node.right;}
            continue;
        }
        if !leaf {continue;}
        let start=node.left&0x7fffffffu;
        for(var i=start;i<node.right;i+=1u) {
            let face=faces[i];
            let mat=paints[face.part];
            if (mat.flags&1u)==0u || (mode!=0u && (mat.flags&2u)!=0u) || (lamp!=0u && mat.emitter==lamp) {continue;}
            let h=cross(dir,face.v.xyz);
            let det=dot(face.u.xyz,h);
            if abs(det)<1e-9 {continue;}
            let delta=eye-face.a;
            let x=dot(delta,h)/det;
            if x<0.0 || x>1.0 {continue;}
            let q=cross(delta,face.u.xyz);
            let y=dot(dir,q)/det;
            if y<0.0 || x+y>1.0 {continue;}
            let t=dot(face.v.xyz,q)/det;
            if t>EPS && t<hit.t {
                hit=Hit(i,t,vec2f(x,y));
                if mode==2u {return hit;}
            }
        }
    }
    return hit;
}

var<private> seed:u32;
fn random() -> f32 {
    seed=seed*1664525u+1013904223u;
    return f32(seed>>8u)/16777216.0;
}
fn sphere() -> vec3f {
    let z=2.0*random()-1.0;
    let radius=sqrt(max(0.0,1.0-z*z));
    let a=random()*TAU;
    return vec3f(cos(a)*radius,sin(a)*radius,z);
}

fn linear(encoded:u32)->vec3f {
    return to_light(unpack4x8unorm(encoded).rgb);
}
fn to_light(c:vec3f)->vec3f {
    return c*(c*(c*0.305306+vec3f(0.682171))+vec3f(0.012523));
}
fn environment_sample(start:u32, ext:vec2u, ray:vec3f)->vec3f {
    let u=atan2(ray.x,-ray.z)/TAU+0.5-cam.eye.w;
    let v=acos(clamp(ray.y,-1.0,1.0))*2.0/TAU;
    let pad=0.5/f32(ext.y);
    return filtered(start,ext,vec2f(u,clamp(v,pad,1.0-pad)));
}
fn sky(ray:vec3f)->vec3f {
    if (cam.image.w&2u)!=0u {
        return mix(vec3f(0.017,0.026,0.055),vec3f(0.75,0.808,0.863),cam.sun.w);
    }
    let colour=environment_sample(0u,vec2u(2048u,1024u),ray);
    let glow=pow(max(0.0,dot(ray,cam.sun.xyz)),180.0)*1.6*clamp(cam.sun.y*15.0,0.0,1.0);
    return cam.tint.xyz*(to_light(colour)*cam.up.w+vec3f(1.0,0.78,0.52)*glow);
}
struct Surface {
    normal:vec3f,
    colour:vec3f,
}
fn filtered(start:u32, ext:vec2u, uv:vec2f)->vec3f {
    let point=fract(uv)*vec2f(ext)+vec2f(0.5);
    let at=min(vec2u(point),ext);
    let lo=select(at-vec2u(1),ext-vec2u(1),at==vec2u(0));
    let hi=select(at,vec2u(0),at==ext);
    let a=start+lo.y*ext.x;
    let b=start+hi.y*ext.x;
    let t=fract(point);
    let top=mix(unpack4x8unorm(pixels[a+lo.x]).xyz,unpack4x8unorm(pixels[a+hi.x]).xyz,t.x);
    let bottom=mix(unpack4x8unorm(pixels[b+lo.x]).xyz,unpack4x8unorm(pixels[b+hi.x]).xyz,t.x);
    return mix(top,bottom,t.y);
}
// The registered layers share UVs, not necessarily pixel dimensions.
// ORM is linear. An emissive colour map is decoded from sRGB.
fn material_at(hit:Hit)->Material {
    var m=paints[faces[hit.face].part];
    if m.properties.y==0u && m.glow.y==0u {return m;}
    let v=hit.face*3u;
    let uv=vertices[v].uv*(1.0-hit.uv.x-hit.uv.y)+vertices[v+1u].uv*hit.uv.x+vertices[v+2u].uv*hit.uv.y;
    if m.properties.y!=0u {
        let orm=filtered(m.properties.x,m.properties.yz,uv);
        let metal=u32(round(f32((m.flags>>8u)&255u)*orm.z));
        m.flags=(m.flags&0xffff00ffu)|(metal<<8u);
        m.emission.w=orm.x;
        m.roughness*=orm.y;
        let smoothness=1.0-m.roughness;
        m.reflection=0.27*smoothness*smoothness+f32(metal)/255.0*(0.2+0.38*smoothness);
    }
    if m.glow.y!=0u {
        m.emission*=vec4f(to_light(filtered(m.glow.x,m.glow.yz,uv)),1.0);
    }
    return m;
}
fn detail_normal(hit:Hit, n:vec3f, dir:vec3f, mat:Material)->vec3f {
    let a=vertices[hit.face*3u].uv;
    let b=vertices[hit.face*3u+1u].uv;
    let c=vertices[hit.face*3u+2u].uv;
    let st=b-a;
    let pq=c-a;
    let det=st.x*pq.y-st.y*pq.x;
    let u=faces[hit.face].u.xyz;
    let v=faces[hit.face].v.xyz;
    let tangent=(u*pq.y-v*st.y)*sign(det);
    let axis=tangent-n*dot(n,tangent);
    if abs(det)<=1e-12 || dot(axis,axis)<=1e-18 {return n;}
    let right=normalize(axis);
    let up=cross(n,right)*select(1.0,-1.0,dot(cross(u,v),n)*det<0.0);
    let uv=a*(1.0-hit.uv.x-hit.uv.y)+b*hit.uv.x+c*hit.uv.y;
    let local=filtered(mat.relief,vec2u(mat.properties.w,mat.glow.w),uv)*2.0-vec3f(1.0);
    let mapped=normalize(right*local.x+up*local.y+n*local.z);
    return select(n,mapped,dot(mapped,dir)< -0.001);
}
fn fetch(hit:Hit,dir:vec3f,mat:Material)->Surface {
    let a=vertices[hit.face*3u];
    let b=vertices[hit.face*3u+1u];
    let c=vertices[hit.face*3u+2u];
    let w=vec3f(1.0-hit.uv.x-hit.uv.y,hit.uv);
    var n=unpack4x8snorm(a.normal).xyz*w.x+unpack4x8snorm(b.normal).xyz*w.y+unpack4x8snorm(c.normal).xyz*w.z;
    if dot(n,n)<0.00001 {
        n=cross(faces[hit.face].u.xyz,faces[hit.face].v.xyz);
    }
    n=normalize(select(n,-n,dot(dir,n)>0.0));
    var colour=linear(a.rgb)*w.x+linear(b.rgb)*w.y+linear(c.rgb)*w.z;
    if mat.map.y!=0u {
        let uv=a.uv*w.x+b.uv*w.y+c.uv*w.z;
        colour*=to_light(filtered(mat.map.x,mat.map.yz,uv));
    }
    return Surface(n,colour);
}

// Finite lamps and a solar disc. Rough specular highlights use an isotropic
// GGX lobe with Schlick visibility and Fresnel, bounded by the source energy.
fn specular(n:vec3f,v:vec3f,l:vec3f,m:Material) -> f32 {
    if m.reflection==0.0 {return 0.0;}
    let h=normalize(l+v);
    let nh=clamp(dot(n,h),0.0,1.0);
    let nl=clamp(dot(n,l),0.0001,1.0);
    let nv=clamp(dot(n,v),0.0001,1.0);
    let a=max(0.06,m.roughness*m.roughness);
    let d=nh*nh*(a*a-1.0)+1.0;
    let distribution=a*a/(3.141593*d*d);
    let k=(m.roughness+1.0)*(m.roughness+1.0)*0.125;
    let visibility=0.25/((nv*(1.0-k)+k)*(nl*(1.0-k)+k));
    let f0=m.reflection*0.4;
    let fresnel=f0+(1.0-f0)*pow(clamp(1.0-dot(v,h),0.0,1.0),5.0);
    return min(1.8,distribution*visibility*fresnel)*nl;
}
fn tint(mat:Material,colour:vec3f)->vec3f {
    return mix(vec3f(1.0),colour,f32((mat.flags>>8u)&255u)/255.0);
}
fn reflectance(s:Surface,mat:Material,ray:vec3f,mirror:bool)->vec3f {
    if mirror {return vec3f(0.94);}
    if mat.reflection==0.0 {return vec3f(0.0);}
    let normal=mat.reflection*tint(mat,s.colour);
    let edge=pow(1.0-clamp(-dot(ray,s.normal),0.0,1.0),5.0)*(1.0-mat.roughness)*0.68;
    return mix(normal,vec3f(0.94),edge);
}
fn illuminate(point:vec3f,s:Surface,ray:vec3f,mat:Material,ambient:vec3f,primary:bool,weight:vec3f)->vec3f {
    let quality=cam.image.z>1u;
    var irradiance=ambient*mat.emission.w;
    var shine=vec3f(0.0);
    let day=cam.sun.w;
    let n=s.normal;
    // Use one shadow path for the sun and the local lights.
    for(var i=0u;i<=cam.tile.w;i+=1u) {
        var direction=cam.sun.xyz;
        var distance=3000.0;
        var energy=vec3f(1.0,0.67+0.24*cam.sun.y,0.42+0.38*cam.sun.y);
        var housing=0u;
        if i==0u {
            if day<=0.0 {continue;}
            if quality {direction=normalize(direction+sphere()*0.023);}
        } else {
            let lamp=nodes[cam.tile.z+i];
            if lamp.right==0u {
                // i is one-based. The loop increment resumes at the first
                // source after this block when the point misses its bounds.
                if any(point<lamp.lo)||any(point>lamp.hi) {i=lamp.left;}
                continue;
            }
            housing=lamp.right;
            var delta=lamp.lo-point;
            if quality {delta+=sphere()*bitcast<f32>(lamp.left);}
            distance=length(delta);
            if distance<0.002 || distance>=5.0 {continue;}
            direction=delta/distance;
            let falloff=1.0-distance*0.2;
            energy=lamp.hi*(1.6-day*0.79)*falloff*falloff/(0.32+distance*distance);
        }
        let cosine=dot(direction,n);
        if cosine<=0.0 {continue;}
        if trace_ray(point,direction,distance-EPS,2u,housing).face!=INVALID {continue;}
        if primary && mat.reflection>0.0 {
            if quality {
                shine+=energy*specular(n,-ray,direction,mat);
            } else if i==0u {
                shine+=energy*pow(max(dot(reflect(ray,n),direction),0.0),64.0)*0.46*mat.reflection;
            }
        }
        irradiance+=energy*cosine*select(1.0,1.62*day,i==0u);
    }
    var result=s.colour*irradiance+mat.emission.xyz;
    if (mat.flags&8u)!=0u && primary && quality {
        let grazing=1.0-clamp(-dot(ray,n),0.0,1.0);
        result+=(vec3f(0.3)+s.colour*0.7)*irradiance*grazing*grazing*grazing*0.26;
    }
    return result*(vec3f(1.0)-weight)+shine*tint(mat,s.colour);
}
struct Ray {
    origin:vec3f,
    dir:vec3f,
    weight:vec3f,
}
struct Probe {
    pos: vec4f,
    normal: vec4f,
    light: vec4f,
}
@group(0) @binding(7) var<storage, read_write> probes: array<Probe>;
fn project(uv:vec2f)->vec3f {
    if (cam.image.w&1u)!=0u {
        let theta=(uv.x-0.5)*TAU+cam.forward.w;
        let phi=(0.5-uv.y)*TAU*0.5;
        return vec3f(sin(theta)*cos(phi),sin(phi),-cos(theta)*cos(phi));
    }
    return normalize(cam.forward.xyz+cam.right.xyz*(2.0*uv.x-1.0)+cam.up.xyz*(1.0-2.0*uv.y));
}
fn grid_size()->vec2u {
    return (cam.image.xy+vec2u(5u))/6u;
}
// Resolve coplanar illumination and fill narrow concave junctions.
fn gather(uv:vec2f,pos:vec3f,n:vec3f,span:i32,offset:u32) -> vec4f {
    let grid=grid_size();
    let f=uv*vec2f(grid)-vec2f(0.5);
    let centre=vec2i(floor(f));
    let scale=1.0/f32((span+1)*(span+1));
    var total=vec4f(0.0);
    for(var y=max(centre.y-span,0);y<=min(centre.y+span+1,i32(grid.y)-1);y+=1) {
        for(var x=centre.x-span;x<=centre.x+span+1;x+=1) {
            var col=x;
            if (cam.image.w&1u)!=0u {
                col=(x+i32(grid.x))%i32(grid.x);
            }
            if col<0 || col>=i32(grid.x) {continue;}
            let delta=f-vec2f(f32(x),f32(y));
            let spatial=1.0-dot(delta,delta)*scale;
            if spatial<=0.0 {continue;}
            let q=probes[offset+u32(y)*grid.x+u32(col)];
            let cos_n=dot(q.normal.xyz,n);
            let diff=pos-q.pos.xyz;
            if cos_n<0.83 {
                let d=dot(diff,diff);
                if cos_n>=-0.15 && d<0.0081 && q.normal.w>0.0 &&
                    dot(n,diff)<0.015 && dot(q.normal.xyz,diff)>-0.015 {
                    let w=spatial*spatial*(1.0-d/0.0081)*(0.26+0.21*cos_n);
                    total+=vec4f(q.light.xyz*(1.0+0.16*(n.y-q.normal.y)),1.0)*w;
                }
                continue;
            }
            let plane=max(abs(dot(n,diff)),abs(dot(q.normal.xyz,diff)));
            if plane>=0.025 || dot(diff,diff)>0.36 {continue;}
            let w=spatial*spatial*(1.0-plane*40.0)*pow(cos_n,8.0);
            total+=vec4f(q.light.xyz,1.0)*w;
        }
    }
    return vec4f(total.xyz/max(total.w,0.0001),total.w);
}
fn cosine_ray(n:vec3f,r2:f32,angle:f32)->vec3f {
    let tangent=normalize(cross(n,select(vec3f(0.0,1.0,0.0),vec3f(0.0,0.0,1.0),abs(n.y)>0.92)));
    let bitangent=cross(n,tangent);
    let theta=angle*TAU;
    return (tangent*cos(theta)+bitangent*sin(theta))*sqrt(r2)+n*sqrt(max(0.0,1.0-r2));
}
fn skylight(d:vec3f)->vec3f {
    let incoming=environment_sample(2048u*1024u,vec2u(256u,128u),d);
    return cam.tint.xyz*vec3f(0.88,0.95,1.0)*(3.4+d.y*1.65)*incoming*(cam.up.w*(255.0/128.0));
}
fn across(p:Pane)->vec3f {
    return vec3f(-p.normal.z,0.0,p.normal.x);
}
// Balance in solid angle measure. As in daylight.rs, the hemisphere
// proposal is the only one that accounts for surface hits.
fn sky_sample(origin:vec3f,n:vec3f,d:vec3f,ratio:f32)->vec3f {
    let cosine=dot(n,d);
    if cosine<=0.0 {return vec3f(0.0);}
    var area_pdf=0.0;
    for(var i=0u;i<u32(cam.tint.w);i+=1u) {
        let p=cam.panes[i];
        let nd=dot(d,p.normal.xyz);
        if abs(nd)<1e-6 {continue;}
        let delta=origin-p.center.xyz;
        let t=-dot(delta,p.normal.xyz)/nd;
        if t<EPS {continue;}
        let at=delta+d*t;
        if abs(dot(at,across(p)))<=p.center.w*0.5 && abs(at.y)<=p.normal.w*0.5 {
            area_pdf+=t*t/(p.center.w*p.normal.w*abs(nd));
        }
    }
    let balance=cosine/(cosine+3.14159265*ratio*area_pdf/max(cam.tint.w,1.0));
    return skylight(d)*balance;
}
fn window_sample(origin:vec3f,n:vec3f,ratio:f32)->vec3f {
    if cam.tint.w==0.0 {return vec3f(0.0);}
    let p=cam.panes[u32(random()*cam.tint.w)];
    let x=(random()-0.5)*p.center.w;
    let y=(random()-0.5)*p.normal.w;
    let delta=p.center.xyz-origin+across(p)*x+vec3f(0.0,y,0.0);
    if dot(n,delta)<=0.0 {return vec3f(0.0);}
    let d=normalize(delta);
    if trace_ray(origin,d,5000.0,2u,0u).face!=INVALID {return vec3f(0.0);}
    return sky_sample(origin,n,d,ratio);
}
fn sky_fill(n:vec3f)->vec3f {
    return mix(vec3f(0.115,0.135,0.21),vec3f(0.75,0.79,0.86),cam.sun.w)*(0.81+n.y*0.19);
}
fn second_bounce(origin:vec3f,n:vec3f)->vec3f {
    let d=normalize(n+sphere());
    let hit=trace_ray(origin,d,5000.0,1u,0u);
    if hit.face==INVALID {return skylight(d);}
    let m=material_at(hit);
    let surface=fetch(hit,d,m);
    let point=origin+d*hit.t+3.0*EPS*surface.normal;
    let fill=sky_fill(surface.normal)*0.56;
    return illuminate(point,surface,d,m,fill,false,vec3f(0.0));
}
fn diffuse_probe(index:u32) {
    let grid=grid_size();
    let uv=(vec2f(vec2u(index%grid.x,index/grid.x))+vec2f(0.5))/vec2f(grid);
    let count=grid.x*grid.y;
    if cam.batch.z==2u {
        var current=probes[index];
        if current.normal.w>0.0 {
            let average=gather(uv,current.pos.xyz,current.normal.xyz,4,0u);
            if average.w>0.001 {current.light=average;}
        }
        probes[index+count]=current;
        return;
    }
    let dir=project(uv);
    var current:Probe;
    if cam.batch.x==0u {
        let hit=trace_ray(cam.eye.xyz,dir,5000.0,0u,0u);
        if hit.face!=INVALID {
            let material=paints[faces[hit.face].part];
            if (material.flags&2u)==0u {
                let surface=fetch(hit,dir,material);
                current.pos=vec4f(cam.eye.xyz+dir*hit.t,1.0);
                current.normal=vec4f(surface.normal,1.0);
            }
        }
    } else {current=probes[index];}
    if current.normal.w>0.0 {
        let n=current.normal.xyz;
        let origin=current.pos.xyz+n*(3.0*EPS);
        seed=index*0x7f4a7c15u;
        let phase=random();
        let base_seed=seed;
        let extra=cam.batch.w/3u;
        let ratio=f32(extra)/f32(cam.batch.w);
        var sum=current.light.xyz;
        for(var j=cam.batch.x;j<cam.batch.x+cam.batch.y;j+=1u) {
            let r2=(f32(j)+0.5)/f32(cam.batch.w);
            let d=cosine_ray(n,r2,phase+f32(j)*0.618034);
            seed=base_seed^(j*0x85ebca6bu);
            let indirect=trace_ray(origin,d,5000.0,1u,0u);
            var incoming=vec3f(0.0);
            if indirect.face==INVALID {
                incoming=sky_sample(origin,n,d,ratio);
            } else {
                let m=material_at(indirect);
                let surface=fetch(indirect,d,m);
                let pt=origin+d*indirect.t+3.0*EPS*surface.normal;
                let incoming2=second_bounce(pt,surface.normal);
                let fill=sky_fill(surface.normal)*0.16+min(incoming2,vec3f(5.2))*0.84;
                incoming=illuminate(pt,surface,d,m,fill,false,vec3f(0.0));
            }
            sum+=min(incoming,vec3f(5.2));
            if j<extra {sum+=window_sample(origin,n,ratio);}
        }
        if cam.batch.x+cam.batch.y==cam.batch.w {sum/=f32(cam.batch.w);}
        current.light=vec4f(sum,0.0);
    }
    probes[index]=current;
}
fn integrate(direction:vec3f,uv:vec2f,disk:vec2f)->vec3f {
    var ray=Ray(cam.eye.xyz,direction,vec3f(1.0));
    var second:Ray;
    var pending=false;
    var total=vec3f(0.0);
    var depth=0u;
    // At most a camera path through three panes, one specular reflection
    // plus the separately computed diffuse grid. Loop state avoids shader recursion.
    for(var step=0u;step<9u;step+=1u) {
        let hit=trace_ray(ray.origin,ray.dir,5000.0,0u,0u);
        if hit.face==INVALID {
            let exposure=select(1.0,1.0+0.44*cam.sun.w,depth>0u && (cam.image.w&2u)==0u);
            total+=ray.weight*sky(ray.dir)*exposure;
        } else {
            let mat=material_at(hit);
            var s=fetch(hit,ray.dir,mat);
            let macro_normal=s.normal;
            let mirror=faces[hit.face].u.w>0.5;
            if depth==0u && mat.relief!=0u && cam.image.z>1u && !mirror {
                s.normal=detail_normal(hit,s.normal,ray.dir,mat);
            }
            let n=s.normal;
            let pos=ray.origin+ray.dir*hit.t;
            let origin=pos+3.0*EPS*macro_normal;
            var reflected=reflect(ray.dir,n);
            if dot(reflected,macro_normal)<=0.0 {reflected=reflect(ray.dir,macro_normal);}
            if (mat.flags&2u)!=0u {
                if depth<3u {
                    let fresnel=0.09+0.7*pow(clamp(1.0+dot(ray.dir,n),0.0,1.0),5.0);
                    if depth==0u {
                        second=Ray(origin,reflected,ray.weight*fresnel);
                        pending=true;
                    } else {total+=ray.weight*sky(reflected)*fresnel;}
                    ray.origin=pos+ray.dir*0.012;
                    ray.weight*=vec3f(0.84,0.93,0.98)*(1.0-fresnel);
                    depth+=1u;
                    continue;
                }
                total+=ray.weight*sky(ray.dir);
            } else {
                let primary=depth==0u;
                var ambient=sky_fill(n);
                let bounce=primary && cam.image.z>=4u && (cam.image.w&2u)==0u;
                var attenuation=vec3f(1.0);
                if primary && cam.image.z>1u {
                    let hemi=cosine_ray(macro_normal,disk.x,disk.y);
                    let contact=trace_ray(origin,hemi,0.94,0u,0u);
                    if contact.face!=INVALID && (paints[faces[contact.face].part].flags&2u)==0u {
                        let other=linear(vertices[contact.face*3u].rgb);
                        attenuation-=(vec3f(1.0)-other*0.45)*max(0.0,1.0-contact.t/0.94)*0.72;
                    }
                }
                if bounce {
                    let grid=grid_size();
                    let indirect=gather(uv,pos,macro_normal,1,grid.x*grid.y);
                    if indirect.w>0.001 {
                        ambient=ambient*0.14+indirect.xyz*1.08;
                    }
                }
                ambient*=attenuation;
                let weight=select(vec3f(0.0),reflectance(s,mat,ray.dir,mirror),primary);
                total+=ray.weight*illuminate(origin,s,ray.dir,mat,ambient,primary,weight);
                if primary && (mirror || mat.reflection>0.0) {
                    var r=reflected;
                    if cam.image.z>1u && !mirror {
                        let scattered=normalize(r+sphere()*mat.roughness*mat.roughness);
                        r=select(r,scattered,dot(macro_normal,scattered)>0.0);
                    }
                    second=Ray(origin,r,ray.weight*weight);
                    pending=true;
                }

            }
        }
        if !pending {break;}
        pending=false;
        ray=second;
        depth=1u;
    }
    return total;
}

@compute @workgroup_size(64)
fn trace_pixels(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=cam.tile.y {return;}
    let pixel=id.x+cam.tile.x;
    if cam.batch.z!=0u {diffuse_probe(pixel);return;}
    let p=vec2f(vec2u(pixel%cam.image.x,pixel/cam.image.x));
    var sum=vec3f(0.0);
    if cam.batch.x!=0u {sum=radiance[id.x].rgb;}
    seed=((pixel*0x9e3779b9u)^0x81d0a6ceu)^0x9af8aafdu;
    let angle=random();
    let radius=random();
    for(var s=cam.batch.x;s<cam.batch.x+cam.batch.y;s+=1u) {
        seed=((pixel*0x9e3779b9u)^0x81d0a6ceu)^(s*0x85ebca6bu);
        var jitter=vec2f(0.5);
        if cam.image.z>1u {
            jitter.x=(f32(s)+random())/f32(cam.image.z);
            jitter.y=fract(f32(s)*0.618034+random()*0.32);
        }
        let uv=(p+jitter)/vec2f(cam.image.xy);
        let disk=vec2f((f32(s)+radius)/f32(cam.image.z),angle+f32(s)*0.618034);
        sum+=integrate(project(uv),uv,disk);
    }
    radiance[id.x]=vec4f(sum,1.0);
}
