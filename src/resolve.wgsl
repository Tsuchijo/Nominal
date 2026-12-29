// Evens out what trace.wgsl has found, and gives it its colors.
struct View {
    eye: vec4f, forward: vec4f, right: vec4f, up: vec4f,
    sun: vec4f, // direction and manual exposure
    basis_x:vec4f, basis_y:vec4f, basis_z:vec4f,
    ship:vec4f, // position in metres
    pod:array<vec4f,4>, // end Z, light, pack, connection
    link:array<vec4f,4>,
    frame: vec4f, // dimensions, history length, lamps
}
@group(0) @binding(0) var<uniform> cam: View;
@group(0) @binding(1) var<storage,read> history:array<vec4f>;
@group(0) @binding(2) var<storage,read_write> output_pixels:array<u32>;
fn noise(n:f32)->f32{return fract(sin(n*12.9898)*43758.547);}
// Bilateral reconstruction restricted to equal material, face and solar visibility.
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id:vec3u){
    if(any(id.xy>=vec2u(cam.frame.xy))){return;}
    let i=id.x+id.y*u32(cam.frame.x);
    let center=history[i];
    var sum=center.rgb;
    var weight=1.;
    if(center.a!=0. && center.a<256.){
        let radius=select(3,2,cam.frame.z>40.);
        for(var y=-radius;y<=radius;y++){
            for(var x=-radius;x<=radius;x++){
                let p=vec2i(id.xy)+vec2i(x,y);
                if(any(p<vec2i(0))||any(p>=vec2i(cam.frame.xy))){continue;}
                let other=history[u32(p.x)+u32(p.y)*u32(cam.frame.x)];
                if(other.a==center.a){
                    let w=1./(1.+.22*f32(x*x+y*y));
                    sum+=other.rgb*w;weight+=w;
                }
            }
        }
    }
    // Sparse lens scatter kernel in linear light.
    var halo=vec3f(0.);
    let scale=cam.frame.x/960.;
    for(var k=0;k<16;k++){
        let a=f32(k)*2.39996;
        let r=scale*(1.+f32(k*k)*.080);
        let q=vec2i(id.xy)+vec2i(round(r*vec2f(cos(a),sin(a))));
        if(all(q>=vec2i(0))&&all(q<vec2i(cam.frame.xy))){
            let c=history[u32(q.x)+u32(q.y)*u32(cam.frame.x)].rgb;
            halo+=min(max(c-.9,vec3f(0)),vec3f(7.));
        }
    }
    let x=(sum/weight+halo*.00074)*cam.sun.w;
    let mapped=clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),vec3f(0),vec3f(1));
    let srgb=select(mapped*12.92,1.055*pow(mapped,vec3f(1./2.4))-.055,mapped>vec3f(.0031308));
    // display.wgsl has the rest: it works in pixels of the window. It cannot see this
    // glow, which goes along for the screens that it draws again.
    let glow=sqrt(clamp(dot(halo,vec3f(.3,.6,.1))*.0074,0.,1.));
    output_pixels[i]=pack4x8unorm(vec4f(srgb,glow));
}
