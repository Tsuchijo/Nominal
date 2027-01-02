// The last pass: the picture of the world, stretched to the window, and everything over
// it. All of this works in pixels of the window, however coarse the picture is. The
// renderer puts the structs of trace.wgsl and letters.wgsl in front.
@group(0) @binding(0) var<uniform> cam:View;
@group(0) @binding(1) var<storage,read> pixels:array<u32>;
@group(0) @binding(3) var<storage,read> ui:array<u32>;
@group(0) @binding(4) var<uniform> window:vec4f; // size of the picture there
var<private> screen:vec2f;
struct Leak { at:vec4f, look:vec4f } // cell and opening radius, severity and in plain view
struct Leaks { info:vec4f, list:array<Leak,8>, // count, seconds, light on the visor and lack of air
    marks:vec4f, mark:array<vec4f,8>, // count, pain and the nose; place, kind, size or angle
    // Welding: how many arcs, sparks and hot cells, and the box they are in. Then place,
    // size and power of arcs, both ends, width and heat of sparks, and place, size and
    // heat of cells. shower.rs leaves out what is behind a wall.
    weld:vec4f, around:vec4f, arc:array<vec4f,4>, spark:array<vec4f,112>, seam:array<vec4f,40>,
    // People seen through walls: how many bars, corners of the picture they are in,
    // then both ends of each bar, its radii, whose it is, and whether they are hostile.
    // Next to the first count is one of lines around what point defense covers. Those
    // have two ends each, and how bright they are. Over 1 is a turret with a lock,
    // and below 0 the flight path.
    seen:vec4f, clip:array<vec4f,2>, bone:array<vec4f,120>, line:array<vec4f,224>, light:array<vec4f,56> }
@group(0) @binding(2) var<uniform> leaks:Leaks;
fn noise(n:f32)->f32{return fract(sin(n*12.9898)*43758.547);}
// Leak vision. A bright rim around each hole, with rings and streaks running into
// it the way the air does. The middle stays clear so the hole can still be seen.
fn leak_vision(p:vec2f,rgb:vec3f)->vec3f{
    var col=rgb;
    let uv=helmet((2.*p-screen)/screen.y);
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
        let width=max(.0045,3./screen.y);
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
fn faint(p:vec2f,rgb:vec3f)->vec3f{
    let k=clamp(leaks.info.w,0.,1.);
    if(k==0.){return rgb;}
    let q=p/screen*2.-1.;
    let throb=.03*sin(leaks.info.y*(5.+6.*k));
    let open=mix(1.7,.25,k)+throb;
    let grey=vec3f(dot(rgb,vec3f(.3,.59,.11)));
    return mix(rgb,grey,k*.8)*(1.-smoothstep(open-.45*k-.05,open+.25,length(q))*min(k*4.,1.));
}
// Wounds, heat and cold redden the edges of sight.
fn ache(p:vec2f,rgb:vec3f)->vec3f{
    let k=clamp(leaks.marks.y,0.,1.2);
    if(k==0.){return rgb;}
    let q=p/screen*2.-1.;
    let edge=smoothstep(.35,1.35,length(q));
    return mix(rgb,vec3f(.55,.01,.01)*(.4+.6*rgb.r),edge*k*.85);
}
// The color of hot metal, from a dull red to nearly white.
fn ember(heat:f32)->vec3f{
    return vec3f(1.,.12,.01)*smoothstep(0.,.35,heat)+vec3f(0.,.5,.06)*smoothstep(.2,.75,heat)+vec3f(0.,.3,.6)*smoothstep(.65,1.,heat);
}
// Welding: metal that cools down, sparks, and the glare of the arc, which flickers.
fn glare(p:vec2f,rgb:vec3f)->vec3f{
    if(leaks.weld.x+leaks.weld.y+leaks.weld.z==0.){return rgb;}
    let uv=(2.*p-screen)/screen.y;
    if(any(uv<leaks.around.xy)||any(uv>leaks.around.zw)){return rgb;}
    var add=vec3f(0.);
    var hot=vec3f(0.);
    for(var i=0u;i<u32(leaks.weld.z);i++){
        let c=leaks.seam[i];
        let q=(uv-c.xy)/c.z;
        // Square like the cell, with a faint glow around it.
        let r=max(abs(q.x),abs(q.y));
        if(r<3.){hot=max(hot,ember(c.w*.8)*min(1.,c.w*2.5)*((1.-smoothstep(.6,.85,r))+.16*exp(-r*r*.7)));}
    }
    add+=hot*.85;
    for(var i=0u;i<u32(leaks.weld.y);i++){
        let ends=leaks.spark[2u*i];let look=leaks.spark[2u*i+1u];
        let e=ends.zw-ends.xy;let q=uv-ends.xy;
        // Thin and cooler toward the tail.
        let t=clamp(dot(q,e)/max(dot(e,e),1e-9),0.,1.);
        let r=length(q-e*t)/(look.x*(1.-.6*t));
        if(r<4.){add+=ember(look.y*(1.-.45*t))*(exp(-r*r)*1.3+.12*exp(-r));}
    }
    let beat=floor(leaks.info.y*30.);
    for(var i=0u;i<u32(leaks.weld.x);i++){
        let c=leaks.arc[i];
        let q=(uv-c.xy)/c.z; // cells
        let r=length(q);
        if(r>22.){continue;}
        let flick=.72+.28*noise(beat+f32(i)*17.);
        let core=2.6*exp(-r*r*.8);
        let glow=.8*exp(-r*.6);
        // A few rays that jump about, as in a lens.
        let angle=atan2(q.y,q.x)+noise(beat*1.7+f32(i))*.5;
        let rays=pow(abs(cos(angle*3.)),48.)*.55*exp(-r*.55)+pow(abs(cos(angle*2.+.9)),90.)*.3*exp(-r*.35);
        let halo=.24*exp(-r*.17)*(1.-r/22.);
        add+=c.w*flick*(vec3f(.85,.94,1.)*(core+rays)+vec3f(.45,.68,1.)*glow+vec3f(.6,.75,1.)*halo);
    }
    // Bright on bright gets whiter, not flat.
    return 1.-(1.-min(rgb,vec3f(1.)))*exp(-add*1.35);
}
// The inside of one's own helmet. The light on it comes in hundredths, and after the
// point is how much of the sun gets there.
fn visor_glare(p:vec2f,rgb:vec3f)->vec3f{
    if(cam.up.w<=0.){return rgb;}
    let uv=(2.*p-screen)/screen.y;
    let room=floor(leaks.info.z)*.01;let sun=fract(leaks.info.z);
    var add=vec3f(0);
    // Bright arcs along the rim, which slide as the head turns.
    let e=length(uv/vec2f(1.7777778,1.));let a=atan2(-uv.y,uv.x/1.7777778);
    let turned=.22*sin(2.*atan2(cam.forward.x,-cam.forward.z))+.25*cam.forward.y;
    let q=abs(a-2.3-turned);let q2=abs(a+.8-turned);
    let one=exp(-pow((e-.99)/.045,2.))*(1.-smoothstep(.12,.5,q))+.5*exp(-pow((e-.88)/.014,2.))*(1.-smoothstep(.05,.36,q));
    let two=.5*exp(-pow((e-1.03)/.035,2.))*(1.-smoothstep(.05,.34,q2));
    add+=vec3f(.17,.185,.2)*(one+two)*room;
    if(sun>0.){
        let l=cam.sun.xyz;
        let s=vec3f(dot(l,cam.right.xyz),-dot(l,cam.up.xyz),dot(l,cam.forward.xyz));
        // The glass scatters some of it all over.
        add+=vec3f(1.,.9,.74)*.05*sun*smoothstep(.1,1.,s.z);
        if(s.z>.15){
            let at=s.xy/(s.z*cam.forward.w);let r=length(uv-at);
            let there=sun*smoothstep(.15,.5,s.z);
            add+=vec3f(1.,.88,.68)*there*(.5*exp(-r*2.6)+.6*exp(-r*r*60.));
            // It bounces back and forth between the layers.
            for(var i=0;i<3;i++){
                let k=f32(i);let wide=.06+.05*k;
                let g=length(uv+at*(.35+.38*k))/wide;
                add+=mix(vec3f(.5,.8,1.),vec3f(1.,.6,.3),k*.5)*.055*there*(1.-smoothstep(.85,1.,g))*(.5+.5*g*g);
            }
        }
    }
    return 1.-(1.-min(rgb,vec3f(1.)))*exp(-add);
}
fn stroke(d:f32,w:f32)->f32{return 1.-smoothstep(w,w*2.,abs(d));}
fn segment(p:vec2f,a:vec2f,b:vec2f)->f32{
    let t=clamp(dot(p-a,b-a)/dot(b-a,b-a),0.,1.);
    return length(p-a-t*(b-a));
}
// Where the nose is headed, where the ship drifts, and what it is locked onto.
fn flight_marks(p:vec2f,rgb:vec3f)->vec3f{
    var col=rgb;
    let uv=(2.*p-screen)/screen.y;
    let w=max(.0028,1.1/screen.y);
    for(var i=0u;i<u32(leaks.marks.x);i++){
        let m=leaks.mark[i];
        let q=uv-m.xy;
        let r=length(q);
        let kind=u32(m.z);
        var ink=0.;
        var tint=vec3f(.42,1.,.82);
        if(kind==1u){
            // A ring, tied to the middle of the picture by a faint line.
            ink=stroke(r-.032,w);
            let nose=leaks.marks.zw;
            let tie=segment(uv,nose,m.xy);
            if(r>.036&&length(uv-nose)>.03){ink=max(ink,.35*stroke(tie,w*.6));}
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
        }else if(kind==6u){
            tint=vec3f(.42,1.,.82);
            let a=abs(q);
            let s=m.w;
            // A ring in four parts, with a notch into it where each ends.
            if(min(a.x,a.y)>s*.16){ink=stroke(r-s,w*1.4);}
            ink=max(ink,stroke(segment(vec2f(max(a.x,a.y),min(a.x,a.y)),vec2f(s*.8,0.),vec2f(s*1.12,0.)),w*1.1));
        }else{
            tint=select(vec3f(1.,.51,.22),vec3f(.42,1.,.82),kind==7u);
            let c=cos(m.w);let s=sin(m.w);
            let t=vec2f(q.x*c+q.y*s,-q.x*s+q.y*c);
            if(t.x<.03&&t.x>-.03){ink=step(abs(t.y),(.03-t.x)*.55);}
        }
        col=mix(col,tint,clamp(ink,0.,1.));
    }
    return col;
}
// What point defense covers, and the outline of everybody that the life sensor sees.
fn people(p:vec2f,rgb:vec3f)->vec3f{
    let n=u32(leaks.seen.x);
    let lines=u32(leaks.seen.y);
    if(n+lines==0u){return rgb;}
    let uv=(2.*p-screen)/screen.y;
    // Only on the glass.
    // A var, as naga makes bad SPIR-V when a constant array is looked up twice.
    var corners=array<vec2f,4>(leaks.clip[0].xy,leaks.clip[0].zw,leaks.clip[1].xy,leaks.clip[1].zw);
    for(var k=0u;k<4u;k++){
        let a=corners[k];let e=corners[(k+1u)%4u]-a;let q=uv-a;
        if(e.x*q.y-e.y*q.x<0.){return rgb;}
    }
    let w=max(.0022,1./screen.y);
    var col=rgb;
    var calm=0.;var firing=0.;var path=0.;
    for(var i=0u;i<lines;i++){
        let ends=leaks.line[i];
        let light=leaks.light[i/4u][i%4u];
        let ink=stroke(segment(uv,ends.xy,ends.zw+vec2f(1e-5,0.)),w*.7);
        if(light<0.){path=max(path,-light*ink);}else if(light>1.){firing=max(firing,ink*(light-1.));}else{calm=max(calm,ink*light);}
    }
    col=mix(col,vec3f(.42,.8,1.),path);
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
// Fixed 100 x 56 glyph grid. The CPU sends glyph IDs, not a full image.
fn overlay(p:vec2f,rgb:vec3f)->vec3f{
    let offset=abs(p-screen*.5)*450./screen.y;
    if(ui[256u]==1u && ((min(offset.x,offset.y)<.85 && max(offset.x,offset.y)<6. && max(offset.x,offset.y)>2.)||max(offset.x,offset.y)<.8)){return vec3f(.3,1.,.82);}
    let xy=p*vec2f(100,56)/screen;
    let k=u32(xy.x)+u32(xy.y)*100u;
    let cell=ui[256u+k];
    if(cell<=1u){return rgb;}
    let ink=letter(cell,fract(xy),56./screen.y);
    var col=vec3f(.88,.94,.97);
    if(cell/256u==2u){col=vec3f(1.,.51,.22);}
    if(cell/256u==3u){col=vec3f(.42,1.,.82);}
    if(cell/256u==4u){col=vec3f(.58,.73,.86);}
    // The card that covers a trip.
    if(cell/256u==7u){return vec3f(.006,.014,.022);}
    return mix(mix(rgb,vec3f(.02,.047,.07),.82),col,ink);
}
struct Output { @builtin(position) p:vec4f, @location(0) uv:vec2f }
@vertex fn vs(@builtin(vertex_index) i:u32)->Output{
    let q=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Output(vec4f(q*2.-1.,0.,1.),vec2f(q.x,1.-q.y));
}
@fragment fn fs(in:Output)->@location(0) vec4f{
    screen=window.xy;
    let p=in.uv*screen;
    let i=vec2u(clamp(in.uv*cam.frame.xy,vec2f(0),cam.frame.xy-1.));
    // Between the nearest pixels of the picture, a little sharper than evenly.
    let q=clamp(in.uv*cam.frame.xy-.5,vec2f(0),cam.frame.xy-1.001);let at=vec2u(q);
    let k=mix(1.,max(1.,screen.y/cam.frame.y),.5);
    let f=clamp((fract(q)-.5)*k+.5,vec2f(0),vec2f(1));
    let n=at.y*u32(cam.frame.x)+at.x;let w=u32(cam.frame.x);
    var rgb=mix(mix(unpack4x8unorm(pixels[n]).rgb,unpack4x8unorm(pixels[n+1u]).rgb,f.x),mix(unpack4x8unorm(pixels[n+w]).rgb,unpack4x8unorm(pixels[n+w+1u]).rgb,f.x),f.y);
    rgb=sharpen(p,i,rgb);
    rgb=overlay(p,flight_marks(p,people(p,leak_vision(p,visor_glare(p,glare(p,faint(p,ache(p,rgb))))))));
    if(SRGB_TARGET){rgb=select(rgb/12.92,pow((rgb+.055)/1.055,vec3f(2.4)),rgb>vec3f(.04045));}
    return vec4f(rgb,1.);
}
