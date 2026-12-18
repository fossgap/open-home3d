// Scene layout matches gpu.rs. All world distances are in metres.
struct Lamp {
    position: vec4f,
    radiance: vec4f,
}
struct Camera {
    eye: vec4f,
    forward: vec4f,
    right: vec4f,
    up: vec4f,
    sun: vec4f,
    tint: vec4f,
    image: vec4u,   // width, height, samples, panorama/cutaway flags
    tile: vec4u,    // pixel offset, length, root, number of lamps
    batch: vec4u,   // first sample, number of samples
    lamps: array<Lamp,24>,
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
    pad: u32,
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
    let c=unpack4x8unorm(encoded).rgb;
    return c*(c*(c*0.305306+vec3f(0.682171))+vec3f(0.012523));
}
fn sky(ray:vec3f)->vec3f {
    if (cam.image.w&2u)!=0u {
        return mix(vec3f(0.017,0.026,0.055),vec3f(0.75,0.808,0.863),cam.sun.w);
    }
    let u=atan2(ray.x,-ray.z)/TAU+0.5;
    let v=acos(clamp(ray.y,-1.0,1.0))*2.0/TAU;
    let index=min(u32(v*1024.0),1023u)*2048u+(u32(u*2048.0)%2048u);
    let glow=pow(max(0.0,dot(ray,cam.sun.xyz)),180.0)*1.6*clamp(cam.sun.y*15.0,0.0,1.0);
    return cam.tint.xyz*(linear(pixels[index])+vec3f(1.0,0.78,0.52)*glow);
}
struct Surface {
    normal:vec3f,
    colour:vec3f,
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
        let uv=fract(a.uv*w.x+b.uv*w.y+c.uv*w.z);
        let coord=min(vec2u(uv*vec2f(mat.map.yz)),mat.map.yz-vec2u(1));
        colour*=linear(pixels[mat.map.x+coord.x+coord.y*mat.map.y]);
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
fn illuminate(point:vec3f,s:Surface,ray:vec3f,mat:Material,ambient:vec3f,primary:bool)->vec3f {
    let quality=cam.image.z>1u;
    var irradiance=ambient;
    var shine=vec3f(0.0);
    let day=cam.sun.w;
    let n=s.normal;
    // Use one shadow path for the sun and the local lights.
    for(var i=0u;i<=cam.tile.w;i+=1u) {
        var direction=cam.sun.xyz;
        var distance=3000.0;
        var energy=vec3f(1.0,0.67+0.24*cam.sun.y,0.42+0.38*cam.sun.y);
        if i==0u {
            if day<=0.0 {continue;}
            if quality {direction=normalize(direction+sphere()*0.023);}
        } else {
            let lamp=cam.lamps[i-1u];
            var delta=lamp.position.xyz-point;
            if quality {delta+=sphere()*lamp.position.w;}
            distance=length(delta);
            if distance<0.002 || distance>=5.0 {continue;}
            direction=delta/distance;
            let falloff=1.0-distance*0.2;
            energy=lamp.radiance.xyz*(1.6-day*0.79)*falloff*falloff/(0.32+distance*distance);
        }
        let cosine=dot(direction,n);
        if cosine<=0.0 {continue;}
        if trace_ray(point,direction,distance-EPS,2u,i).face!=INVALID {continue;}
        if primary && mat.reflection>0.0 {
            if quality {
                shine+=energy*specular(n,-ray,direction,mat);
            } else if i==0u {
                shine+=energy*pow(max(dot(reflect(ray,n),direction),0.0),64.0)*0.46*mat.reflection;
            }
        }
        irradiance+=energy*cosine*select(1.0,1.12*day,i==0u);
    }
    var result=s.colour*irradiance;
    if (mat.flags&4u)!=0u && s.colour.x>0.68 {
        result+=s.colour*vec3f(1.0,0.78,0.45)*0.75;
    }
    return result*select(1.0,1.0-mat.reflection,primary)+shine;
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
// A sample contributes only to nearby, nearly coplanar receivers.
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
            if cos_n<0.83 {continue;}
            let diff=pos-q.pos.xyz;
            let plane=max(abs(dot(n,diff)),abs(dot(q.normal.xyz,diff)));
            if plane>=0.025 || dot(diff,diff)>0.36 {continue;}
            let w=spatial*spatial*(1.0-plane*40.0)*pow(cos_n,8.0);
            total+=vec4f(q.light.xyz,1.0)*w;
        }
    }
    return vec4f(total.xyz/max(total.w,0.0001),total.w);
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
        let tangent=normalize(cross(n,select(vec3f(0.0,1.0,0.0),vec3f(0.0,0.0,1.0),abs(n.y)>0.92)));
        let bitangent=cross(n,tangent);
        seed=index*0x7f4a7c15u;
        let phase=random();
        seed^=cam.batch.x*0x85ebca6bu;
        var sum=current.light.xyz;
        for(var j=cam.batch.x;j<cam.batch.x+cam.batch.y;j+=1u) {
            let r2=(f32(j)+0.5)/f32(cam.batch.w);
            let theta=(phase+f32(j)*0.618034)*TAU;
            let d=(tangent*cos(theta)+bitangent*sin(theta))*sqrt(r2)+n*sqrt(1.0-r2);
            let indirect=trace_ray(origin,d,5000.0,1u,0u);
            var incoming=cam.tint.xyz*vec3f(0.90,0.96,1.0)*(1.65+d.y*0.85);
            if indirect.face!=INVALID {
                let m=paints[faces[indirect.face].part];
                let surface=fetch(indirect,d,m);
                let pt=origin+d*indirect.t+3.0*EPS*surface.normal;
                let ambient=mix(vec3f(0.115,0.135,0.21),vec3f(0.75,0.79,0.86),cam.sun.w)*(0.81+surface.normal.y*0.19);
                incoming=illuminate(pt,surface,d,m,ambient,false);
            }
            sum+=min(incoming,vec3f(2.5))/f32(cam.batch.w);
        }
        current.light=vec4f(sum,0.0);
    }
    probes[index]=current;
}
fn integrate(direction:vec3f,uv:vec2f)->vec3f {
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
            total+=ray.weight*sky(ray.dir);
        } else {
            let mat=paints[faces[hit.face].part];
            let s=fetch(hit,ray.dir,mat);
            let n=s.normal;
            let pos=ray.origin+ray.dir*hit.t;
            let origin=pos+3.0*EPS*n;
            let reflected=reflect(ray.dir,n);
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
                var ambient=mix(vec3f(0.115,0.135,0.21),vec3f(0.75,0.79,0.86),cam.sun.w)*(0.81+n.y*0.19);
                let bounce=primary && cam.image.z>=4u && (cam.image.w&2u)==0u;
                var attenuation=vec3f(1.0);
                if primary && cam.image.z>1u {
                    let hemi=normalize(n+sphere());
                    let contact=trace_ray(origin,hemi,1.15,0u,0u);
                    if contact.face!=INVALID && (paints[faces[contact.face].part].flags&2u)==0u {
                        let other=linear(vertices[contact.face*3u].rgb);
                        attenuation-=(vec3f(1.0)-other*0.45)*max(0.0,1.0-contact.t/1.15)*0.52;
                    }
                }
                if bounce {
                    let grid=grid_size();
                    let indirect=gather(uv,pos,n,1,grid.x*grid.y);
                    if indirect.w>0.001 {
                        ambient=ambient*0.43+indirect.xyz*0.85;
                    }
                }
                ambient*=attenuation;
                total+=ray.weight*illuminate(origin,s,ray.dir,mat,ambient,primary);
                if primary && mat.reflection>0.0 {
                    var r=reflected;
                    if cam.image.z>1u && mat.reflection<0.9 {
                        let scattered=normalize(r+sphere()*mat.roughness*mat.roughness);
                        r=select(r,scattered,dot(n,scattered)>0.0);
                    }
                    second=Ray(origin,r,ray.weight*mat.reflection);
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
    for(var s=cam.batch.x;s<cam.batch.x+cam.batch.y;s+=1u) {
        seed=((pixel*0x9e3779b9u)^0x81d0a6ceu)^(s*0x85ebca6bu);
        var jitter=vec2f(0.5);
        if cam.image.z>1u {
            jitter.x=(f32(s)+random())/f32(cam.image.z);
            jitter.y=fract(f32(s)*0.618034+random()*0.32);
        }
        let uv=(p+jitter)/vec2f(cam.image.xy);
        sum+=integrate(project(uv),uv);
    }
    radiance[id.x]=vec4f(sum,1.0);
}
