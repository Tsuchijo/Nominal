// Shared camera and output for the window and offscreen captures.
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
@group(0) @binding(3) var<storage,read> hud:array<u32>;
struct Leak { at:vec4f, look:vec4f } // cell and opening radius, severity and in plain view
struct Leaks { info:vec4f, list:array<Leak,8>, // count, seconds, unused and lack of air
    marks:vec4f, mark:array<vec4f,8>, arc:vec4f, // count; place, kind, size or angle; welding arc
    // People seen through walls: how many bars, corners of the picture they are in,
    // then both ends of each bar, its radii, whose it is, and whether they are hostile.
    // Next to the first count is one of lines around what point defense covers. Those
    // have two ends each, and how bright they are. Over 1 is a turret with a lock.
    seen:vec4f, clip:array<vec4f,2>, bone:array<vec4f,120>, line:array<vec4f,224>, light:array<vec4f,56> }
@group(0) @binding(4) var<uniform> leaks:Leaks;
fn noise(n:f32)->f32{return fract(sin(n*12.9898)*43758.547);}
// Leak vision. A bright rim around each hole, with rings and streaks running into
// it the way the air does. The middle stays clear so the hole can still be seen.
fn leak_vision(p:vec2u,rgb:vec3f)->vec3f{
    var col=rgb;
    let uv=(2.*(vec2f(p)+.5)-cam.frame.xy)/cam.frame.y;
    let time=leaks.info.y;
    for(var i=0u;i<u32(leaks.info.x);i++){
        let leak=leaks.list[i];
        let to=leak.at.xyz-cam.eye.xyz;
        let depth=dot(to,cam.forward.xyz);
        if(depth<1.){continue;}
        let zoom=1./(depth*cam.forward.w);
        let q=uv-vec2f(dot(to,cam.right.xyz),-dot(to,cam.up.xyz))*zoom;
        // Never too small to notice from across the ship.
        let hole=max((leak.at.w+1.)*zoom,.022);
        let reach=clamp(hole*1.4,.09,.42);
        let r=length(q);
        let s=(r-hole)/reach;
        if(s<-.5||s>1.){continue;}
        let bad=leak.look.x;
        let open=leak.look.y>.5;
        let tint=mix(vec3f(1.,.68,.12),vec3f(1.,.13,.07),smoothstep(0.,.67,bad));
        let fade=(1.-max(s,0.))*(1.-max(s,0.));
        let pulse=.8+.2*sin(time*(4.+5.*bad));
        let angle=atan2(q.y,q.x);
        // Behind a wall the rim is dashed and there is no flow.
        let dash=select(step(.45,fract(angle*1.9098593+time*.15)),1.,open);
        let width=max(.0045,3./cam.frame.y);
        var ink=exp(-pow((r-hole)/width,2.))*dash*pulse;
        if(s>0.&&open){
            let ring=pow(.5+.5*cos(6.2831853*(s*2.6+time*(.9+.9*bad))),10.);
            let lane=(angle+3.1415927)*7.6394373; // 48 lanes
            let n=noise(floor(lane)+f32(i)*61.);
            let run=fract(s*1.3+time*(.9+.8*n+bad)+n*7.);
            let side=1.-smoothstep(.12,.42,abs(fract(lane)-.5));
            let streak=side*smoothstep(.55,1.,1.-run)*step(.35,n);
            ink+=fade*(.10+.42*ring+.75*streak);
        }else if(s>0.){
            ink+=fade*.16*pulse;
        }
        col=mix(col,tint,clamp(ink*select(.6,.95,open),0.,.95));
    }
    return col;
}
// Sight closes in and loses its color without air.
fn faint(p:vec2u,rgb:vec3f)->vec3f{
    let k=clamp(leaks.info.w,0.,1.);
    if(k==0.){return rgb;}
    let q=(vec2f(p)+.5)/cam.frame.xy*2.-1.;
    let throb=.03*sin(leaks.info.y*(5.+6.*k));
    let open=mix(1.7,.25,k)+throb;
    let grey=vec3f(dot(rgb,vec3f(.3,.59,.11)));
    return mix(rgb,grey,k*.8)*(1.-smoothstep(open-.45*k-.05,open+.25,length(q))*min(k*4.,1.));
}
// Wounds, heat and cold redden the edges of sight.
fn ache(p:vec2u,rgb:vec3f)->vec3f{
    let k=clamp(leaks.marks.y,0.,1.2);
    if(k==0.){return rgb;}
    let q=(vec2f(p)+.5)/cam.frame.xy*2.-1.;
    let edge=smoothstep(.35,1.35,length(q));
    return mix(rgb,vec3f(.55,.01,.01)*(.4+.6*rgb.r),edge*k*.85);
}
// The glare of the repair tool, with a few sparks. It flickers quickly.
fn glare(p:vec2u,rgb:vec3f)->vec3f{
    if(leaks.arc.w==0.){return rgb;}
    let to=leaks.arc.xyz-cam.eye.xyz;
    let depth=dot(to,cam.forward.xyz);
    if(depth<1.){return rgb;}
    let zoom=1./(depth*cam.forward.w);
    let uv=(2.*(vec2f(p)+.5)-cam.frame.xy)/cam.frame.y;
    let q=(uv-vec2f(dot(to,cam.right.xyz),-dot(to,cam.up.xyz))*zoom)/zoom; // cells
    let r=length(q);
    let beat=floor(leaks.info.y*24.);
    let flick=.7+.3*noise(beat);
    var glow=flick*(1.6*exp(-r*r*.9)+.5*exp(-r*.45));
    let lane=atan2(q.y,q.x)*4.4563384; // 28 lanes
    let n=noise(floor(lane)+beat*3.7);
    let base=8.*noise(floor(lane)*1.7+beat);
    glow+=step(.72,n)*step(base,r)*step(r,base+2.5)*(1.-smoothstep(.1,.35,abs(fract(lane)-.5)))*.9;
    return min(rgb+glow*mix(vec3f(1.,.6,.25),vec3f(.75,.9,1.),exp(-r*.35)),vec3f(1.));
}
fn stroke(d:f32,w:f32)->f32{return 1.-smoothstep(w,w*2.,abs(d));}
fn segment(p:vec2f,a:vec2f,b:vec2f)->f32{
    let t=clamp(dot(p-a,b-a)/dot(b-a,b-a),0.,1.);
    return length(p-a-t*(b-a));
}
// Where the nose is headed, where the ship drifts, and what it is locked onto.
fn flight_marks(p:vec2u,rgb:vec3f)->vec3f{
    var col=rgb;
    let uv=(2.*(vec2f(p)+.5)-cam.frame.xy)/cam.frame.y;
    let w=max(.0028,1.1/cam.frame.y);
    for(var i=0u;i<u32(leaks.marks.x);i++){
        let m=leaks.mark[i];
        let q=uv-m.xy;
        let r=length(q);
        let kind=u32(m.z);
        var ink=0.;
        var tint=vec3f(.42,1.,.82);
        if(kind==1u){
            // A ring, tied to the crosshair by a faint line.
            ink=stroke(r-.032,w);
            let tie=segment(uv,vec2f(0.),m.xy);
            if(r>.036&&length(uv)>.03){ink=max(ink,.35*stroke(tie,w*.6));}
        }else if(kind==2u||kind==3u){
            tint=vec3f(.72,.95,.25);
            if(kind==3u){tint=vec3f(1.,.45,.75);}
            ink=max(stroke(r-.026,w),stroke(r,w*1.4));
            if(kind==2u){
                ink=max(ink,stroke(segment(q,vec2f(0.,-.027),vec2f(0.,-.05)),w));
                ink=max(ink,stroke(segment(vec2f(abs(q.x),q.y),vec2f(.027,0.),vec2f(.05,0.)),w));
            }else{
                let a=abs(q);
                ink=max(ink,stroke(segment(a,vec2f(0.),vec2f(.04)),w));
            }
        }else if(kind==4u){
            tint=vec3f(1.,.51,.22);
            let a=abs(q);
            let s=m.w;
            let box=max(a.x,a.y)-s;
            if(min(a.x,a.y)>s*.55){ink=stroke(box,w*1.2);}
        }else{
            tint=vec3f(1.,.51,.22);
            let c=cos(m.w);let s=sin(m.w);
            let t=vec2f(q.x*c+q.y*s,-q.x*s+q.y*c);
            if(t.x<.03&&t.x>-.03){ink=step(abs(t.y),(.03-t.x)*.55);}
        }
        col=mix(col,tint,clamp(ink,0.,1.));
    }
    return col;
}
// What point defense covers, and the outline of everybody that the life sensor sees.
fn people(p:vec2u,rgb:vec3f)->vec3f{
    let n=u32(leaks.seen.x);
    let lines=u32(leaks.seen.y);
    if(n+lines==0u){return rgb;}
    let uv=(2.*(vec2f(p)+.5)-cam.frame.xy)/cam.frame.y;
    // Only on the glass.
    let corners=array<vec2f,4>(leaks.clip[0].xy,leaks.clip[0].zw,leaks.clip[1].xy,leaks.clip[1].zw);
    for(var k=0u;k<4u;k++){
        let a=corners[k];let e=corners[(k+1u)%4u]-a;let q=uv-a;
        if(e.x*q.y-e.y*q.x<0.){return rgb;}
    }
    let w=max(.0022,1./cam.frame.y);
    var col=rgb;
    var calm=0.;var firing=0.;
    for(var i=0u;i<lines;i++){
        let ends=leaks.line[i];
        let light=leaks.light[i/4u][i%4u];
        let ink=stroke(segment(uv,ends.xy,ends.zw+vec2f(1e-5,0.)),w*.7);
        if(light>1.){firing=max(firing,ink*(light-1.));}else{calm=max(calm,ink*light);}
    }
    col=mix(col,vec3f(1.,.78,.2),calm);
    col=mix(col,vec3f(1.,.2,.12),firing);
    var d=1e3;
    for(var i=0u;i<n;i++){
        let ends=leaks.bone[2u*i];let look=leaks.bone[2u*i+1u];
        let e=ends.zw-ends.xy;
        let t=clamp(dot(uv-ends.xy,e)/max(dot(e,e),1e-9),0.,1.);
        d=min(d,length(uv-ends.xy-t*e)-mix(look.x,look.y,t));
        if(i+1u==n||leaks.bone[2u*i+3u].z!=look.z){
            let tint=select(vec3f(.42,1.,.82),vec3f(1.,.45,.16),look.w>.5);
            col=mix(col,tint,max(stroke(d,w),select(0.,.22,d<0.)));
            d=1e3;
        }
    }
    return col;
}
// LETTERS START: display.wgsl has them too, to draw them at the size of the window.
// How much of a letter covers a place in its cell, both ways from 0 to 1. The font is
// distances to the outlines, after all of the text. `soft` is a pixel, in cells.
const FONT=290296u;
fn letter(c:u32,p:vec2f,soft:f32)->f32{
    let q=clamp(p*32.-.5,vec2f(0),vec2f(30.999));
    let i=vec2u(q);let f=fract(q);
    var d=vec4f(0);
    for(var n=0u;n<4u;n++){
        let k=(c&127u)*1024u+(i.y+n/2u)*32u+i.x+n%2u;
        d[n]=f32((hud[FONT+k/4u]>>(8u*(k%4u)))&255u);
    }
    let far=mix(mix(d.x,d.y,f.x),mix(d.z,d.w,f.x),f.y)/255.-.5;
    return clamp(far*.25/max(soft,.01)+.5,0.,1.);
}
// Fixed 100 x 56 glyph grid. The CPU sends glyph IDs, not a full image.
fn overlay(p:vec2f,size:vec2f,rgb:vec3f)->vec3f{
    let offset=abs(p-size*.5)*450./size.y;
    if(hud[256u]==1u && ((min(offset.x,offset.y)<.85 && max(offset.x,offset.y)<6. && max(offset.x,offset.y)>2.)||max(offset.x,offset.y)<.8)){return vec3f(.3,1.,.82);}
    let xy=min(p/size,vec2f(.9999))*vec2f(100,56);
    let k=u32(xy.x)+u32(xy.y)*100u;
    let cell=hud[256u+k];
    if(cell<=1u){return rgb;}
    let ink=letter(cell,fract(xy),56./size.y);
    var col=vec3f(.88,.94,.97);
    if(cell/256u==2u){col=vec3f(1.,.51,.22);}
    if(cell/256u==3u){col=vec3f(.42,1.,.82);}
    if(cell/256u==4u){col=vec3f(.58,.73,.86);}
    // The card that covers a trip.
    if(cell/256u==7u){return vec3f(.006,.014,.022);}
    return mix(mix(rgb,vec3f(.02,.047,.07),.82),col,ink);
}
// LETTERS END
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
    output_pixels[i]=pack4x8unorm(vec4f(overlay(vec2f(id.xy)+.5,cam.frame.xy,flight_marks(id.xy,people(id.xy,leak_vision(id.xy,glare(id.xy,faint(id.xy,ache(id.xy,srgb))))))),1.));
}
