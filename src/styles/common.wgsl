// Light and glass of the cassette look. styles.rs puts this and cassette.wgsl, which
// has its colors, after trace.wgsl, in place of the original colors and light.
// Surface: color, roughness, metal, light of its own, and the way it faces.
struct Surf {a:vec3f,r:f32,m:f32,e:vec3f,n:vec3f}
@group(0) @binding(8) var<storage,read> pages:array<u32>;
@group(0) @binding(9) var<storage,read_write> aux:array<vec4f>;
var<private> place:vec2f;
// 0 close by, and 1 where a cell is no larger than a pixel.
var<private> far_off:f32=0.;
var<private> seen_n:vec3f;
var<private> seen_m:f32=0.;
const PAGE_W=640u;const PAGE_H=480u;
fn h3(c:vec3i)->f32{return f32(hash(u32(c.x*7919+c.y*104729+c.z*1299709)+77u)&65535u)/65535.;}
fn noise3(p:vec3f)->f32{
    let i=vec3i(floor(p));let f=fract(p);let u=f*f*(3.-2.*f);
    let a=mix(mix(h3(i),h3(i+vec3i(1,0,0)),u.x),mix(h3(i+vec3i(0,1,0)),h3(i+vec3i(1,1,0)),u.x),u.y);
    let b=mix(mix(h3(i+vec3i(0,0,1)),h3(i+vec3i(1,0,1)),u.x),mix(h3(i+vec3i(0,1,1)),h3(i+vec3i(1,1,1)),u.x),u.y);
    return mix(a,b,u.z);
}
fn fbm(p:vec3f)->f32{return .5*noise3(p)+.27*noise3(p*2.1+7.)+.15*noise3(p*4.3+3.)+.08*noise3(p*8.7);}
fn solid(c:vec3i)->bool{
    if(any(c<vec3i(0))||any(c>=vec3i(DIM))){return false;}
    let u=vec3u(c);let b=brick(u);
    if(counts[b+slot()*BRICKS]==0u){return false;}
    let m=material(u,b);
    return m!=0u&&m!=10u;
}
// Sides of the face, along the ship where there is a choice.
fn sideways(n:vec3f)->vec3f{return select(vec3f(1.,0.,0.),vec3f(0.,0.,1.),abs(n.x)>.5);}
fn upward(n:vec3f)->vec3f{return select(vec3f(0.,1.,0.),vec3f(0.,0.,1.),abs(n.y)>.5);}
fn flatten2(p:vec3f,n:vec3f)->vec2f{return vec2f(dot(p,sideways(n)),dot(p,upward(n)));}
// From the middle of the tile.
fn tile_at(p:vec3f)->vec3f{return (fract(p/64.)-.5)*64.;}
// How open the space above a face is. Smooth within the cell.
fn open(p:vec3f,n:vec3f)->f32{
    let c=vec3i(floor(p-n*.01));
    if(!solid(c)){return 1.;}
    let u=vec3i(sideways(n));let v=vec3i(upward(n));let w=vec3i(round(n));
    var near=0.;var wide=0.;
    for(var i=-2;i<=2;i++){for(var j=-2;j<=2;j++){
        if(i==0&&j==0){continue;}
        let q=c+w+u*i+v*j;
        if(solid(q)){
            let d=length((vec3f(q)+.5-p)*(1.-abs(n)));
            near+=max(0.,1.-d/2.5);
        }
        let k=c+w*3+(u*i+v*j)*4;
        if(solid(k)){wide+=1.;}
    }}
    return clamp(1.-near*.28,.25,1.)*(1.-.5*wide/24.);
}
// 1 on an outer edge of a cell, falling off within `w` of it.
fn rim_at(p:vec3f,n:vec3f,w:f32)->f32{
    let c=vec3i(floor(p-n*.01));
    if(!solid(c)){return 0.;}
    let su=sideways(n);let sv=upward(n);
    let u=vec3i(su);let v=vec3i(sv);
    let f=fract(flatten2(p,n));
    var e=0.;
    if(!solid(c+u)){e=max(e,1.-(1.-f.x)/w);}
    if(!solid(c-u)){e=max(e,1.-f.x/w);}
    if(!solid(c+v)){e=max(e,1.-(1.-f.y)/w);}
    if(!solid(c-v)){e=max(e,1.-f.y/w);}
    return clamp(e,0.,1.);
}
// Which way the cells around p face as a whole, so that steps look round.
fn rounded(p:vec3f,n:vec3f)->vec3f{
    let c=vec3i(floor(p-n*.01));
    if(!solid(c)){return n;}
    var sum=vec3f(0);
    for(var x=-3;x<=3;x++){for(var y=-3;y<=3;y++){for(var z=-3;z<=3;z++){
        let q=vec3i(x,y,z);
        let to=vec3f(c+q)+.5-(p-n*.5);let d=dot(to,to);
        if(d>11.||d<.2){continue;}
        if(solid(c+q)){sum-=to/sqrt(d)*(1.-d/12.);}
    }}}
    // Thin plates have little to go by, so they stay flat.
    if(dot(sum,n)<9.){return n;}
    let s=normalize(sum+n*4.);
    return select(n,normalize(s+n*.15),dot(s,n)>.05);
}
// 1 on the steps of a slope or a round shape. Then `front` is the way the whole of
// it faces, and light starts from `lift`, clear of the steps, so that they neither
// shade each other nor show as stripes. Costs no more than open().
var<private> stair:f32=0.;
var<private> front:vec3f;
var<private> lift:vec3f;
// How high the surface is `far` cells along t, from that of c: up to six, or 99.
fn rise(c:vec3i,n:vec3i,t:vec3i,far:i32)->i32{
    let q=c+t*far;
    if(solid(q)){
        for(var k=1;k<=6;k++){if(!solid(q+n*k)){return k-1;}}
        return 99;
    }
    for(var k=1;k<=6;k++){if(solid(q-n*k)){return -k;}}
    return -99;
}
// Steps go up on one side and down on the other.
fn slope(c:vec3i,n:vec3i,t:vec3i)->f32{
    for(var far=3;far<=6;far+=3){
        let a=rise(c,n,t,far);let b=rise(c,n,-t,far);
        if(abs(a)+abs(b)>12||a*b>0){return 0.;}
        if(a*b<0){return f32(a-b)/f32(2*far);}
    }
    return 0.;
}
fn stepped(p:vec3f,n:vec3f)->vec3f{
    let c=vec3i(floor(p-n*.01));
    if(!solid(c)){return n;}
    let w=vec3i(round(n));let su=sideways(n);let sv=upward(n);
    let u=vec3i(su);let v=vec3i(sv);
    let a=slope(c,w,u);let b=slope(c,w,v);
    if(a!=0.||b!=0.){return normalize(n-su*a-sv*b);}
    // The side of a long step says little, but its top does.
    for(var k=0;k<4;k++){
        let t=select(u,v,k>1)*select(1,-1,(k&1)==1);
        if(solid(c+t)){continue;}
        let g=slope(c,t,w);
        if(g!=0.){return normalize(vec3f(t)-n*g);}
    }
    return n;
}
// Which side of a cell a slope is most like, the same for all of its steps.
fn main_side(n:vec3f)->vec3f{
    let a=abs(n)*vec3f(1.,1.06,1.03);
    if(a.y>=a.x&&a.y>=a.z){return vec3f(0.,sign(n.y),0.);}
    if(a.z>=a.x){return vec3f(0.,0.,sign(n.z));}
    return vec3f(sign(n.x),0.,0.);
}
fn blocked(o:vec3f,d:vec3f,most:f32)->bool{
    if(FULL){return trace(o,d,most).m!=0u;}
    return mainHull(o,d,most).m!=0u;
}
fn lobe(s:Surf,v:vec3f,l:vec3f)->vec3f{
    let k=normalize(v+l);let nh=max(0.,dot(s.n,k));
    let nv=max(.02,dot(s.n,v));let nl=max(.02,dot(s.n,l));
    let a=max(.02,s.r*s.r);
    let f0=mix(vec3f(.04),s.a,s.m);
    let f=f0+(1.-f0)*pow(1.-clamp(dot(k,v),0.,1.),5.);
    let den=nh*nh*(a*a-1.)+1.;let g=a*.5;
    return min(a*a*f/(4.*den*den*mix(nv,1.,g)*mix(nl,1.,g)),vec3f(6.));
}
struct Light {sun:vec3f,lamp:vec3f,shine:vec3f}
fn lights_at(h:Hit,s:Surf,v:vec3f,lamps:bool)->Light{
    var out=Light(vec3f(0),vec3f(0),vec3f(0));
    let start=lift;
    var l=sunlight();
    if(cam.frame.z>0.){l=normalize(l+SOFT*(vec3f(rand(),rand(),rand())-.5));}
    let nl=max(0.,dot(s.n,l));
    if(!lamps&&nl>0.&&dot(front,l)>0.&&!blocked(start,l,900.)){
        out.sun=SUN*nl;
        out.shine+=SUN*nl*lobe(s,v,l);
    }
    if(lamps){out.lamp=LAMP*.6*(.8+.2*s.n.y);return out;}
    if(fit().x>0.){
        let tile=floor(h.p/64.)*64.+32.;
        let off=h.p-tile;let mag=abs(off);
        var side=vec3f(0,0,sign(off.z));
        if(mag.x>mag.z){side=vec3f(sign(off.x),0,0);}
        if(mag.y>max(mag.x,mag.z)){side=vec3f(0,sign(off.y),0);}
        for(var i=0;i<2;i++){
            var lamp=tile+side*f32(i)*64.+vec3f(.5,11.5,.5);
            let on=zone(lamp).y;let red=alert(lamp);
            if(on+red==0.){continue;}
            if(cam.frame.z>0.){lamp+=(vec3f(rand(),rand(),rand())-.5)*vec3f(16.,3.,16.);}
            let delta=lamp-h.p;let way=normalize(delta);
            let nk=max(0.,dot(s.n,way));
            if(dot(front,way)<=0.||nk<=0.){continue;}
            if(!blocked(start,way,length(delta)-.1)){
                let g=nk*330./(230.+dot(delta,delta));
                let c=LAMP*on+vec3f(1.3,.05,.03)*red;
                out.lamp+=c*g;out.shine+=c*g*lobe(s,v,way);
            }
        }
    }
    for(var i=0u;i<4u;i++){
        let lamp=cam.lamps[2u*i];
        if(lamp.w<.5){continue;}
        var at=lamp.xyz;var aim=cam.lamps[2u*i+1u].xyz;
        if(deck==1u){
            // As in flood(), for the ship that the eye is not on.
            at=cam.link[3].xyz+turn(cam.link[1],at-cam.link[0].xyz);
            aim=turn(cam.link[1],aim);
        }
        let delta=at-h.p;let way=normalize(delta);
        let nk=dot(s.n,way);let cone=smoothstep(.45,.8,dot(-way,aim));
        if(nk<=0.||cone<=0.){continue;}
        if(!blocked(start,way,length(delta)-1.)){out.lamp+=LAMP*nk*cone*4500./(900.+dot(delta,delta));}
    }
    return out;
}
// A second look, along a reflection or a bounce.
fn glimpse(o:vec3f,d:vec3f)->vec3f{
    if(!FULL){return sheen(d);}
    let h=trace(o,d,500.);
    if(h.m==0u){return select(sky(d)*.5,sheen(d),fit().x>0.&&zone(o).y>0.);}
    if((h.m>=15u&&h.m<=18u)||h.m==26u||h.m==27u||h.m==28u||h.m==29u){return vec3f(.03);}
    let s=surf(h);
    let l=sunlight();var c=FILL;
    if(dot(h.n,l)>0.&&!blocked(h.p+h.n*.03,l,900.)){c+=SUN*dot(h.n,l);}
    c+=LAMP*.45*zone(h.p+h.n).y;
    return s.a*c+s.e;
}
// Switches, breakers and levers, which are finer than cells. See switches() in
// trace.wgsl, and styles.rs for their numbers.
fn handled(o:vec3f,d:vec3f,wall:Hit)->Hit{
    var h=switches(o,d,wall);
    if(h.t<wall.t){h.m+=1000u;}
    return h;
}
// Where the handle of a toggle on a board stands, up from the middle of its plate.
fn bat_at(half:vec2f)->f32{return select(0.,-.38*half.y,half.y>.8);}
// What is on such a plate: the material, then the place of its lamp in hundredths.
fn toggle_face(p:vec2f,w:Handle,on:f32,away:f32)->vec3u{
    let half=w.size.xy;let y=bat_at(half);let q=p-vec2f(.35,y);
    var m=90u;
    let s=min(.6,half.y*.62);
    if(half.y>.8){
        // Its name, as large as there is space for.
        let l=min(min(.62,half.y*.62),(2.*half.x-.4)/w.size.z);
        if(engraved((p-vec2f(0.,half.y-.12-.5*l))/vec2f(l,l*1.2),w.label,0u,w.size.z)){m=91u;}
    }
    if(engraved((q-vec2f(-1.55,0.))/vec2f(s*.8,s),w.words,8u,away)||engraved((q-vec2f(1.6,0.))/vec2f(s*.8,s),w.words,0u,on)){m=91u;}
    let at=vec2f(-half.x+.45,y);
    return vec3u(m,vec2u(round((at+4.)*100.)));
}
// A collar, and a handle that leans to either side.
fn bat(h0:Hit,o:vec3f,d:vec3f,basis:mat3x3f,eye:vec3f,ray:vec3f,half:vec2f,thrown:f32)->Hit{
    var h=h0;
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let k=min(1.,half.y/.8);let y=bat_at(half);
    var best=slab(eye,inv,vec3f(.35-.48*k,y-.44*k,.2),vec3f(.35+.48*k,y+.44*k,.5));
    if(best.w<h.t){h=Hit(o+d*best.w,basis*best.xyz,94u,best.w);}
    let a=mix(-.55,.55,thrown);let c=cos(a);let s=sin(a);
    let e=eye-vec3f(.35,y,.3);
    let e2=vec3f(c*e.x-s*e.z,e.y,s*e.x+c*e.z);
    let r2=vec3f(c*ray.x-s*ray.z,ray.y,s*ray.x+c*ray.z);
    let i2=1./select(r2,vec3f(1e-7),abs(r2)<vec3f(1e-7));
    for(var j=0;j<2;j++){
        let tip=j==1;
        let t=select(.15,.27,tip)*k;
        best=slab(e2,i2,vec3f(-t,-t,select(0.,.75,tip)),vec3f(t,t,select(.8,1.55,tip)));
        if(best.w<h.t){
            let n=vec3f(c*best.x+s*best.z,best.y,c*best.z-s*best.x);
            h=Hit(o+d*best.w,basis*n,select(94u,93u,tip),best.w);
        }
    }
    return h;
}
fn handle_surf(h:Hit)->Surf{
    let k=h.m-1090u;
    if(k==1u){return Surf(HANDLE_INK,.7,0.,HANDLE_INK*.3,h.n);}
    if(k==2u){return Surf(vec3f(.012),.9,0.,vec3f(0),h.n);}
    if(k==6u){return Surf(vec3f(.02,.4,.15),.3,0.,vec3f(.2,2.2,.6),h.n);}
    if(k==7u){return Surf(vec3f(.6,.3,.02),.3,0.,vec3f(3.,1.3,.08),h.n);}
    if(k==8u){return Surf(vec3f(.6,.03,.02),.3,0.,vec3f(3.4,.14,.06),h.n);}
    if(k==5u){return Surf(vec3f(.05),.3,0.,vec3f(0),h.n);}
    // Paint, worn and dirty at a scale to suit them.
    let grain=.8+.25*noise3(h.p*9.);let worn=smoothstep(.62,.8,noise3(h.p*3.1+5.));
    if(k==3u){return Surf(mix(HANDLE_GRIP,vec3f(.3),.45*worn)*grain,.45,.3*worn,HANDLE_GRIP*.05,h.n);}
    if(k==4u){return Surf(vec3f(.4,.4,.39)*grain*(1.-.35*worn),.35,.7,vec3f(0),h.n);}
    return Surf(HANDLE_PLATE*grain*(1.-.4*worn),.55,.2,vec3f(0),h.n);
}
fn shade(h:Hit,d:vec3f,way:vec3f,lamps:bool)->vec3f{
    far_off=smoothstep(.35,1.1,2.*h.t*cam.forward.w/cam.frame.y*1.6);
    let small=h.m>=1090u;
    front=h.n;lift=h.p+h.n*.03;stair=0.;
    var flat_=h;
    if(!small&&(h.m<32u||h.m>=88u)){
        var r=stepped(h.p,h.n);
        // Domes and the ends of tanks bend both ways, so ask all cells around.
        if(h.m<32u&&zone(h.p+h.n).y==0.){
            let all=rounded(h.p,h.n);
            if(dot(r,h.n)<.999){r=normalize(r+all*2.);}else if(dot(all,h.n)<.93){r=all;}
        }
        let up=h.p+r*1.6;
        if(dot(r,h.n)<.999&&!solid(vec3i(floor(up)))){
            // Paint runs on over the steps too.
            stair=1.;front=r;lift=up;flat_.n=main_side(r);
        }
    }
    var s=surf(flat_);
    s.n=normalize(s.n+front-flat_.n);
    if(small){s=handle_surf(h);}
    seen_n=front;seen_m=f32(h.m);
    guide=f32(min(h.m,99u))*16.+dot(h.n,vec3f(1,2,3))+4.;
    // Letters are too small to be smoothed over.
    if(small){guide=5000.+f32(h.m);}
    let v=-d;
    var light=lights_at(h,s,v,lamps);
    if(cam.frame.w>0.&&feed==0.){
        let aim=max(0.,dot(way,cam.forward.xyz));
        light.lamp+=pow(aim,22.)*max(0.,dot(v,s.n))*1100./(350.+h.t*h.t);
    }
    let gap=mix(open(h.p,h.n),1.,stair*.75);
    var fill=FILL*cam.cfg.y;
    if(zone(h.p+h.n).y>0.){fill+=LAMP*.13;}
    if(FULL&&BOUNCE>0.){
        // On the move there is no time for it, so the first look has about as much
        // as there is on average. That way nothing changes once the view is still.
        if(cam.frame.z>.5){fill+=BOUNCE*glimpse(lift,hemisphere(front));}
        else{fill+=BOUNCE*usual(h,front,gap);}
    }
    var mirror=vec3f(0);
    let f=mix(.04,1.,s.m)+(1.-mix(.04,1.,s.m))*pow(1.-max(0.,dot(s.n,v)),5.);
    if(f*(1.-s.r)>.03){
        let r=reflect(d,normalize(s.n+select(0.,.6,cam.frame.z>0.)*s.r*s.r*(vec3f(rand(),rand(),rand())-.5)));
        if(dot(r,front)>0.){
            // A dull surface shows no sharp picture, not even at first.
            var image=vec3f(0);
            if(cam.frame.z<.5&&s.r>.25){image=usual(h,front,gap);}else{image=glimpse(lift,r);}
            mirror=image*f*(1.-s.r)*mix(vec3f(1.),s.a,s.m);
        }
    }
    return mist(compose(h,s,light,fill*gap,gap,mirror),h.t,d,zone(cam.eye.xyz).y);
}
// The glass of a tube: 0 is no glass, 1 its picture and 2 the dark rim around that.
var<private> pane:f32=0.;
var<private> pane_p:vec3f;
var<private> pane_n:vec3f;
var<private> pane_q:vec2f;
// Moves a hit on a screen to the part of the flat picture that is seen there. See
// src/crt.rs, which has the same numbers.
fn tube(h0:Hit,d:vec3f)->Hit{
    var h=h0;
    if(deck==1u){return h;}
    var corner=vec3f(0);var u=vec3f(0);var w=vec3f(0);var size=vec2f(0);
    if(h.m==29u){
        let at=monitor(h.p,0u,7u);
        if(at.z<0.){return h;}
        let i=5u*u32(at.z);
        corner=cam.monitors[i].xyz;u=cam.monitors[i+1u].xyz;w=cam.monitors[i+2u].xyz;
        size=vec2f(cam.monitors[i+1u].w,cam.monitors[i+2u].w);
    }else if((h.m>=15u&&h.m<=18u)||h.m==26u||h.m==27u){
        for(var i=0u;i<u32(cam.num.x);i++){
            let c=cam.panels[3u*i];
            if(u32(c.w)!=h.m){continue;}
            let a=cam.panels[3u*i+1u];let b=cam.panels[3u*i+2u];
            let r=h.p-c.xyz;let x=dot(r,a.xyz);let y=dot(r,b.xyz);
            if(abs(dot(r,cross(a.xyz,b.xyz)))<1.6&&x>-1.&&y>-1.&&x<33.&&y<b.w+1.){
                corner=c.xyz;u=a.xyz;w=b.xyz;size=vec2f(32.,b.w);break;
            }
        }
    }
    let out=cross(w,u);
    if(size.x<1.||dot(h.n,out)<.5){return h;}
    let half_=size*.5;let deep=min(size.x*.035,1.6);
    let r=h.p-corner;let at=vec2f(dot(r,u),dot(r,w));
    let lean=vec2f(dot(d,u),dot(d,w))/max(.1,abs(dot(d,out)));
    var q=(at-half_)/half_;
    for(var k=0;k<3;k++){q=(at+lean*deep*.5*dot(q,q)-half_)/half_;}
    let c=q*(1.+.05*q.yx*q.yx);
    pane=select(1.,2.,max(abs(c.x),abs(c.y))>1.);
    pane_p=h.p;pane_q=q;
    pane_n=normalize(out+(u*q.x/half_.x+w*q.y/half_.y)*deep*2.2);
    let part=clamp(half_+half_*c,vec2f(.001),size-.001);
    h.p=corner+u*part.x+w*part.y+out*dot(r,out);
    return h;
}
// The picture as it comes through the glass, with the room reflected in it.
fn behind_glass(c0:vec3f,d:vec3f)->vec3f{
    if(pane==0.){return c0;}
    let e=max(abs(pane_q.x),abs(pane_q.y));
    var c=select(c0,vec3f(.004,.004,.0035),pane>1.);
    // Brighter in the middle, and in the shadow of the bezel at the rim.
    c*=1.12-.42*dot(pane_q,pane_q)*.5;
    c*=1.-.75*smoothstep(.93,1.,e);
    deck=0u;feed=0.;
    let r=reflect(d,pane_n);
    let f=.016+.5*pow(1.-max(0.,dot(-d,pane_n)),5.);
    c+=min(glimpse(pane_p+pane_n*.6,r),vec3f(1.8))*f;
    // A soft window of light across the upper corner.
    let g=pane_q-vec2f(-.45,-.62);
    c+=vec3f(.022,.023,.025)*exp(-dot(g*vec2f(1.6,3.2),g*vec2f(1.6,3.2)));
    return c;
}
// A page of a console, set in type by paint.rs.
fn page_at(k:u32,p:vec2i)->vec3f{
    let q=clamp(p,vec2i(0),vec2i(639,479));
    let c=unpack4x8unorm(pages[k*PAGE_W*PAGE_H+u32(q.y)*PAGE_W+u32(q.x)]).rgb;
    return c*c*(.3+.7*c);
}
fn glass(uv:vec2f,text:u32,picture:u32)->vec3f{
    let k=select((text-5856u)/768u,6u+(text-66040u)/56064u,text>=66040u);
    let p=uv*20.-.5;let i=vec2i(floor(p));let f=fract(p);
    let c=mix(mix(page_at(k,i),page_at(k,i+vec2i(1,0)),f.x),mix(page_at(k,i+vec2i(0,1)),page_at(k,i+vec2i(1,1)),f.x),f.y);
    return c*PAGE_GAIN;
}
// Names on the screens at the helm. Letters are 24 by 24 after the pages.
fn label(q:vec2f,word:u32)->vec3f{
    let g=vec2u(clamp(((fract(q)-.5)*vec2f(.74,1.)+.5)*24.,vec2f(0),vec2f(23.)));
    let c=(word&127u)-32u;
    let k=pages[10u*PAGE_W*PAGE_H+c*576u+g.y*24u+g.x];
    let ink=f32(k&255u)/255.;
    let style=word/256u;
    let fore=select(select(LABEL_INK[0],LABEL_ON[0],style==3u),LABEL_BAD[0],style==5u);
    let back=select(select(LABEL_INK[1],LABEL_ON[1],style==3u),LABEL_BAD[1],style==5u);
    return mix(back,fore,ink);
}
fn planet(d:vec3f,center:vec3f,size:f32)->vec4f{
    let o=cam.ship.xyz+world((cam.eye.xyz-cam.mid.xyz)*.05);
    let to=center-o;let along=dot(to,d);let sep=length(to-along*d);
    if(along<0.||sep>size){return vec4f(0,0,0,select(1e3,sep/size,along>0.));}
    return vec4f(normalize(d*(along-sqrt(size*size-sep*sep))-to),sep/size);
}
// Stars that keep their size: their brightness, and a number of their own.
fn stars(d:vec3f,grid:f32,odds:f32,size:f32)->vec2f{
    let a=abs(d);var uv=d.xy/d.z;var side=5.;
    if(a.x>=a.y&&a.x>=a.z){uv=d.yz/d.x;side=1.;}else if(a.y>=a.z){uv=d.xz/d.y;side=3.;}
    side+=select(0.,1.,d.x+d.y+d.z>0.);
    let p=uv*grid;let c=vec2i(floor(p));let k=h3(vec3i(c,i32(side)));
    if(k>odds){return vec2f(0);}
    let at=vec2f(h3(vec3i(c,i32(side)+20)),h3(vec3i(c,i32(side)+40)))*.7+.15;
    let r=length(fract(p)-at);let n=k/odds;
    return vec2f(1.-smoothstep(size*(.3+.7*n*n)*.6,size*(.3+.7*n*n),r),n);
}
