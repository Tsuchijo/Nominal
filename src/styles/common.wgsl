// Light and glass of the main look. styles.rs puts this and main.wgsl, which
// has its colors, after trace.wgsl, in place of the original colors and light.
// Surface: color, roughness, metal, light of its own, and the way it faces.
struct Surf {a:vec3f,r:f32,m:f32,e:vec3f,n:vec3f}
const SHARP=true;
@group(0) @binding(8) var<storage,read> shapes:array<u32>; // of letters
@group(0) @binding(9) var<storage,read_write> aux:array<vec4f>;
@group(0) @binding(10) var sheets:texture_2d_array<f32>;
@group(0) @binding(11) var even:sampler;
// 0 close by, and 1 where a cell is no larger than a pixel.
var<private> far_off:f32=0.;
var<private> seen_n:vec3f;
var<private> seen_m:f32=0.;
fn h3(c:vec3i)->f32{return f32(hash(u32(c.x*7919+c.y*104729+c.z*1299709)+77u)&65535u)/65535.;}
fn noise3(p:vec3f)->f32{
    let i=vec3i(floor(p));let f=fract(p);let u=f*f*(3.-2.*f);
    let a=mix(mix(h3(i),h3(i+vec3i(1,0,0)),u.x),mix(h3(i+vec3i(0,1,0)),h3(i+vec3i(1,1,0)),u.x),u.y);
    let b=mix(mix(h3(i+vec3i(0,0,1)),h3(i+vec3i(1,0,1)),u.x),mix(h3(i+vec3i(0,1,1)),h3(i+vec3i(1,1,1)),u.x),u.y);
    return mix(a,b,u.z);
}
fn fbm(p:vec3f)->f32{return .5*noise3(p)+.27*noise3(p*2.1+7.)+.15*noise3(p*4.3+3.)+.08*noise3(p*8.7);}
// A piece of a ship that is looked at, from 1, or 0. Its cells count from where they were
// in the ship, as in home().
var<private> chunk:u32=0u;
fn is_chunk(own:u32)->bool{return own>0u&&own<1001u&&things.parts[own-1u].x.w==1.;}
fn solid(c:vec3i)->bool{
    if(chunk>0u){
        let b=things.parts[chunk-1u];let low=u32(b.y.w);let size=vec3i(b.size.xyz);
        let q=c-vec3i(i32(low%512u),i32(low/512u),i32(b.z.w));
        if(any(q<vec3i(0))||any(q>=size)){return false;}
        let k=u32(q.x+size.x*(q.y+size.y*q.z));
        let m=(pieces[u32(b.center.w)+k/4u]>>((k%4u)*8u))&255u;
        return m!=0u&&m!=10u;
    }
    if(any(c<vec3i(0))||any(c>=vec3i(DIM))){return false;}
    let u=vec3u(c);let b=counts[brick(u)+slot()*BRICKS];
    if(b==0u||b>=HOLLOW){return false;}
    return filled(u,b);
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
        // The corners are too far off to count.
        let r=i*i+j*j;
        if(r==0||r>5){continue;}
        let q=c+w+u*i+v*j;
        if(solid(q)){
            let d=length((vec3f(q)+.5-p)*(1.-abs(n)));
            near+=max(0.,1.-d/2.5);
        }
    }}
    for(var i=-1;i<=1;i++){for(var j=-1;j<=1;j++){
        if(solid(c+w*3+(u*i+v*j)*6)){wide+=1.;}
    }}
    return clamp(1.-near*.28,.25,1.)*(1.-.5*wide/9.);
}
// Whether it is on something that moves, whose cells are not those of the ship.
var<private> adrift:bool=false;
// 1 on an outer edge of a cell, falling off within `w` of it.
fn rim_at(p:vec3f,n:vec3f,w:f32)->f32{
    if(adrift){return 0.;}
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
    if(FULL){if(trace(o,d,most).m!=0u){return true;}}
    else if(mainHull(o,d,most).m!=0u){return true;}
    // The sun has a long way through the towers of a station.
    return most>800.&&has_works()&&scaffold(o,d,5000.).m!=0u;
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
fn cabin_lamp()->vec3f{return styles_[style_here()*STYLE_ROWS+LAMP_COLOR].rgb;}
struct Light {sun:vec3f,lamp:vec3f,shine:vec3f}
// Lights that can throw a shadow, by number: the sun, two lamps of the room, floodlights
// from 3, the lamp of the helmet, and from 8 on blasts.
const SOURCES=12u;
// Which way to one from p, and how far it is. 0 is one that does not count here.
fn source(k:u32,p:vec3f)->vec4f{
    if(k==0u){return vec4f(sunlight(),900.);}
    if(k<3u){
        if(fit().x==0.){return vec4f(0.);}
        let tile=floor(p/64.)*64.+32.;
        let off=p-tile;let mag=abs(off);
        var side=vec3f(0,0,sign(off.z));
        if(mag.x>mag.z){side=vec3f(sign(off.x),0,0);}
        if(mag.y>max(mag.x,mag.z)){side=vec3f(0,sign(off.y),0);}
        let lamp=tile+side*f32(k-1u)*64.+vec3f(.5,11.5,.5);
        if(zone(lamp).y+alert(lamp)==0.){return vec4f(0.);}
        let to=lamp-p;let far=length(to);return vec4f(to/far,far);
    }
    if(k<7u){
        let lamp=cam.lamps[2u*(k-3u)];
        if(lamp.w<.5){return vec4f(0.);}
        var at=lamp.xyz;var aim=cam.lamps[2u*(k-3u)+1u].xyz;
        // They are placed in the axes of the ship that the eye is on.
        if(deck>0u){at=over(at);aim=along(aim);}
        let to=at-p;let far=length(to);let way=to/far;
        if(dot(-way,aim)<.45){return vec4f(0.);}
        return vec4f(way,far);
    }
    // Blasts and flames, see fx.rs.
    if(k<8u||k-8u>=u32(airs[0].y)){return vec4f(0.);}
    var blast=airs[1u+2u*(k-8u)];
    if(deck>0u){blast=vec4f(over(blast.xyz),blast.w);}
    let to=blast.xyz-p;let far=length(to);
    return vec4f(to/max(far,1e-3),select(max(far,2.),0.,far>blast.w));
}
// How bright one is at p, for a face that looks right at it.
fn glow_of(k:u32,p:vec3f,l:vec4f)->vec3f{
    if(k==0u){return SUN;}
    if(k<3u){
        let lamp=p+l.xyz*l.w;
        return (cabin_lamp()*zone(lamp).y+vec3f(1.3,.05,.03)*alert(lamp))*330./(230.+l.w*l.w);
    }
    if(k<7u){
        var aim=cam.lamps[2u*(k-3u)+1u].xyz;
        if(deck>0u){aim=along(aim);}
        return LAMP*smoothstep(.45,.8,dot(-l.xyz,aim))*4500./(900.+l.w*l.w);
    }
    if(k<8u||k-8u>=u32(airs[0].y)){return vec3f(0.);}
    let reach=airs[1u+2u*(k-8u)].w;let near=l.w/(reach*.16);let left=max(0.,1.-l.w/reach);
    return airs[2u+2u*(k-8u)].rgb*left*left/(1.+near*near);
}
// What gets through to a place, and what the place is like: four bits for each light,
// the way it faces, and how open it is.
struct Cast {lit:u32,more:u32,front:vec3f,gap:f32,stair:f32,outer:f32}
fn pack_cast(c:Cast)->vec3u{
    return vec3u(c.lit,fold(c.front),c.more|(u32(c.gap*255.+.5)<<16u)|(u32(c.stair)<<24u)|(u32(c.outer)<<25u));
}
fn cast_from(a:vec3u)->Cast{
    return Cast(a.x,a.z&0xffffu,unfold(a.y),f32((a.z>>16u)&255u)/255.,f32((a.z>>24u)&1u),f32((a.z>>25u)&1u));
}
// Whether a place is on the outside of a hull, where the lamps of the room behind it do
// not reach. zone() only goes by the tile.
var<private> outer:f32=0.;
fn indoor(p:vec3f)->f32{return zone(p).y*(1.-outer);}
fn lit_by(c:Cast,k:u32)->f32{
    return f32((select(c.lit,c.more,k>7u)>>(4u*(k&7u)))&15u)/15.;
}
fn is_small(h:Hit)->bool{return h.m>=1089u&&h.m<1100u;}
fn stay_away(t:f32)->f32{return smoothstep(.35,1.1,2.*t*cam.forward.w/cam.frame.y*1.6);}
fn cast_at(h:Hit)->Cast{
    var c:Cast;
    c.front=h.n;c.gap=1.;
    var start=h.p+h.n*.03;
    let far=stay_away(h.t);
    // Pieces of a ship are looked at in their own axes.
    let piece=is_chunk(h.own);let whole=h.own==0u||piece;
    chunk=select(0u,h.own,piece);
    let at=home(h);
    if(!is_small(h)&&whole&&h.m<2000u&&(h.m<32u||h.m>=88u)&&far<.999){
        var s=stepped(at.p,at.n);
        // Domes and the ends of tanks bend both ways, so ask all cells around.
        if(h.m<32u&&(piece||zone(h.p+h.n).y==0.)){
            let all=rounded(at.p,at.n);
            if(dot(s,at.n)<.999){s=normalize(s+all*2.);}else if(dot(all,at.n)<.93){s=all;}
        }
        if(dot(s,at.n)<.999&&!solid(vec3i(floor(at.p+s*1.6)))){
            if(piece){s=axes(h.own)*s;}
            c.stair=1.;c.front=s;start=h.p+s*1.6;
        }
    }
    if(piece){c.outer=1.-min(1.,zone(h.p+h.n).y);}
    else if(h.own==0u&&fit().x>0.){
        // It faces away from the room, or sticks out of its walls, and nothing is there.
        let off=tile_at(h.p);let k=abs(off);let most=max(k.x,max(k.y,k.z));
        let way=sign(off)*step(vec3f(most),k);
        if(most>16.&&dot(off,h.n)>0.&&!blocked(start,h.n,64.)){c.outer=1.;}
        else if(most>24.&&dot(way,h.n)>-.5&&!blocked(start,normalize(way),64.)){c.outer=1.;}
    }
    for(var k=0u;k<SOURCES;k++){
        if(lined&&k<7u){continue;}
        var l=source(k,h.p);
        if(k==7u){
            if(cam.frame.w>0.&&feed==0.&&deck==0u){c.lit|=u32(headlamp_clear(h.p,h.n)*15.)<<28u;}
            continue;
        }
        if(l.w==0.||dot(c.front,l.xyz)<=0.){continue;}
        if(cam.frame.z>0.){
            // Many looks at slightly different places make soft shadows.
            let j=vec3f(rand(),rand(),rand())-.5;
            if(k==0u){l=vec4f(normalize(l.xyz+SOFT*j),l.w);}
            else if(k<3u){let to=l.xyz*l.w+j*vec3f(16.,3.,16.);let w=length(to);l=vec4f(to/w,w);}
        }
        if(!blocked(start,l.xyz,l.w-select(.1,1.,k>2u))){
            if(k<8u){c.lit|=15u<<(4u*k);}else{c.more|=15u<<(4u*(k-8u));}
        }
    }
    if(whole){c.gap=mix(open(at.p,at.n),1.,c.stair*.75);}
    chunk=0u;
    if(h.own>=WORKS){
        var b=h;on_ring=h.own==RING;
        if(on_ring){b=unturned(h);}
        grand=true;c.gap=open(blocks_at(b.p),b.n);grand=false;on_ring=false;
    }
    return c;
}
// Pixels that need rays of their own: how many groups of 64 there are, and then which.
struct Todo {groups:atomic<u32>,y:u32,z:u32,n:atomic<u32>,list:array<u32>}
@group(0) @binding(15) var<storage,read_write> todo:Todo;
fn cast_one(i:u32){
    let a=kept[i*KEPT];
    if((a.w&(1u<<12u))!=0u||a.z==0u){return;}
    let w=u32(cam.frame.x);
    aim(vec2u(i%w,i/w),i);seed=hash(seed+3u);
    let h=take_hit(i,a);
    let c=pack_cast(cast_at(h));
    let far=kept[i*KEPT+1u].z;
    kept[i*KEPT+1u]=vec4u(c.xy,far,c.z);
}
// One pixel in four.
@compute @workgroup_size(8,8)
fn cast_first(@builtin(global_invocation_id) half_:vec3u){
    let id=half_.xy*2u;
    if(all(id<vec2u(cam.frame.xy))){cast_one(index(id));}
}
// The others are the same where all four around them are, on one flat place. The rest go
// on a list, so that the next pass has nothing but work.
@compute @workgroup_size(8,8)
fn cast_between(@builtin(global_invocation_id) id:vec3u){
    let sub=id.xy&vec2u(1u);
    if(any(id.xy>=vec2u(cam.frame.xy))||all(sub==vec2u(0u))){return;}
    let i=index(id.xy);let a=kept[i*KEPT];
    if((a.w&(1u<<12u))!=0u||a.z==0u){return;}
    let from_=id.xy-sub;
    if(cam.frame.z==0.&&all(from_+2u<vec2u(cam.frame.xy))){
        let w=u32(cam.frame.x);let k0=index(from_);
        var same=true;var far=vec4f(0.);var gap=vec4f(0.);
        let first=kept[k0*KEPT+1u];
        for(var k=0u;k<4u&&same;k++){
            let n=k0+2u*(k&1u)+2u*w*(k>>1u);
            let b=kept[n*KEPT];let c=kept[n*KEPT+1u];
            // The way it faces, what it is on, which ship, and every light.
            same=b.y==a.y&&(b.z>>16u)==(a.z>>16u)&&((b.w^a.w)&0x1807u)==0u&&all(c.xy==first.xy)&&((c.w^first.w)&0xff00ffffu)==0u;
            far[k]=1./bitcast<f32>(b.x);gap[k]=f32((c.w>>16u)&255u);
        }
        if(same){
            let f=vec2f(sub)*.5;
            let share=vec4f((1.-f.x)*(1.-f.y),f.x*(1.-f.y),(1.-f.x)*f.y,f.x*f.y);
            // On one plane 1/t is even across the picture.
            let mid=1./bitcast<f32>(a.x);
            let apart=max(max(gap.x,gap.y),max(gap.z,gap.w))-min(min(gap.x,gap.y),min(gap.z,gap.w));
            if(abs(dot(far,share)-mid)<mid*.001&&apart<40.){
                kept[i*KEPT+1u].x=first.x;kept[i*KEPT+1u].y=first.y;
                kept[i*KEPT+1u].w=(first.w&0xff00ffffu)|(u32(dot(gap,share)+.5)<<16u);
                return;
            }
        }
    }
    let n=atomicAdd(&todo.n,1u);
    if(n%64u==0u){atomicAdd(&todo.groups,1u);}
    todo.list[n]=i;
}
@compute @workgroup_size(64)
fn cast_rest(@builtin(global_invocation_id) id:vec3u){
    if(id.x<atomicLoad(&todo.n)){cast_one(todo.list[id.x]);}
}
var<private> thrown:Cast;
fn lights_at(h:Hit,s:Surf,v:vec3f,lamps:bool)->Light{
    var out=Light(vec3f(0),vec3f(0),vec3f(0));
    if(lamps){out.lamp=LAMP*.6*(.8+.2*s.n.y);}
    for(var k=0u;k<SOURCES;k++){
        let through=lit_by(thrown,k);
        if(through<=0.||k==7u){continue;}
        let l=source(k,h.p);
        let nk=dot(s.n,l.xyz);
        if(l.w==0.||nk<=0.){continue;}
        let c=glow_of(k,h.p,l)*nk*through;
        if(k==0u){out.sun=c;}else{out.lamp+=c;}
        if(k<3u||k>7u){out.shine+=c*lobe(s,v,l.xyz);}
    }
    return out;
}
// A second look, along a reflection or a bounce.
fn glimpse(o:vec3f,d:vec3f)->vec3f{
    if(!FULL){return sheen(d);}
    let h=trace(o,d,500.);
    if(h.m==0u){return select(sky(d)*.5,sheen(d),fit().x>0.&&indoor(o)>0.);}
    if((h.m>=15u&&h.m<=18u)||h.m==26u||h.m==27u||h.m==28u||h.m==29u){return vec3f(.03);}
    let s=surf(h);
    let l=sunlight();var c=FILL;
    if(dot(h.n,l)>0.&&!blocked(h.p+h.n*.03,l,900.)){c+=SUN*dot(h.n,l);}
    c+=cabin_lamp()*.45*zone(h.p+h.n).y;
    return s.a*c+s.e;
}
// A collar, and a handle that leans to either side.
fn bat(h0:Hit,o:vec3f,d:vec3f,basis:mat3x3f,eye:vec3f,ray:vec3f,half:vec2f,thrown:f32)->Hit{
    var h=h0;
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let k=min(1.,half.y/.8);let y=bat_at(half);
    var best=slab(eye,inv,vec3f(.35-.48*k,y-.44*k,.2),vec3f(.35+.48*k,y+.44*k,.5));
    if(best.w<h.t){h=Hit(o+d*best.w,basis*best.xyz,94u,best.w,0u);}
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
            h=Hit(o+d*best.w,basis*n,select(94u,93u,tip),best.w,0u);
        }
    }
    return h;
}
fn handle_surf(h:Hit)->Surf{
    if(h.m==1089u){return Surf(vec3f(.02,.2,.6),.3,0.,vec3f(.01,.12,1.4),h.n);}
    let k=h.m-1090u;
    if(k==9u){return Surf(vec3f(.5,.5,.465),.95,0.,vec3f(0),h.n);}
    if(k==1u){return Surf(HANDLE_INK,.7,0.,HANDLE_INK*.3,h.n);}
    if(k==2u){return Surf(vec3f(.012),.9,0.,vec3f(0),h.n);}
    if(k==6u){return Surf(vec3f(.02,.4,.15),.3,0.,vec3f(.2,2.2,.6),h.n);}
    if(k==7u){return Surf(vec3f(.6,.15,.005),.3,0.,vec3f(1.5,.17,.005),h.n);}
    if(k==8u){return Surf(vec3f(.6,.03,.02),.3,0.,vec3f(3.4,.14,.06),h.n);}
    if(k==5u){return Surf(vec3f(.05),.3,0.,vec3f(0),h.n);}
    // Paint, worn and dirty at a scale to suit them.
    let grain=.8+.25*noise3(h.p*9.);let worn=smoothstep(.62,.8,noise3(h.p*3.1+5.));
    if(k==3u){return Surf(mix(HANDLE_GRIP,vec3f(.3),.45*worn)*grain,.45,.3*worn,HANDLE_GRIP*.05,h.n);}
    if(k==4u){return Surf(vec3f(.4,.4,.39)*grain*(1.-.35*worn),.35,.7,vec3f(0),h.n);}
    return Surf(HANDLE_PLATE*grain*(1.-.4*worn),.55,.2,vec3f(0),h.n);
}
fn shade(h:Hit,d:vec3f,lamps:bool)->vec3f{
    far_off=stay_away(h.t);
    let small=is_small(h);
    front=thrown.front;lift=h.p+h.n*.03;stair=thrown.stair;
    var flat_=h;
    // Paint runs on over the steps too.
    if(stair>0.){
        lift=h.p+front*1.6;
        if(h.own>0u){let a=axes(h.own);flat_.n=a*main_side(transpose(a)*front);}else{flat_.n=main_side(front);}
    }
    outer=thrown.outer;
    let mine=held;
    var s=surf(flat_);
    s.n=normalize(s.n+front-flat_.n);
    if(small){s=handle_surf(h);}
    seen_n=front;seen_m=f32(h.m);
    guide=f32(min(h.m,99u))*16.+dot(h.n,vec3f(1,2,3))+4.;
    // Letters are too small to be smoothed over.
    if(small){guide=5000.+f32(h.m);}
    if(h.m>=2000u){guide=f32(h.m)*8.+dot(h.n,vec3f(1,2,3));}
    let v=-d;
    var light=lights_at(h,s,v,lamps);
    light.lamp+=headlamp_at(h.p,s.n)*lit_by(thrown,7u);
    let gap=thrown.gap;
    var fill=FILL*cam.cfg.y;
    if(indoor(h.p+h.n)>0.){fill+=cabin_lamp()*.13;}
    // The same for a ship and for what came off it.
    fill+=STARLIGHT*outer;
    if(FULL&&BOUNCE>0.){
        // On the move there is no time for it, so the first look has about as much
        // as there is on average. That way nothing changes once the view is still.
        if(cam.frame.z>.5){fill+=BOUNCE*glimpse(lift,hemisphere(front));}
        else{fill+=BOUNCE*usual(h,front,gap);}
    }
    if(h.m==1090u||h.m==1092u){
        mark=100.5+f32(mine);
        extra=HANDLE_INK*(light.sun+light.lamp+fill*gap+.3);
    }
    if(h.m==1099u){
        // Tags of shelves have no light of their own.
        mark=100.5+f32(mine);
        extra=vec3f(.018,.018,.02)*(light.sun+light.lamp+fill*gap);
    }
    // Badges and tags are printed on by sharp.wgsl.
    if(h.m>=2000u){
        let k=(h.m-2000u)%32u;
        if(k==18u||k==22u){
            mark=200.5+f32(mine);
            extra=select(vec3f(.012,.014,.02),badge_ink(((h.m-2000u)/64u)%16u),k==18u)*(light.sun+light.lamp+fill*gap);
        }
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
// Moves a hit on a screen to the part of the flat picture that is seen there. See
// src/crt.rs, which has the same numbers.
fn tube(h0:Hit,d:vec3f)->Hit{
    var h=h0;
    if(deck>0u){return h;}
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
            let full=pane_size(b.w);
            if(abs(dot(r,cross(a.xyz,b.xyz)))<1.6&&x>-1.&&y>-1.&&x<full.x+1.&&y<full.y+1.){
                corner=c.xyz;u=a.xyz;w=b.xyz;size=full;break;
            }
        }
    }
    let out=cross(w,u);
    if(size.x<1.||dot(d,out)>=0.){return h;}
    let half_=size*.5;let deep=depth_of(size);
    let r=h.p-corner;let at=vec2f(dot(r,u),dot(r,w));
    // A look right at the seam of two cells can find the side of one. Only those at the
    // rim have a side that is seen.
    if(dot(h.n,out)<.5&&(any(at<vec2f(.1))||any(at>size-.1))){return h;}
    let lean=vec2f(dot(d,u),dot(d,w))/max(.1,abs(dot(d,out)));
    let q=bulge(at,lean,size);
    let c=bow(q);
    pane=select(1.,2.,max(abs(c.x),abs(c.y))>1.);
    pane_p=h.p;pane_q=q;
    pane_n=normalize(out+(u*q.x/half_.x+w*q.y/half_.y)*deep*2.2);
    let part=clamp(half_+half_*c,vec2f(.001),size-.001);
    h.p=corner+u*part.x+w*part.y+out*dot(r,out);
    return h;
}
// The picture as it comes through the glass, with the room reflected in it.
fn behind_glass(c0:vec3f,d:vec3f)->vec3f{
    if(pane==0.){
        if(mark<100.){mark=0.;}
        return c0;
    }
    var c=select(c0,RIM,pane>1.)*shadowed(pane_q);
    let own=c;
    deck=0u;feed=0.;
    let r=reflect(d,pane_n);
    let f=.016+.5*pow(1.-max(0.,dot(-d,pane_n)),5.);
    c+=min(glimpse(pane_p+pane_n*.6,r),vec3f(1.8))*f;
    // A soft window of light across the upper corner.
    let g=pane_q-vec2f(-.45,-.62);
    c+=vec3f(.022,.023,.025)*exp(-dot(g*vec2f(1.6,3.2),g*vec2f(1.6,3.2)));
    extra=c-own;
    return c;
}
// A page of a console, set in type by paint.rs.
fn glass(uv:vec2f,text:u32,picture:u32)->vec3f{
    // The repair bots, the depot and machines have the last pages, without pictures.
    let far=select(6u+(text-66040u)/56064u,10u+(text-290296u)/768u,text>=290296u);
    let k=select((text-5856u)/768u,far,text>=66040u);
    return glowing(textureSampleLevel(sheets,even,uv/vec2f(32.,24.),i32(k),0.).rgb);
}
// Names on the screens at the helm.
fn label(q:vec2f,word:u32)->vec3f{
    let g=vec2u(shape_at(fract(q)));
    return named(f32(shapes[((word&127u)-32u)*LETTER*LETTER+g.y*LETTER+g.x])/255.,word/256u);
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
