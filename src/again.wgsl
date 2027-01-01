// Shortcuts that let the picture have every pixel of the window. It goes after common.wgsl.
//
// First, one pixel in four is traced. The ones between are on the same face as those around
// them where these agree, and the rest are traced as well. Then the light of a place is
// taken over from the last picture, wherever that place was in it. One block of four pixels in
// sixteen is lit anew each time, and so is whatever could not be seen before. Four that are on
// one face share a look at what shades them.
struct Old {
    info:vec4f, // whether there is a last picture, the half that is written now, which pixels are due
    eye:vec4f, // and works_state(), for how far the ring of a station had turned
    forward:vec4f,right:vec4f,up:vec4f,mid:vec4f,
    basis_x:vec4f,basis_y:vec4f,basis_z:vec4f,
    frame:vec4f, // its size, and how many looks it had had
    ships:array<vec4f,14>, // as in Ship: the pivot and whether it was there, and the turn
}
@group(0) @binding(20) var<storage,read> old:Old;
// For the last picture and for this one: light, and then how far away it is, what it is
// on, how much of it is from lamps that move, and how often it was looked at.
@group(0) @binding(21) var<storage,read_write> lights:array<vec2u>;
// A color in one number, with a common exponent.
fn pack_light(c0:vec3f)->u32{
    let c=clamp(c0,vec3f(0.),vec3f(65000.));
    let e=max(ceil(log2(max(max(c.r,max(c.g,c.b)),1e-5)*1.002)),-15.);
    let q=vec3u(min(c*exp2(9.-e)+.5,vec3f(511.)));
    return q.r|(q.g<<9u)|(q.b<<18u)|(u32(e+15.)<<27u);
}
fn unpack_light(k:u32)->vec3f{return vec3f(vec3u(k&511u,(k>>9u)&511u,(k>>18u)&511u))*exp2(f32(k>>27u)-24.);}
// 12 bits for how far away it is, 8 for the name, 4 for the lamps, 2 for how often or how old, and 3
// each for how far from the middle of the pixel it was looked at, to the right and down.
fn pack_place(far:u32,name:u32,lamp:f32,n:u32,off:vec2f)->u32{
    let o=vec2u(clamp(round(off*6.)+3.,vec2f(0.),vec2f(6.)));
    return (far<<20u)|(name<<12u)|(u32(lamp*15.+.5)<<8u)|(n<<6u)|(o.x<<3u)|o.y;
}
fn far_step(far:f32)->f32{return min(log2(1.+far)*240.,4095.);}
fn name_in(place:u32)->u32{return (place>>12u)&255u;}
fn off_in(place:u32)->vec2f{return (vec2f(f32((place>>3u)&7u),f32(place&7u))-3.)/6.;}
fn half_at(k:u32)->u32{return k*(arrayLength(&lights)/2u);}
fn pixels()->u32{return u32(cam.frame.x)*u32(cam.frame.y);}
// Four lists of pixels, one behind the other in `todo`: to be traced, to be lit, those with
// something in front of them, and those that look for what shades them.
fn enlist(k:u32,i:u32){
    let n=atomicAdd(&todo.rows[k].n,1u);
    if(n%64u==0u){atomicAdd(&todo.rows[k].groups,1u);}
    todo.list[k*pixels()+n]=i;
}
fn listed(k:u32,n:u32)->u32{return todo.list[k*pixels()+n];}
fn spot(i:u32)->vec2u{let w=u32(cam.frame.x);return vec2u(i%w,i/w);}
@compute @workgroup_size(8,8)
fn see_first(@builtin(global_invocation_id) half_:vec3u){
    let id=half_.xy*2u;
    if(all(id<vec2u(cam.frame.xy))){see_one(id);}
}
// Screens, windows, letters and switches: anything that is more than a face with a color.
fn is_plain(m:u32)->bool{
    if(m>=1089u&&m<1100u){return m!=1089u&&m!=1090u&&m!=1092u&&m!=1099u;}
    if(m>=2000u){let k=(m-2000u)%32u;return k!=18u&&k!=22u;}
    return !(m>=15u&&m<30u&&m!=19u&&m!=20u&&m!=21u&&m!=25u);
}
// Four pixels, of which the first has been traced. If the first of the blocks beside and
// below this one are on the same face, so are the others here.
@compute @workgroup_size(8,8)
fn see_quad(@builtin(global_invocation_id) half_:vec3u){
    let from_=half_.xy*2u;let size=vec2u(cam.frame.xy);
    if(any(from_>=size)){return;}
    let w=size.x;let k0=index(from_);
    let a=kept[k0];
    let m=a.z&65535u;let own=a.z>>16u;let hull=own==0u&&m<256u;
    if(all(from_+2u<size)&&quad_beyond(from_,k0,a)){return;}
    var here=array<vec4u,4>(a,vec4u(0u),vec4u(0u),vec4u(0u));
    var shown=vec4u(a.w>>24u,0u,0u,0u);
    // Nothing special about any of them.
    var even_=cam.cfg.w==0.&&all(from_+2u<size)&&(a.w&0x7e00u)==0u&&(m==0u||is_plain(m));
    aim(from_,k0);
    let first=take_hit(k0,a);
    var o=ray_o;
    if(deck>0u){o=over(o);}
    let n=first.n;let plane=dot(n,first.p);
    for(var k=1u;k<4u&&even_;k++){
        let id=from_+2u*vec2u(k&1u,k>>1u);let i=index(id);let b=kept[i];
        shown[k]=b.w>>24u;
        even_=b.y==a.y&&((b.w^a.w)&(0xffffffu^SHARES^ONLY_ASKS))==0u&&(b.w>>24u==0u)==(a.w>>24u==0u)&&(b.z>>16u)==own&&(b.z==a.z||(hull&&(b.z&65535u)<256u));
        if(!even_||m==0u){continue;}
        aim(id,i);
        var d=ray_d;
        if(deck>0u){d=along(d);}
        even_=abs(dot(n,o+d*bitcast<f32>(b.x))-plane)<.05;
    }
    for(var k=1u;k<4u;k++){
        let id=from_+vec2u(k&1u,k>>1u);
        if(any(id>=size)){continue;}
        let i=index(id);
        var good=even_;
        if(good&&m!=0u){
            aim(id,i);
            var d=ray_d;
            if(deck>0u){d=along(d);}
            let slant=dot(n,d);let t=(plane-dot(n,o))/slant;
            good=slant<-.01&&t>0.;
            var what=m;
            if(good&&hull){
                // There has to be a cell with nothing in front of it.
                let p=o+d*t;let c=vec3i(floor(p-n*.4));
                good=solid(c)&&!solid(vec3i(floor(p+n*.4)));
                if(good){
                    what=material(vec3u(c),counts[brick(vec3u(c))+slot()*BRICKS]);
                    good=what!=10u&&is_plain(what);
                }
            }
            here[k]=vec4u(bitcast<u32>(t),a.y,what|(own<<16u),a.w);
        }else if(good){here[k]=a;}
        if(good){
            // The lines of a screen go on in between.
            here[k].w=(a.w&0xffffffu)|((select(shown.x+shown[k],shown.y+shown.z,k==3u)/2u)<<24u);
            kept[i]=here[k];
        }else{here[k]=vec4u(0u);enlist(0u,i);}
    }
    // The light, if all of them are at one place. Then one look at the last picture is
    // enough to know where each was.
    aim(from_,k0);
    let lamp=moving_light(first);
    let name=name_of(first,a.w);
    var at=vec3f(0.);
    if(name!=0u&&old.info.x>0.){at=before(first);}
    let own_=again_one(from_,k0,a,first,name,lamp,at);var lit=own_;
    if(!even_){if(lit){enlist(3u,k0);}return;}
    for(var k=1u;k<4u;k++){
        let b=here[k];
        if(b.x==0u){continue;}
        let id=from_+vec2u(k&1u,k>>1u);let i=index(id);
        var h=first;h.m=b.z&65535u;h.t=bitcast<f32>(b.x);
        feed=f32(b.w>>24u)/255.;
        var its=name;
        if(h.m!=m){its=name_of(h,b.w);}
        let too=again_one(id,i,b,h,its,lamp,select(vec3f(0.),vec3f(at.xy+vec2f(vec2u(k&1u,k>>1u)),at.z+h.t-first.t),at.z>0.));
        if(too){kept[i].w=b.w|SHARES;}
        lit=lit||too;
    }
    if(lit){kept[k0].w=a.w|SHARES|select(ONLY_ASKS,0u,own_);enlist(3u,k0);}
}
@compute @workgroup_size(64)
fn again_rest(@builtin(global_invocation_id) id_:vec3u){
    if(id_.x>=atomicLoad(&todo.rows[0].n)){return;}
    let i=listed(0u,id_.x);let id=spot(i);
    aim(id,i);
    let a=kept[i];let h=take_hit(i,a);let name=name_of(h,a.w);
    var at=vec3f(0.);
    if(name!=0u&&old.info.x>0.){at=before(h);}
    if(again_one(id,i,a,h,name,moving_light(h),at)){enlist(3u,i);}
}
@compute @workgroup_size(64)
fn see_rest(@builtin(global_invocation_id) id:vec3u){
    if(id.x<atomicLoad(&todo.rows[0].n)){see_one(spot(listed(0u,id.x)));}
}
// What a place is on, in one number, or 0 for what has to be lit anew each time.
fn name_of(h:Hit,flags:u32)->u32{
    if(bent>0u||(flags&0x5e00u)!=0u||lined||!is_plain(h.m)){return 0u;}
    if(feed>0.&&distance(ray_o,cam.eye.xyz)>.01){return 0u;}
    let ship=select(cam.fleet.y,fleet.ships[max(deck,1u)-1u].at.w,deck>0u);
    if(h.m==0u){return 1u;}
    var n=h.n;
    if(h.own==RING){n=unturned(h).n;}
    return 2u+hash(fold(n)^hash((h.m|(h.own<<16u))+u32(ship)*77773u))%253u;
}
// Light from what moves by itself: the lamp on a helmet, and blasts.
fn moving_light(h:Hit)->f32{
    if(h.m==0u){return 0.;}
    var sum=0.;
    if(cam.frame.w>0.&&deck==0u&&feed==0.){sum+=headlamp_at(h.p,h.n);}
    for(var k=8u;k<8u+u32(airs[0].y);k++){
        let l=source(k,h.p);
        if(l.w>0.){sum+=max(0.,dot(h.n,l.xyz))*dot(glow_of(k,h.p,l),vec3f(.3,.6,.1));}
    }
    return sum/(.4+sum);
}
// Where a place was in the last picture, in pixels, and how far away. Behind the eye is 0.
fn before(h:Hit)->vec3f{
    var to:vec3f;
    if(h.m==0u){
        let way=world(ray_d);
        to=vec3f(dot(old.basis_x.xyz,way),dot(old.basis_y.xyz,way),dot(old.basis_z.xyz,way))*1e5;
    }else{
        var p=h.p;
        if(h.own==RING){
            // Back by as much as it has turned since.
            let mid=vec3f(DIM)*.5;let v=reel(p-mid,1.);
            let c=cos(old.eye.w-2.);let s=sin(old.eye.w-2.);
            p=vec3f(c*v.x-s*v.y,c*v.y+s*v.x,v.z)+mid;
        }
        if(deck>0u){
            let at=old.ships[2u*deck-2u];let q=old.ships[2u*deck-1u];
            if(at.w==0.){return vec3f(0.);}
            p=old.mid.xyz+turn(vec4f(-q.xyz,q.w),p-at.xyz);
        }
        to=p-old.eye.xyz;
    }
    let deep=dot(to,old.forward.xyz);
    if(deep<=.01){return vec3f(0.);}
    let seen=vec2f(dot(to,old.right.xyz),-dot(to,old.up.xyz))/(deep*old.forward.w);
    // The other way through the glass of the helmet.
    var at=seen;
    if(old.up.w!=0.){
        // Newton's way, since the plain one is far off at the rim.
        let bent=length(seen/vec2f(1.7777778,1.));var r=bent;let k=old.up.w;
        for(var j=0;j<4;j++){
            let out=max(r-.45,0.)/.55;
            r-=(r*(1.+k*out*out)-bent)/(1.+k*out*out+2.*k*r*out/.55);
        }
        at=seen*(r/max(bent,1e-5));
    }
    return vec3f((at*old.frame.y+old.frame.xy)*.5,length(to));
}
const TURNS=array<u32,16>(0u,8u,2u,10u,12u,4u,14u,6u,3u,11u,1u,9u,15u,7u,13u,5u);
// Sky that is seen by way of a wormhole changes slowly from one pixel to the next, so what
// is between four rays that ended there need not be followed all the way.
fn quad_beyond(from_:vec2u,k0:u32,a:vec4u)->bool{
    if((a.z&65535u)!=0u||(a.w&0x7e00u)!=0x2000u||a.w>>24u!=0u){return false;}
    var ways:array<vec3f,4>;var glows:array<vec3f,4>;var side=0u;
    for(var k=0u;k<4u;k++){
        let i=index(from_+2u*vec2u(k&1u,k>>1u));let b=kept[i];
        if(b.z!=a.z||b.w!=a.w){return false;}
        get_more(i);
        if(k==0u){side=bent;}
        if(bent==0u||bent!=side||pane>0.||mark>0.){bent=0u;return false;}
        ways[k]=unfold(kept[seldom(i)+4u].w);glows[k]=extra;
        if(dot(ways[k],ways[0])<.998){bent=0u;return false;}
    }
    for(var k=0u;k<4u;k++){
        let id=from_+vec2u(k&1u,k>>1u);let i=index(id);
        if(k>0u){
            let t=vec2f(vec2u(k&1u,k>>1u))*.5;
            // What is behind each of the four is known, and the rest starts where the first does.
            get_more(k0);ray_o=bitcast<vec3f>(kept[seldom(k0)+4u].xyz);
            ray_d=normalize(mix(mix(ways[0],ways[1],t.x),mix(ways[2],ways[3],t.x),t.y));
            extra=mix(mix(glows[0],glows[1],t.x),mix(glows[2],glows[3],t.x),t.y);
            kept[i]=a;put_more(i);
        }
        if(again_one(id,i,a,Hit(vec3f(0.),vec3f(0.),0u,1e5,0u),0u,0.,vec3f(0.))){enlist(3u,i);}
    }
    bent=0u;extra=vec3f(0.);
    return true;
}
// Take the light of a pixel from the last picture, or put it on the list and say so.
fn again_one(id:vec2u,i:u32,a:vec4u,h:Hit,name:u32,lamp:f32,at:vec3f)->bool{
    let now=half_at(u32(old.info.y))+i;
    if(is_airy(a)){enlist(2u,i);}
    let far=far_step(select(bitcast<f32>(a.x),1e5,h.m==0u));
    var last=vec2u(0u);var off=vec2f(0.);
    if(name!=0u&&at.z>0.){
        // Of the four around it the one that was looked at closest to here. What it is off
        // by is kept, or it would add up from picture to picture.
        let to=at.xy-shake;let q=vec2i(floor(to));let size=vec2i(old.frame.xy);
        let side=select(vec2i(-1),vec2i(1),fract(to)>vec2f(.5));
        let was=far_step(select(at.z,1e5,h.m==0u));
        let start=half_at(1u-u32(old.info.y));var best=.95;
        for(var k=0;k<4&&best>.3;k++){
            let p=q+side*vec2i(k&1,k>>1u);
            if(any(p<vec2i(0))||any(p>=size)){continue;}
            let one=lights[start+u32(p.x)+u32(p.y)*u32(size.x)];
            // Steps are .3 percent, or a fiftieth of a cell close by.
            if(name_in(one.y)!=name||abs(f32(one.y>>20u)+.5-was)>3.){continue;}
            let o=off_in(one.y)+vec2f(p)+.5-to;let much=max(abs(o.x),abs(o.y));
            if(much<best){best=much;last=one;off=o;}
        }
    }
    let turn_=TURNS[((id.x>>1u)&3u)+4u*((id.y>>1u)&3u)];
    // While the view is still, `n` is how many looks there are in it. Otherwise it is how old
    // they are, in steps of eight pictures: what moves along can miss its turn for long.
    var n=(last.y>>6u)&3u;
    if((old.frame.w>0.)!=(cam.frame.z>0.)){n=0u;}
    if(cam.frame.z==0.&&((turn_^u32(old.info.z))&7u)==0u){n+=1u;}
    let due=turn_==u32(old.info.z)||(cam.frame.z==0.&&n>2u);
    n=min(n,3u);
    let was=f32((last.y>>8u)&15u)/15.;
    let found=name_in(last.y)!=0u;
    if(!found||due||abs(was-lamp)>.08+.15*lamp){
        // What was there goes along until it is lit.
        lights[now]=vec2u(last.x,pack_place(u32(far),select(0u,name,found),lamp,n,off));
        enlist(1u,i);
        return true;
    }
    lights[now]=vec2u(last.x,pack_place(u32(far),name,lamp,n,off));
    var c=unpack_light(last.x);
    guide=0.;
    if(h.m>=2000u){guide=f32(h.m)*8.+dot(h.n,vec3f(1,2,3));}
    else if(h.m!=0u){guide=f32(min(h.m,99u))*16.+dot(h.n,vec3f(1,2,3))+4.;}
    if(feed>0.){c=on_screen(c);}
    if(is_airy(a)){put(i,c,0.,guide);}else{keep_sample(i,c,guide);}
    return false;
}
// Called with new light. While the view is still, it is evened out over several looks.
fn keep_light(new_:vec3f,i:u32,h:Hit,flags:u32)->vec3f{
    let now=half_at(u32(old.info.y))+i;
    let last=lights[now];
    var c=new_;var n=0u;
    if(name_in(last.y)!=0u&&cam.frame.z>0.){
        n=min(((last.y>>6u)&3u)+1u,3u);
        // One look at a soft shadow is all or nothing, so it counts for less and less.
        c=mix(unpack_light(last.x),c,array<f32,4>(1.,.6,.35,.15)[n]);
    }
    // This time from the middle: 27 is 3 and 3.
    lights[now]=vec2u(pack_light(c),(last.y&0xfff00f00u)|(name_of(h,flags)<<12u)|(n<<6u)|27u);
    return c;
}
@compute @workgroup_size(64)
fn light_rest(@builtin(global_invocation_id) id:vec3u){
    if(id.x<atomicLoad(&todo.rows[1].n)){light_one(spot(listed(1u,id.x)));}
}
@compute @workgroup_size(64)
fn air_rest(@builtin(global_invocation_id) id:vec3u){
    if(id.x<atomicLoad(&todo.rows[2].n)){air_one(spot(listed(2u,id.x)));}
}
