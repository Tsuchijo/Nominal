// Evens out what trace.wgsl has found, and gives it its colors.
struct View {
    eye: vec4f, forward: vec4f, right: vec4f, up: vec4f,
    sun: vec4f, // direction and manual exposure
    basis_x:vec4f, basis_y:vec4f, basis_z:vec4f,
    ship:vec4f, // position in metres
    pod:array<vec4f,4>, // end Z, light, pack, connection
    fleet:vec4f,
    frame: vec4f, // dimensions, history length, lamps
}
@group(0) @binding(0) var<uniform> cam: View;
@group(0) @binding(1) var<storage,read> history:array<vec2u>;
fn seen_at(k:u32)->vec4f{let a=history[k];return vec4f(unpack2x16float(a.x),unpack2x16float(a.y));}
@group(0) @binding(2) var<storage,read_write> output_pixels:array<u32>;
@group(0) @binding(4) var<storage,read> kept:array<vec4u>;
@group(0) @binding(5) var<storage,read> fogs:array<vec4f>;
struct Fog {over:vec4f,bend:vec2f}
// From four looks to every pixel, without those that end at something else.
fn fog_at(id:vec2u)->Fog{
    // The first that there is no room for says whether there is any at all.
    if(fogs[arrayLength(&fogs)-1u].x==0.){return Fog(vec4f(0.,0.,0.,1.),vec2f(0.));}
    let wide=(u32(cam.frame.x)+1u)/2u;let tall=(u32(cam.frame.y)+1u)/2u;
    let p=(vec2f(id)-.5)*.5;let i=vec2i(floor(p));let f=fract(p);
    let own=kept[id.x+id.y*u32(cam.frame.x)];
    let far=1./max(select(bitcast<f32>(own.x),1e6,(own.z&65535u)==0u),1.);
    var out:Fog;var all=0.;
    for(var k=0;k<4;k++){
        let o=vec2i(k&1,k>>1u);
        let q=vec2u(clamp(i+o,vec2i(0),vec2i(i32(wide),i32(tall))-1));
        let n=2u*(q.x+q.y*wide);let more=fogs[n+1u];
        let w=mix(1.-f,f,vec2f(o));
        let apart=abs(1./max(more.w,1.)-far)/max(far,1e-5);
        let m=(w.x*w.y+.002)/(.03+min(apart,30.));
        out.over+=fogs[n]*m;out.bend+=more.xy*m;all+=m;
    }
    out.over/=all;out.bend/=all;
    return out;
}
// The glow of bright things is soft, so it is made at a quarter of the size: first the
// picture that small, and then the glow.
@group(0) @binding(6) var<storage,read_write> halos:array<vec4f>;
fn quarter()->vec2u{return (vec2u(cam.frame.xy)+3u)/4u;}
@compute @workgroup_size(8,8)
fn shrink(@builtin(global_invocation_id) id:vec3u){
    let size=quarter();
    if(any(id.xy>=size)){return;}
    var sum=vec3f(0.);
    for(var k=0u;k<4u;k++){
        let p=min(id.xy*4u+vec2u(k,(k*2u)%5u+k/3u*2u),vec2u(cam.frame.xy)-1u);
        sum+=min(max(seen_at(p.x+p.y*u32(cam.frame.x)).rgb-.9,vec3f(0.)),vec3f(7.));
    }
    halos[id.x+id.y*size.x]=vec4f(sum*.25,0.);
}
// Sparse lens scatter kernel in linear light.
@compute @workgroup_size(8,8)
fn spread(@builtin(global_invocation_id) id:vec3u){
    let size=quarter();
    if(any(id.xy>=size)){return;}
    var sum=vec3f(0.);let scale=cam.frame.x/3840.;
    for(var k=0;k<16;k++){
        let a=f32(k)*2.39996;
        let q=vec2i(id.xy)+vec2i(round(scale*(1.+f32(k*k)*.080)*vec2f(cos(a),sin(a))));
        if(all(q>=vec2i(0))&&all(q<vec2i(size))){sum+=halos[u32(q.x)+u32(q.y)*size.x].rgb;}
    }
    halos[size.x*size.y+id.x+id.y*size.x]=vec4f(sum,0.);
}
fn halo_at(p:vec2f)->vec3f{
    let size=quarter();
    let q=clamp(p*.25-.5,vec2f(0.),vec2f(size)-1.001);let i=vec2u(q);let f=fract(q);
    let k=size.x*size.y+i.x+i.y*size.x;
    return mix(mix(halos[k].rgb,halos[k+1u].rgb,f.x),mix(halos[k+size.x].rgb,halos[k+size.x+1u].rgb,f.x),f.y);
}
fn noise(n:f32)->f32{return fract(sin(n*12.9898)*43758.547);}
// Bilateral reconstruction restricted to equal material, face and solar visibility.
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id:vec3u){
    if(any(id.xy>=vec2u(cam.frame.xy))){return;}
    let fog=fog_at(id.xy);
    var from_=vec2i(id.xy);
    if(any(abs(fog.bend)>vec2f(1e-4))){from_=clamp(from_-vec2i(round(fog.bend*cam.frame.y)),vec2i(0),vec2i(cam.frame.xy)-1);}
    let own=id.x+id.y*u32(cam.frame.x);
    let i=u32(from_.x)+u32(from_.y)*u32(cam.frame.x);
    let center=seen_at(i);
    var sum=center.rgb;
    var weight=1.;
    let radius=select(3,2,cam.frame.z>40.);
    if(radius>0&&center.a>0. && center.a<256.){
        for(var y=-radius;y<=radius;y++){
            for(var x=-radius;x<=radius;x++){
                let p=from_+vec2i(x,y);
                if(any(p<vec2i(0))||any(p>=vec2i(cam.frame.xy))){continue;}
                let other=seen_at(u32(p.x)+u32(p.y)*u32(cam.frame.x));
                if(other.a==center.a){
                    let w=1./(1.+.22*f32(x*x+y*y));
                    sum+=other.rgb*w;weight+=w;
                }
            }
        }
    }
    let halo=halo_at(vec2f(id.xy)+.5);
    var world_=(sum/weight+halo*.00074)*cam.sun.w;
    let x=world_*fog.over.a+fog.over.rgb*cam.sun.w;
    let mapped=clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),vec3f(0),vec3f(1));
    let srgb=select(mapped*12.92,1.055*pow(mapped,vec3f(1./2.4))-.055,mapped>vec3f(.0031308));
    // display.wgsl has the rest: it works in pixels of the window. It cannot see this
    // glow, which goes along for the screens that it draws again.
    let glow=sqrt(clamp(dot(halo,vec3f(.3,.6,.1))*.0074,0.,1.));
    // Whether there is a text here goes along as well.
    let text=(u32(glow*127.+.5)<<25u)|select(0u,1u<<24u,seen_at(own).a<0.);
    output_pixels[own]=(pack4x8unorm(vec4f(srgb,0.))&0xffffffu)|text;
}
