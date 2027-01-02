// Shared camera and output for the window and offscreen captures.
struct Body {center:vec4f,size:vec4f,x:vec4f,y:vec4f,z:vec4f}
struct View {
    eye: vec4f, forward: vec4f, right: vec4f, up: vec4f,
    sun: vec4f, // direction and manual exposure
    basis_x:vec4f, basis_y:vec4f, basis_z:vec4f,
    ship:vec4f, // position in metres
    pod:array<vec4f,4>, // end Z, light, pack, connection
    fleet:vec4f, // number of other ships, slot of this one
    frame: vec4f, gun:vec4f,tool:vec4f, // dimensions, history length, lamps
    cfg:vec4f, // tile ship or 2 for a station, ambient scale, drive on, cutaway height
    mid:vec4f, // cell at the ship's position
    num:vec4f, // panels, guns, placement frame, camera in a torpedo
    lit:array<vec4f,7>, // one bit per tile
    box_lo:vec4f, box_hi:vec4f,
    panels:array<vec4f,48>, // corner and material, column direction, row direction
    sys:vec4f, // radiator glow, loose items, floodlights, brightness of the cabin lights
    items:array<vec4f,168>, // center and half width, rotation, color
    lamps:array<vec4f,8>, // position, direction
    glow:vec4f, // lines, and whether anything is in the air. Sparks are in sparks.wgsl
    sparks:array<vec4f,128>, // start and radius, end and strength (negative is blue)
    feeds:array<vec4f,7>, // working screens, one bit per tile
    monitors:array<vec4f,40>, // screens at the desk in use, five rows each, and the glass of
        // the sensor station while it looks outside. See main.rs
    beacons:array<vec4f,7>, // emergency lights that are lit, one bit per tile
    space:array<vec4f,78>, // what the system looks like, see space.wgsl
    place:vec4f, // where in the system this is, and how far off everything begins to show
    shine:vec4f, // color of the light of the star
    // The wormhole of a station, see wormhole.rs. All of it is in cells of the station: the
    // middle and how far it is open, the sides of its ring with the size of a block, the
    // time, and whether the ship is inside. Then on which side of it the ship is and how far
    // from the middle, and the radius of the throat, where space gets flat, and how far off
    // that is.
    gate:vec4f,gate_x:vec4f,gate_y:vec4f,gate_z:vec4f,gate_n:vec4f,gate_r:vec4f,
    // As above, in the system on the other side.
    far_space:array<vec4f,78>,far_x:vec4f,far_y:vec4f,far_z:vec4f,far_place:vec4f,far_shine:vec4f,
}
const DIM=vec3u(448,448,512);
@group(0) @binding(0) var<uniform> cam: View;
@group(0) @binding(1) var<storage,read> cells: array<u32>;
@group(0) @binding(2) var<storage,read> counts: array<u32>;
@group(0) @binding(3) var<storage,read_write> history: array<vec2u>; // see keep_sample()
@group(0) @binding(4) var<storage,read> ui:array<u32>;
@group(0) @binding(5) var<storage,read> pieces:array<u32>;
// Another ship: the pivot of the one that the eye is on in its cells and its slot, the
// turn from here to there, and the sun in its axes. Then as in View, and the box that
// its cells are in.
struct Ship {at:vec4f,turn:vec4f,sun:vec4f,cfg:vec4f,sys:vec4f,lo:vec4f,hi:vec4f,lit:array<vec4f,7>}
// Guns of all ships: pivot and intact, orientation, then pulse, start, end and shape of
// the barrels. Then boxes of haze: a corner and how thick, the other and the ship.
struct Fleet {ships:array<Ship,7>,guns:array<vec4f,GUN_ROWS>,haze:array<vec4f,HAZE_ROWS>}
@group(0) @binding(6) var<storage,read> fleet:Fleet;
// What one pass leaves for the next, six rows to a pixel. See next_row().
@group(0) @binding(12) var<storage,read_write> kept:array<vec4u>;
// Everything that moves, as a tree of boxes. See tree.rs. Then the pieces among it.
struct Things {nodes:array<vec4f,NODE_ROWS>,parts:array<Body>}
@group(0) @binding(14) var<storage,read> things:Things;
// One bit for each cell that light does not get through, 16 numbers to a brick. Much
// quicker to look at than the cells, as far more of it fits in the cache.
@group(0) @binding(13) var<storage,read> bits:array<u32>;
// Ship whose cells and lights are being looked at. 0 is the one that the eye is on, and
// the others count from 1.
var<private> deck:u32=0u;
// Distance to what this pixel shows.
var<private> depth:f32=1e6;
// Brightness of the screen this pixel is seen on, or 0 if seen directly.
var<private> feed:f32=0.;
// Ray this pixel is seen along. A camera has its own.
var<private> ray_o:vec3f;
var<private> ray_d:vec3f;
const BRICKS=200704u;
// From here on a brick is empty, and the rest is how many around it are as well.
const HOLLOW=0x80000000u;
// Set for a brick with windows in it. Below that is its place in the store, from 1.
const PANES=0x40000000u;
const PLACE=0x3fffffffu;
// A place or a direction in cells of the ship on deck.
fn over(p:vec3f)->vec3f{let s=fleet.ships[deck-1u];return s.at.xyz+turn(s.turn,p-cam.mid.xyz);}
fn along(d:vec3f)->vec3f{return turn(fleet.ships[deck-1u].turn,d);}
// Whether the large blocks around a station are looked at instead of its own cells. See
// src/works.rs: they are eight times as large, and have the last place in the store.
var<private> grand:bool=false;
const WORKS=4000u;
// The ring among them turns, and has a place of its own after that.
var<private> on_ring:bool=false;
const RING=4001u;
fn works_state()->f32{return select(cam.fleet.w,fleet.ships[max(deck,1u)-1u].lo.w,deck>0u);}
fn has_works()->bool{return works_state()>0.;}
// Into the axes of the ring, and back out with `way` -1.
fn reel(v:vec3f,way:f32)->vec3f{
    let a=works_state()-2.;let c=cos(a);let s=sin(a)*way;
    return vec3f(c*v.x+s*v.y,c*v.y-s*v.x,v.z);
}
// A hit on the ring where it would be if that had not turned.
fn unturned(h:Hit)->Hit{
    var at=h;let mid=vec3f(DIM)*.5;
    at.p=reel(h.p-mid,1.)+mid;at.n=round(reel(h.n,1.));
    return at;
}
fn blocks_at(p:vec3f)->vec3f{let mid=vec3f(DIM)*.5;return (p-mid)/select(8.,cam.gate_x.w,on_gate)+mid;}
// The ring of a wormhole stands still, turned to one side, and is made of larger blocks.
var<private> on_gate:bool=false;
const GATE=4002u;
fn into_gate(d:vec3f)->vec3f{return vec3f(dot(d,cam.gate_x.xyz),dot(d,cam.gate_y.xyz),dot(d,cam.gate_z.xyz));}
fn out_of_gate(d:vec3f)->vec3f{return cam.gate_x.xyz*d.x+cam.gate_y.xyz*d.y+cam.gate_z.xyz*d.z;}
// A hit on it in its own axes, in cells from the middle of its blocks.
fn ungated(h:Hit)->Hit{
    var at=h;
    at.p=into_gate(h.p-cam.gate.xyz)+vec3f(DIM)*.5;at.n=round(into_gate(h.n));
    return at;
}
fn scaffold(o:vec3f,d:vec3f,most:f32)->Hit{
    grand=true;
    var h=mainHull(blocks_at(o),d/8.,most);
    if(h.m!=0u){h.own=WORKS;}
    if(works_state()>=2.){
        let mid=vec3f(DIM)*.5;
        on_ring=true;
        let r=mainHull(reel(blocks_at(o)-mid,1.)+mid,reel(d/8.,1.),select(most,h.t,h.m!=0u));
        on_ring=false;
        if(r.m!=0u){h=r;h.own=RING;h.n=reel(r.n,-1.);}
    }
    if(works_state()>=2.){
        let mid=vec3f(DIM)*.5;
        let b=cam.gate_x.w;let eye=into_gate(o-cam.gate.xyz)/b;let ray=into_gate(d)/b;
        let near=select(most,h.t,h.m!=0u);let size=vec3f(mid.xy,f32(min(DIM.x,DIM.y))*.035+80.);
        if(boxed(eye,ray,-size,size,near)){
            on_gate=true;
            let r=mainHull(eye+mid,ray,near);
            on_gate=false;
            if(r.m!=0u){h=r;h.own=GATE;h.n=out_of_gate(r.n);}
        }
    }
    grand=false;
    // A brick is looked through to its end, which may be behind what is in the way.
    if(h.t>=most){h.m=0u;}
    if(h.m!=0u){h.m+=1200u;h.p=o+d*h.t;}
    return h;
}
fn slot()->u32{if(grand){return select(select(8u,9u,on_ring),10u,on_gate);}if(deck==0u){return u32(cam.fleet.y);}return u32(fleet.ships[deck-1u].at.w);}
fn sunlight()->vec3f{if(deck==0u){return cam.sun.xyz;}return fleet.ships[deck-1u].sun.xyz;}
fn fit()->vec4f{if(deck==0u){return cam.cfg;}return fleet.ships[deck-1u].cfg;}
fn plant()->vec4f{if(deck==0u){return cam.sys;}return fleet.ships[deck-1u].sys;}
var<private> guide:f32;
// What display.wgsl draws again here, at the resolution of the window: 0 is nothing,
// from 1 on a panel, from 20 a screen at the desk and from 100 a switch. The part after
// the point says how far in front of its corner the glass is. Only for looks with SHARP.
var<private> mark:f32=0.;
// Light that does not come from what is drawn again, or the color of its ink.
var<private> extra:vec3f;
// The glass of a tube: 0 is no glass, 1 its picture and 2 the dark rim around that.
var<private> pane:f32=0.;
var<private> pane_p:vec3f;
var<private> pane_n:vec3f;
var<private> pane_q:vec2f;
fn remark(id:f32,p:vec3f,corner:vec3f,across:vec3f,down:vec3f){
    let off=dot(p-corner,cross(down,across));
    mark=id+(clamp(off,-1.9,1.9)+2.)*.22;
}

// `own` tells which moving thing it is on: 1 and up for `parts`, from 1001 `items` and
// from 2001 guns. It is 0 for what is part of a ship, and for people.
struct Hit { p:vec3f, @size(16) n:vec3f, m:u32, t:f32, own:u32 }
// The axes of a moving thing.
fn axes(own:u32)->mat3x3f{
    if(own==WORKS){return mat3x3f(1.,0.,0.,0.,1.,0.,0.,0.,1.);}
    if(own==GATE){return mat3x3f(cam.gate_x.xyz,cam.gate_y.xyz,cam.gate_z.xyz);}
    if(own==RING){return mat3x3f(reel(vec3f(1,0,0),-1.),reel(vec3f(0,1,0),-1.),vec3f(0,0,1));}
    if(own>2000u){
        let q=fleet.guns[3u*(own-2001u)+1u];
        return mat3x3f(turn(q,vec3f(1,0,0)),turn(q,vec3f(0,1,0)),turn(q,vec3f(0,0,1)));
    }
    if(own>1000u){
        let q=cam.items[3u*(own-1001u)+1u];
        return mat3x3f(turn(q,vec3f(1,0,0)),turn(q,vec3f(0,1,0)),turn(q,vec3f(0,0,1)));
    }
    let b=things.parts[own-1u];
    return mat3x3f(b.x.xyz,b.y.xyz,b.z.xyz);
}
// Where a hit is in the axes of what it is on, so that the texture comes along when that
// moves. Pieces of a ship count from where they were in it, and look as they did there.
fn home(h:Hit)->Hit{
    if(h.own==0u||h.own>=WORKS){return h;}
    var at=h;let back=transpose(axes(h.own));
    at.n=round(back*h.n);
    if(h.own>2000u){at.p=back*(h.p-fleet.guns[3u*(h.own-2001u)].xyz)+128.;}
    else if(h.own>1000u){at.p=back*(h.p-cam.items[3u*(h.own-1001u)].xyz)+64.;}
    else{
        let b=things.parts[h.own-1u];let low=u32(b.y.w);
        at.p=back*(h.p-b.center.xyz)+.5*b.size.xyz/max(1.,b.x.w)+vec3f(f32(low%512u),f32(low/512u),b.z.w);
    }
    return at;
}
fn brick(c:vec3u)->u32 {return c.x/8u + 56u*(c.y/8u + 56u*(c.z/8u));}
// `b` is the place of the brick in the store, from 1.
fn material(c:vec3u,b:u32)->u32{
    let i=((b&PLACE)-1u)*512u + c.x%8u+8u*(c.y%8u+8u*(c.z%8u));
    return (cells[i/4u]>>((i%4u)*8u))&255u;
}
fn filled(c:vec3u,b:u32)->bool{
    let q=c&vec3u(7u);
    return ((bits[((b&PLACE)-1u)*16u+q.z*2u+(q.y>>2u)]>>(q.x+8u*(q.y&3u)))&1u)!=0u;
}
// Whether a ray gets to a box within some distance.
fn boxed(o:vec3f,d:vec3f,lo:vec3f,hi:vec3f,most:f32)->bool{
    let inv=1./select(d,vec3f(1e-7),abs(d)<vec3f(1e-7));
    let a=(lo-o)*inv;let b=(hi-o)*inv;
    let s=min(a,b);let e=max(a,b);
    let near=max(0.,max(s.x,max(s.y,s.z)));
    return near<=min(most,min(e.x,min(e.y,e.z)));
}
fn axis(v:vec3f,k:f32)->vec3f{
    if(v.x==k){return vec3f(1,0,0);}
    if(v.y==k){return vec3f(0,1,0);}
    return vec3f(0,0,1);
}
// Skip empty 8^3 bricks, otherwise step to the nearest cell face.
// Recompute t from the original ray to avoid accumulating roundoff.
// Whether windows are being looked for, and the one found: how it faces, how far it is
// and which ship it is on.
var<private> glazing:bool=false;
var<private> glazed:vec4f=vec4f(0.,0.,0.,1e6);
var<private> glazed_deck:u32=0u;
fn mainHull(start:vec3f,dir:vec3f,most:f32)->Hit{
    // Begin at the box. Far away, single cells are lost to rounding.
    let e=select(dir,vec3f(0.0000001),abs(dir)<vec3f(1e-7));
    let c0=-start/e;let c1=(vec3f(DIM)-start)/e;
    let c2=min(c0,c1);
    let skip=max(0.,max(c2.x,max(c2.y,c2.z))-2.);
    if(skip>=most){return Hit(start,vec3f(0),0u,most,0u);}
    let o=start+e*skip;let limit=most-skip;
    let store=slot()*BRICKS;
    let d=select(dir,vec3f(0.0000001),abs(dir)<vec3f(1e-7));
    let inv=1.0/d;
    let a=-o*inv;
    let b=(vec3f(DIM)-o)*inv;
    let lo=min(a,b);let hi=max(a,b);
    let near=max(lo.x,max(lo.y,lo.z));
    var t=max(0.,near);
    let far=min(limit,min(hi.x,min(hi.y,hi.z)));
    var n=-sign(d)*axis(lo,near);
    let positive=step(vec3f(0),d);
    let ahead=vec3i(sign(d));let pace=abs(inv);
    if(t>=far){return Hit(o,vec3f(0),0u,most,0u);}
    var c=vec3i(floor(o+d*t+sign(d)*0.00006103515625));
    for(var j=0;j<400;j++){
        if(any(c<vec3i(0))||any(c>=vec3i(DIM))){break;}
        let id=counts[brick(vec3u(c))+store];
        if(id==0u||id>=HOLLOW){
            // Nothing here, and nothing in so many bricks all around.
            let wide=i32(max(id&255u,1u));let b=c/8;
            let face=select(vec3f((b-wide+1)*8),vec3f((b+wide)*8),d>vec3f(0));
            let next=(face-o)*inv;
            t=min(next.x,min(next.y,next.z));
            let side=axis(next,t);
            n=-sign(d)*side;
            if(t>=far){break;}
            // Rounding decides nothing about the side that it left through.
            let at=vec3i(floor(o+d*t));let edge=vec3i(face)-select(vec3i(1),vec3i(0),d>vec3f(0));
            c=select(clamp(at,(b-wide+1)*8,(b+wide)*8-1),edge,side>vec3f(.5));
            continue;
        }
        let b=c>>vec3u(3u);let panes=glazing&&(id&PANES)!=0u;
        // The nearest side of three each time, without working out where that is again.
        var next=(vec3f(c)+positive-o)*inv;
        let first=((id&PLACE)-1u)*16u;
        for(var k=0;k<24;k++){
            let q=vec3u(c&vec3i(7));
            if((bits[first+q.z*2u+(q.y>>2u)]&(1u<<(q.x+8u*(q.y&3u))))!=0u){
                return Hit(o+d*t,n,material(vec3u(c),id),t+skip,0u);
            }
            // The first window in the way, for its glare.
            if(panes&&t+skip<glazed.w&&material(vec3u(c),id)==10u){glazed=vec4f(n,t+skip);glazed_deck=deck;}
            let x=next.x<=min(next.y,next.z);let y=!x&&next.y<=next.z;
            t=min(next.x,min(next.y,next.z));
            let side=vec3f(f32(x),f32(y),f32(!x&&!y));
            n=-side*vec3f(ahead);
            next+=side*pace;
            c+=ahead*vec3i(side);
            let gone=c^(b*8);
            if((u32(gone.x)|u32(gone.y)|u32(gone.z))>7u){break;}
        }
        if(t>=far){break;}
    }
    return Hit(o,vec3f(0),0u,most,0u);
}
// Two physical rails on a common yaw/elevation pivot, in ship coordinates.
// They share the sight's basis; camera and shadow rays see the same carriage.
fn gun_at(g:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit {
    var h=nearest;
    let pivot=fleet.guns[3u*g];let aim=fleet.guns[3u*g+1u];
        let make=fleet.guns[3u*g+2u];
    let slide=max(0.,make.x-.38)*28.;
    // Most rays go nowhere near it.
    let far=pivot.xyz-o;let ahead=dot(far,d);let off=far-ahead*d;
    let reach=max(abs(make.y-slide),abs(make.z))+18.;
    if(dot(off,off)>reach*reach||ahead<-reach||ahead-reach>h.t){return h;}
    let forward=turn(aim,vec3f(0,0,-1));
    let right=turn(aim,vec3f(1,0,0));
    let up=cross(right,forward);
    let basis=mat3x3f(right,up,forward);
    let ray=transpose(basis)*d;
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let eye=transpose(basis)*(o-pivot.xyz);
    // Railgun, chain gun, beam cutter, torpedo tubes, autocannon, artillery, pulse
    // laser, burst railgun and frag cannon: spacing and half sizes.
    let apart=array<f32,9>(7.,3.2,6.,7.,0.,0.,0.,4.6,0.)[u32(make.w)];
    let thick=array<vec2f,9>(vec2f(1.9,1.7),vec2f(1.3,1.3),vec2f(1.1,2.6),vec2f(4.5,4.5),
        vec2f(1.8,1.8),vec2f(3.1,3.1),vec2f(2.4,2.4),vec2f(2.6,1.3),vec2f(6.,4.6))[u32(make.w)];
    // Those with one barrel have something around it instead of the second: from and
    // to, back from the front, and how much thicker.
    let single=make.w>3.5&&make.w!=7.;
    let ring=array<vec3f,5>(vec3f(8.,0.,1.2),vec3f(11.,0.,1.7),vec3f(22.,6.,1.8),vec3f(0.),vec3f(14.,9.,1.))[u32(clamp(make.w-4.,0.,4.))];
    for(var k=0;k<2;k++){
        let side=select(-1.,1.,k==1);
        let local=eye-vec3f(side*apart,-4.,0.);
        let extra=single&&k==1;
        let half=thick+select(0.,ring.z,extra);
        let a=(vec3f(-half,select(make.y,make.z-ring.x,extra)-slide)-local)*inv;
        let b=(vec3f(half,make.z-select(0.,ring.y,extra)-slide)-local)*inv;
        let lo=min(a,b);let hi=max(a,b);
        let t=max(lo.x,max(lo.y,lo.z));
        if(t>0. && t<h.t && t<min(hi.x,min(hi.y,hi.z))){
            let p=local+t*ray;
            let n=basis*(-sign(ray)*axis(lo,t));
            var m=select(3u,9u,abs(p.x)<.5||abs(p.y)<.5);
            if(fract((p.z+slide)*.12)<.09){m=11u;}
            if(make.w==1.){m=select(3u,4u,fract(p.z*.1)<.3);}
            if(make.w==2.){m=select(3u,9u,fract(p.z*.16)<.45);}
            if(make.w==3.){
                // Open at the front.
                m=select(1u,5u,fract(p.z*.05)<.15);
                if(p.z>make.z-.1&&max(abs(p.x),abs(p.y))<3.4){m=22u;}
            }
            let front=p.z>make.z-slide-.1;let wide=max(abs(p.x),abs(p.y));
            if(make.w==4.){m=select(3u,4u,extra);if(front&&wide<1.3){m=22u;}}
            if(make.w==5.){m=select(2u,4u,extra);if(fract((p.z+slide)*.05)<.1){m=5u;}if(front&&wide<2.6){m=22u;}}
            if(make.w==6.){m=select(1u,9u,extra);if(front&&wide<1.8){m=8u;}}
            if(make.w==7.){m=select(3u,9u,fract((p.z+slide)*.2)<.4);}
            if(make.w==8.){m=select(3u,5u,extra);if(front&&abs(p.x)<5.&&abs(p.y)<3.6){m=22u;}}
            h=Hit(o+d*t,n,m,t,2001u+g);
        }
    }
    return h;
}

fn turn(q:vec4f,v:vec3f)->vec3f{return v+2.*cross(q.xyz,cross(q.xyz,v)+q.w*v);}
// Loose objects are plain cubes, or models with a negative last number. The material of
// a cube is 32 plus its number.
// One of the loose items, if it is nearer than what was hit before.
fn thing(i:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit{
    var h=nearest;
    let c=cam.items[3u*i];let to=c.xyz-o;
    let along=dot(to,d);let off=to-along*d;
    if(dot(off,off)>3.*c.w*c.w||along<-2.*c.w){return h;}
    let q=cam.items[3u*i+1u];let back=vec4f(-q.xyz,q.w);
    let ray=turn(back,d);let eye=turn(back,-to);
    let make=cam.items[3u*i+2u];
    if(make.w<0.){
        // Size in voxels, where they begin, and how many there are to a cell.
        let packed=u32(make.x);let sz=vec3u(packed%128u,packed/128u%128u,packed/16384u);
        let s=vec3f(sz);let dir=select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7))*make.z;
        let local=eye*make.z+s*.5;let inv=1./dir;
        let a=-local*inv;let b=(s-local)*inv;let lo=min(a,b);let hi=max(a,b);
        let near=max(lo.x,max(lo.y,lo.z));var t=max(0.,near);
        let far=min(h.t,min(hi.x,min(hi.y,hi.z)));var n=-sign(dir)*axis(lo,near);
        for(var k=0;k<200;k++){
            if(t>=far){break;}
            let p=local+dir*t+sign(dir)*.00015;let v=vec3u(p);
            if(any(v>=sz)||any(p<vec3f(0))){break;}
            let at=v.x+sz.x*(v.y+sz.y*v.z);
            let m=(pieces[u32(make.y)+at/4u]>>((at%4u)*8u))&255u;
            if(m!=0u){h=Hit(o+t*d,turn(q,n),m,t,1001u+i);break;}
            let next=(floor(p)+step(vec3f(0),dir)-local)*inv;
            t=min(next.x,min(next.y,next.z));n=-sign(dir)*axis(next,t);
        }
        return h;
    }
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let a=(-c.w-eye)*inv;let b=(c.w-eye)*inv;
    let lo=min(a,b);let hi=max(a,b);
    let t=max(lo.x,max(lo.y,lo.z));
    if(t>0.&&t<h.t&&t<min(hi.x,min(hi.y,hi.z))){
        h=Hit(o+d*t,turn(q,-sign(ray)*axis(lo,t)),32u+i,t,1001u+i);
    }
    return h;
}
@group(0) @binding(7) var<uniform> handles:Handles;
// Nearest side of a box, and how far.
fn slab(o:vec3f,inv:vec3f,lo:vec3f,hi:vec3f)->vec4f{
    let a=(lo-o)*inv;let b=(hi-o)*inv;
    let s=min(a,b);let e=max(a,b);
    let t=max(s.x,max(s.y,s.z));
    if(t<=0.||t>=min(e.x,min(e.y,e.z))){return vec4f(0.,0.,0.,1e9);}
    return vec4f(-sign(inv)*axis(s,t),t);
}
// The size of a pixel at the place that is being drawn, in cells.
var<private> pixel:f32=.05;
// The handle whose front was hit last.
var<private> held:u32=0u;
// One of the two on a desk: a stick that turns or aims, or a crossbar that pushes.
fn controller(nearest:Hit,o:vec3f,d:vec3f,w:Handle)->Hit{
    var h=nearest;
    let basis=mat3x3f(w.right.xyz,w.up.xyz,cross(w.right.xyz,w.up.xyz));
    let to=w.at.xyz+basis[2]*2.5-o;let along=dot(to,d);
    if(along<-5.||along-5.>h.t||dot(to,to)-along*along>25.){return h;}
    // Drawn a little larger than it is.
    let small=.72;
    let ray=transpose(basis)*d;let eye=transpose(basis)*(o-w.at.xyz)/small;
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    var best=slab(eye,inv,vec3f(-1.6,-1.6,-.2),vec3f(1.6,1.6,.45));
    if(best.w*small<h.t){h=Hit(o+d*best.w*small,basis*best.xyz,94u,best.w*small,0u);}
    best=slab(eye,inv,vec3f(-1.05,-1.05,.4),vec3f(1.05,1.05,.95));
    if(best.w*small<h.t){h=Hit(o+d*best.w*small,basis*best.xyz,92u,best.w*small,0u);}
    // Lean about the boot, and twist about its own axis.
    let turns=w.right.w>.5;
    let a=w.size.x*.38;let b=w.size.y*.38;let c=-w.size.z*.55;
    let up=normalize(vec3f(sin(a),sin(b),1.));
    let side=normalize(cross(vec3f(-sin(c),cos(c),0.),up));
    let own=mat3x3f(side,cross(up,side),up);
    let r2=transpose(own)*ray;
    let e2=transpose(own)*(eye-vec3f(0.,0.,.7+w.size.w*.45));
    let i2=1./select(r2,vec3f(1e-7),abs(r2)<vec3f(1e-7));
    for(var k=0;k<4;k++){
        var lo=vec3f(-.3,-.3,-.4);var hi=vec3f(.3,.3,2.6);var m=94u;
        if(turns){
            if(k==1){lo=vec3f(-.55,-.7,1.3);hi=vec3f(.55,.6,4.3);m=90u;}
            if(k==2){lo=vec3f(-.3,-.35,4.3);hi=vec3f(.3,.3,4.6);m=93u;}
            if(k==3){lo=vec3f(-.22,.6,2.9);hi=vec3f(.22,.95,3.7);m=93u;}
        }else{
            if(k==1){lo=vec3f(-1.4,-.42,2.4);hi=vec3f(1.4,.42,3.25);m=90u;}
            if(k==2){lo=vec3f(-1.8,-.5,2.3);hi=vec3f(-1.4,.5,3.35);m=93u;}
            if(k==3){lo=vec3f(1.4,-.5,2.3);hi=vec3f(1.8,.5,3.35);m=93u;}
        }
        best=slab(e2,i2,lo,hi);
        if(best.w*small<h.t){h=Hit(o+d*best.w*small,basis*(own*best.xyz),m,best.w*small,0u);}
    }
    return h;
}
// Blue came last, and has the number in front of the others.
fn lamp_of(w:Handle)->u32{return select(95u+u32(w.up.w),89u,w.up.w>3.5);}
// The tag of a shelf.
fn paper(nearest:Hit,o:vec3f,d:vec3f,w:Handle,i:u32)->Hit{
    var h=nearest;
    let to=w.at.xyz-o;let along=dot(to,d);let off=to-along*d;
    let wide=length(w.size.xy)+w.size.w;
    if(along<-wide||along-wide>h.t||dot(off,off)>wide*wide){return h;}
    let basis=mat3x3f(w.right.xyz,w.up.xyz,cross(w.right.xyz,w.up.xyz));
    let ray=transpose(basis)*d;let eye=-(transpose(basis)*to);
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let best=slab(eye,inv,vec3f(-w.size.xy,-w.size.w),vec3f(w.size.xy,.3));
    if(best.w>=h.t){return h;}
    var m=94u;
    if(best.z>.5){
        let p=(eye+ray*best.w).xy;
        if(min(w.size.x-abs(p.x),w.size.y-abs(p.y))>.13){
            m=99u;
            if(!SHARP&&inked(p,w,.02)>.5){m=92u;}
        }
    }
    held=i;
    return Hit(o+d*best.w,basis*best.xyz,m,best.w,0u);
}
// A key in its frame, with a lamp along its lower edge.
fn button(nearest:Hit,o:vec3f,d:vec3f,w:Handle,i:u32)->Hit{
    var h=nearest;
    let to=w.at.xyz-o;let along=dot(to,d);let off=to-along*d;
    let wide=length(w.size.xy)+1.2;
    if(along<-wide||along-wide>h.t||dot(off,off)>wide*wide){return h;}
    let basis=mat3x3f(w.right.xyz,w.up.xyz,cross(w.right.xyz,w.up.xyz));
    let ray=transpose(basis)*d;let eye=-(transpose(basis)*to);
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    var best=slab(eye,inv,vec3f(-w.size.xy-.1,-1.6),vec3f(w.size.xy+.1,.2));
    if(best.w<h.t){h=Hit(o+d*best.w,basis*best.xyz,92u,best.w,0u);held=i;}
    let half=w.size.xy-.06;
    best=slab(eye,inv,vec3f(-half,0.),vec3f(half,key_top(w)));
    if(best.w<h.t){
        let p=(eye+ray*best.w).xy;var m=90u;
        if(best.z>.5){
            if(!SHARP&&inked(p,w,.02)>.5){m=91u;}
            if(p.y<.22-half.y&&p.y>.08-half.y&&abs(p.x)<half.x-.2){m=lamp_of(w);}
        }
        h=Hit(o+d*best.w,basis*best.xyz,m,best.w,0u);held=i;
    }
    return h;
}
// A trackball in its housing. `size` is how it has been turned.
fn trackball(nearest:Hit,o:vec3f,d:vec3f,w:Handle)->Hit{
    var h=nearest;
    let to=w.at.xyz-o;let along=dot(to,d);let off=to-along*d;
    if(along<-5.||along-5.>h.t||dot(off,off)>25.){return h;}
    let basis=mat3x3f(w.right.xyz,w.up.xyz,cross(w.right.xyz,w.up.xyz));
    let ray=transpose(basis)*d;let eye=-(transpose(basis)*to);
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let best=slab(eye,inv,vec3f(-3.3,-3.3,-1.6),vec3f(3.3,3.3,.3));
    if(best.w<h.t){
        let p=eye+ray*best.w;let r=length(p.xy);var m=90u;
        if(best.z>.5){
            if(r<2.5){m=94u;}
            if(r<2.1){m=92u;}
            // A screw in each corner.
            if(length(abs(p.xy)-2.8)<.22){m=94u;}
        }
        h=Hit(o+d*best.w,basis*best.xyz,m,best.w,0u);
    }
    let c=eye-vec3f(0.,0.,BALL.x);let b=dot(c,ray);
    let e=b*b-dot(c,c)+BALL.y*BALL.y;
    if(e<=0.){return h;}
    let t=-b-sqrt(e);
    if(t<=0.||t>=h.t){return h;}
    let n=normalize(c+ray*t);
    // Lines around it, to see it roll.
    let q=abs(turn(vec4f(-w.size.xyz,w.size.w),n));
    let line=min(q.x,min(q.y,q.z))<.045;
    return Hit(o+d*t,basis*n,select(93u,92u,line),t,0u);
}
const BALL=vec2f(.55,1.9);
// A bar with square sides from one place to another.
fn strut(h:Hit,o:vec3f,d:vec3f,a:vec3f,b:vec3f,half:f32,m:u32)->Hit{
    let long=length(b-a);let z=(b-a)/max(long,1e-3);
    let x=normalize(cross(select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(z.y)>.9),z));
    let basis=mat3x3f(x,cross(z,x),z);
    let ray=transpose(basis)*d;let eye=transpose(basis)*(o-a);
    let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
    let hit=slab(eye,inv,vec3f(-half,-half,0.),vec3f(half,half,long));
    if(hit.w>=h.t){return h;}
    return Hit(o+d*hit.w,basis*hit.xyz,m,hit.w,0u);
}
// An arm of the surgeon in a medbay: its shoulder, elbow, wrist and the end of its tool.
fn surgeon(nearest:Hit,o:vec3f,d:vec3f,w:Handle)->Hit{
    var h=nearest;
    let a=w.at.xyz;let b=w.right.xyz;let c=w.up.xyz;let e=w.size.xyz;
    let to=.5*(a+c)-o;let along=dot(to,d);
    if(dot(to,to)-along*along>900.||along<-30.){return h;}
    let z=vec3f(0.,1.6,0.);
    h=strut(h,o,d,a-z,a+z,1.7,93u);
    h=strut(h,o,d,a,b,1.05,99u);
    h=strut(h,o,d,b-z*.9,b+z*.9,1.45,92u);
    h=strut(h,o,d,b,c,.8,99u);
    let way=normalize(e-c);
    h=strut(h,o,d,c-way*.9,c+way*.9,1.15,93u);
    h=strut(h,o,d,c,e-way*.7,.3,94u);
    return strut(h,o,d,e-way*.7,e,.36,select(94u,96u,w.right.w>.5));
}
fn handle_at(i:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit{
    var h=nearest;
        let w=handles.list[i];
        if(w.at.w>6.5){return surgeon(h,o,d,w);}
        if(w.at.w>5.5){return button(h,o,d,w,i);}
        if(w.at.w>4.5){return trackball(h,o,d,w);}
        if(w.at.w>3.5){return paper(h,o,d,w,i);}
        if(w.at.w>2.5){return controller(h,o,d,w);}
        let to=w.at.xyz-o;let along=dot(to,d);let off=to-along*d;
        let wide=length(w.size.xy)+2.6;
        if(along<-wide||along-wide>h.t||dot(off,off)>wide*wide){return h;}
        let basis=mat3x3f(w.right.xyz,w.up.xyz,cross(w.right.xyz,w.up.xyz));
        let ray=transpose(basis)*d;let eye=-(transpose(basis)*to);
        let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
        let half=w.size.xy;let thrown=w.right.w;
        var best=slab(eye,inv,vec3f(-half,-1.2),vec3f(half,.3));
        var m=90u;
        if(best.w<h.t){
            let p=(eye+ray*best.w).xy;
            if(best.z>.5){
                let edge=min(half.x-abs(p.x),half.y-abs(p.y));
                if(!SHARP&&inked(p,w,.02)>.5){m=91u;}
                var lamp=vec2f(0.);var r=.24;
                if(w.at.w<.5){
                    // A row of the panel: lamp, OFF, the slot and ON.
                    if(all(abs(p-vec2f(.55,0.))<vec2f(1.3,.3))){m=92u;}
                    lamp=vec2f(.38-half.x,0.);r=.2;
                }else{
                    // Upright: the slot is between the words.
                    // The lamp is in the middle, between the arms.
                    lamp=vec2f(0.,-.45);r=.16*half.x;
                }
                if(length(p-lamp)<r){m=lamp_of(w);}else if(length(p-lamp)<r+.1){m=92u;}
                // The rim of an airlock's can be seen from afar.
                if(edge<.1){m=94u;}
                if(w.at.w>1.5&&edge<.2){m=lamp_of(w);}
                // A cover over an empty place, with a screw at both ends.
                if(w.size.w>1.5){
                    let screw=length(vec2f(abs(p.x)-half.x+.4,p.y));
                    m=select(select(select(92u,94u,edge<.14||screw<.17),92u,screw<.17&&abs(p.y)<.04),91u,!SHARP&&inked(p,w,.02)>.5);
                }
            }
            h=Hit(o+d*best.w,basis*best.xyz,m,best.w,0u);held=i;
        }
        if(w.size.w>1.5){return h;}
        if(w.at.w<.5){
            // A toggle that slides.
            let x=mix(-.2,1.3,thrown);let y=min(.27,.7*half.y);
            best=slab(eye,inv,vec3f(x-.42,-y,.2),vec3f(x+.42,y,.95));
            if(best.w<h.t){h=Hit(o+d*best.w,basis*best.xyz,93u,best.w,0u);}
        }else{
            // A heavy lever: an arm on either side of the box, and a bar across.
            let a=mix(-.8,.8,thrown);let c=cos(a);let s=sin(a);
            let e=eye-vec3f(0.,-.45,.1);
            // Along its arms is z.
            let e2=vec3f(e.x,c*e.y-s*e.z,s*e.y+c*e.z);
            let r2=vec3f(ray.x,c*ray.y-s*ray.z,s*ray.y+c*ray.z);
            let i2=1./select(r2,vec3f(1e-7),abs(r2)<vec3f(1e-7));
            let long=half.y*.48;let thick=.09*half.y;let side=half.x+.38;
            for(var k=0;k<5;k++){
                let x=select(-side,side,k%2==1);
                if(k<2){
                    // The hinges stay where they are.
                    best=slab(eye,inv,vec3f(x-.36,-.45-2.*thick,-1.2),vec3f(x+.36,-.45+2.*thick,.6));
                    if(best.w<h.t){h=Hit(o+d*best.w,basis*best.xyz,94u,best.w,0u);}
                    continue;
                }
                let bar=k==4;
                best=slab(e2,i2,select(vec3f(x-.2,-thick,-.2),vec3f(-side-.45,-1.35*thick,long-1.2*thick),bar),
                    select(vec3f(x+.2,thick,long),vec3f(side+.45,1.35*thick,long+1.2*thick),bar));
                if(best.w<h.t){
                    let n=vec3f(best.x,c*best.y+s*best.z,c*best.z-s*best.y);
                    h=Hit(o+d*best.w,basis*n,select(94u,93u,bar),best.w,0u);
                }
            }
        }
    return h;
}
// Compact rigid bodies share a byte atlas. Transform rays into each local
// volume so spin does not resample or erode the surviving cell geometry.
// Whether the last ray ended on the inside of the airbridge, which has lamps of its
// own and no sun.
var<private> lined:bool=false;
// How much there is at a place in a smooth model, from 0 to 1.
fn dense(first:u32,sz:vec3i,p:vec3f)->f32{
    let q=p-.5;let i=vec3i(floor(q));let f=q-vec3f(i);
    var sum=0.;
    for(var k=0;k<8;k++){
        let o=vec3i(k&1,(k>>1u)&1,k>>2u);let c=i+o;
        if(any(c<vec3i(0))||any(c>=sz)){continue;}
        let w=mix(1.-f,f,vec3f(o));
        let v=u32(c.x+sz.x*(c.y+sz.y*c.z));
        sum+=w.x*w.y*w.z*f32((pieces[first+v/4u]>>((v%4u)*8u))&255u);
    }
    return sum/255.;
}
// From between the eyes, in cells, with the axes of the head.
fn in_head(i:u32,at:vec3f)->vec3f{
    let q=handles.people[i].parts[1u];
    return turn(vec4f(-q.xyz,q.w),at-handles.people[i].eyes.xyz);
}
// The skull of a synth is made of metal plates, with vents for a nose, and its lower jaw
// drops at the front.
fn jaws(i:u32,p:vec3f,m:u32)->u32{
    let a=abs(p.x);let front=p.z<-5.95;
    if(m==15u&&(p.z>-2.95||p.y>.1)){
        // Behind the muzzle: two long seams on top, one along each side and one across.
        let top=p.y>1.95;let side=!top&&p.z>-2.95;
        if((!side&&abs(a-1.)<.045)||(p.z>0.&&abs(p.z-3.6)<.045)||(side&&abs(p.y+.62)<.045)){return 4u;}
        let bolt=vec2f(abs(abs(p.z-3.6)-.7),select(p.y-.4,a-1.6,top));
        return select(m,4u,p.z>0.&&dot(bolt,bolt)<.028);
    }
    if((m!=1u&&m!=2u&&m!=7u&&m!=15u)||p.z>-.05||p.y>.1){return m;}
    if(m==15u&&p.y>-1.93){
        if(front){
            // Three slits on each side.
            let slit=abs(p.y+1.1+.36*round((-1.1-p.y)/.36));
            return select(m,4u,abs(a-1.)<.42&&p.y>-1.65&&p.y<-.55&&slit<.085);
        }
        // One seam where the muzzle meets the skull, and a bolt on each side of it.
        if(abs(p.z+3.2)<.045||(p.z>-3.2&&abs(p.y+.62)<.045)){return 4u;}
        let bolt=vec2f(p.z+3.7,p.y+1.2);
        return select(m,4u,p.y<-.3&&dot(bolt,bolt)<.028);
    }
    let open=min(1.,fract(handles.people[i].info.z)/.4);
    let top=-1.98;let drop=.62*open*min(1.,-p.z/3.);
    if(p.y>top+.05||p.y<top-.07-drop){return m;}
    if(drop<.05||p.y>top-.04){return 4u;}
    // Slim teeth of steel with gaps in between, counted from the corner in front along both
    // sides of it: a fang there, another farther back, and short ones for the rest.
    let c=select((p.z+6.)*1.065,1.9-a,front);let n=round((c-.32)/.56);let e=abs(c-.32-.56*n);
    let fang=n==0.||n==4.;
    let long=select(.25,.56,fang)*(1.-e/select(.13,.19,fang));
    return select(4u,9u,c<4.4&&top-p.y<long);
}
// The mouth is drawn on whatever the head is made of, as sharp as the picture is.
// `p` is where the ray met it, and `m` what is there.
fn expression(i:u32,p:vec3f,m:u32)->u32{
    if(synthetic(i)){return jaws(i,p,m);}
    if(telly(i)){
        // Slots to let the heat out, on both sides and on top.
        let side=abs(p.x)>4.95&&abs(p.y)<2.;let top=p.y>3.95&&abs(p.x)<3.;
        return select(m,4u,m==15u&&p.z>-1.5&&p.z<.5&&((side&&fract(p.y*1.5)<.4)||(top&&fract(p.x*1.5)<.4)));
    }
    if((m!=1u&&m!=2u&&m!=7u)||p.z>0.||p.y>-.6||p.y<-3.2){return m;}
    let mood=handles.people[i].ahead.w;
    let open=min(1.,fract(handles.people[i].info.z)/.4);
    let a=abs(p.x);let back=max(0.,4.1+p.z);
    let far=1.35+min(1.5,1.3*open+.9*max(0.,mood));
    let cat=feline(i);
    if(a<.08&&back<.6&&p.y<-1.4&&p.y>-2.){return 10u;}
    // That of a cat goes down and up again on both sides, and is not as wide.
    if(cat&&a>1.15+.5*max(open,max(0.,mood))){return m;}
    if(back>far){return m;}
    let up=max(0.,back-.9);
    var top=-2.02+up*up*select(.17+.1*mood,.17+.27*mood,mood<0.);
    if(cat){top-=.3*(1.-.6*open)*sin(3.14159*min(1.,a/1.2));}
    let front=smoothstep(1.3,.3,back);
    let low=top-.62*open*sqrt(1.-back/far);
    if(p.y>top+.08){return m;}
    // The lower lip is thick in front, more so when the mouth is open.
    if(p.y<low){return select(m,10u,p.y>low-.08-(.07+.1*open)*front);}
    if(p.y>top-.06){return 10u;}
    // Fangs, a tongue, and the dark behind them.
    if(back<1.&&abs(a-.72)<.15-.42*(top-.06-p.y)){return 5u;}
    let tongue=(p.y-low)/(.3*open+.01);
    if(back<.8&&a*a/.42+tongue*tongue<1.){return 6u;}
    return 13u;
}
// Where a ray gets into a ball of size 1, or below 0.
fn into_ball(e:vec3f,r:vec3f,size:f32)->f32{
    let a=dot(r,r);let b=dot(e,r);let c=b*b-a*(dot(e,e)-size*size);
    if(c<=0.){return -1.;}
    return (-b-sqrt(c))/a;
}
// How far a place on an eye is below the upper lid and above the lower one, and how high
// the edge of the upper one is there. The lower one only comes up to close the eye.
fn opening(u:vec3f,shut:f32,mood:f32,focus:f32)->vec3f{
    let c=sqrt(max(0.,1.-u.x*u.x/1.3));let tilt=.1*u.x;
    // Shut, both meet in a curve that hangs down.
    let up=mix(.62-.08*abs(mood)-.2*focus,-.45,shut)*c+tilt;
    let low=mix(-1.4,-.45,shut*shut)*c+tilt;
    return vec3f((up-u.y)*max(.5,c),(u.y-low)*max(.5,c),up);
}
// Round eyes, and lids that roll over them. `o` and `d` are in the head. Gives the side
// that was hit and how far it is, and leaves what is there in `eye_seen`.
var<private> eye_seen:u32=0u;
fn eyeballs(i:u32,o:vec3f,d:vec3f,most:f32)->vec4f{
    var best=vec4f(0.,0.,0.,most);
    if(synthetic(i)){
        let muzzle=muzzle_at(i,o,d,most);
        let screen=screen_at(i,o,d,muzzle.w);
        return select(muzzle,screen,screen.w<muzzle.w);
    }
    if(telly(i)){return telly_at(i,o,d,most);}
    let info=handles.people[i].info;
    let shut=min(1.,fract(info.x)/.9);let mood=handles.people[i].ahead.w;
    let gaze=handles.people[i].gaze;
    // The nose, smaller than whole cells could make it.
    let cat=feline(i);let masked=kin(i)==3u;
    let n0=o-vec3f(0.,-1.32,select(-4.1,-4.,cat));
    let small=select(select(vec3f(1.),vec3f(.82,.8,.9),masked),vec3f(.72,.6,.7),cat);
    var nose=vec4f(0.,0.,0.,-1.);
    if(info.w<2.5){
        nose=slab(n0,1./select(d,vec3f(1e-6),abs(d)<vec3f(1e-6)),-vec3f(.6,.4,.5)*small,vec3f(.6,.4,.5)*small);
    }else{
        let half=vec3f(.66,.46,.55)*small;
        let tn=into_ball(n0/half,d/half,1.);
        if(tn>0.){nose=vec4f(normalize((n0+d*tn)/(half*half)),tn);}
    }
    if(nose.w>0.&&nose.w<best.w){eye_seen=select(4u,6u,cat||masked);best=nose;}
    if(cat||masked){
        // Whiskers, three on each side, as long as there is room for. Those of a weasel are short.
        let long=select(select(5.6,3.9,masked),4.1,info.z>.5&&cat);
        for(var k=0;k<6;k++){
            let s=select(-1.,1.,k>2);let tilt=.16*f32(k%3-1);
            let along=normalize(vec3f(s,tilt,.22));let up=normalize(cross(along,vec3f(0.,0.,-s)));let out=cross(along,up);
            let w0=o-vec3f(1.6*s,-1.75+.28*f32(k%3-1),-3.75);
            let w1=vec3f(dot(w0,along),dot(w0,up),dot(w0,out));
            let w2=vec3f(dot(d,along),dot(d,up),dot(d,out));
            let hit=slab(w1,1./select(w2,vec3f(1e-6),abs(w2)<vec3f(1e-6)),vec3f(0.,-.045,-.045),vec3f(long-1.6,.045,.045));
            if(hit.w>0.&&hit.w<best.w){
                eye_seen=5u;
                best=vec4f(along*hit.x+up*hit.y+out*hit.z,hit.w);
            }
        }
    }
    // Whole cells go with thick lashes.
    let lash=select(.1,.2,info.w<1.5);
    for(var k=0;k<2;k++){
        let s=select(-1.,1.,k==1);
        // They look a little to the sides.
        let way=vec3f(.24*s,0.,-.971);let side=vec3f(.971*s,0.,.24);
        // The brow: level and a little up at rest, down to the nose in anger, and up
        // there in pain. Somebody who concentrates draws it down a little.
        let tilt=-.02+select(.42,.5,mood>0.)*mood+.07*gaze.z;
        let high=2.5-.2*gaze.z-.42*max(0.,mood)+.12*max(0.,-mood)-.16*shut;
        let long=vec3f(side.x*cos(tilt),sin(tilt),side.z*cos(tilt));
        let over=cross(way,long)*s;
        let b0=o-vec3f(2.1*s,high,-2.65);
        let b1=vec3f(dot(b0,long),dot(b0,over),dot(b0,way));
        let b2=vec3f(dot(d,long),dot(d,over),dot(d,way));
        var brow=vec4f(0.,0.,0.,1e9);
        if(info.w<2.5){
            let half=vec3f(1.1,select(.25,.36,info.w<1.5),.5);
            brow=slab(b1,1./select(b2,vec3f(1e-6),abs(b2)<vec3f(1e-6)),-half,half);
        }else{
            // Rounded, and thin at both ends.
            let half=vec3f(1.2,.3,.52);
            let tb=into_ball(b1/half,b2/half,1.);
            if(tb>0.){brow=vec4f(normalize((b1+b2*tb)/(half*half)),tb);}
        }
        if(brow.w>0.&&brow.w<best.w){
            // Pale on a mask.
            eye_seen=select(14u,2u,masked);
            best=vec4f(long*brow.x+over*brow.y+way*brow.z,brow.w);
        }
        let from_=o-EYE_AT*vec3f(s,1.,1.);
        let e=vec3f(dot(from_,side),from_.y,dot(from_,way))/EYE_SIZE;
        let r=vec3f(dot(d,side),d.y,dot(d,way))/EYE_SIZE;
        var t=into_ball(e,r,EYE_LID);
        if(t<=0.||t>=best.w){continue;}
        var u=e+r*t;
        var gap=opening(u,shut,mood,gaze.z);
        let lid=select(1u,14u,masked);var m=lid;
        if(gap.x>0.&&gap.y>0.){
            // Between the lids.
            t=into_ball(e,r,1.);
            if(t<=0.||t>=best.w){continue;}
            u=e+r*t;
            gap=opening(u,shut,mood,gaze.z);
            m=3u;
            // Large round pupils, or upright ones.
            let q=(u.xy-vec2f(gaze.x*s,gaze.y-.04))/select(vec2f(.47,.58),vec2f(.23,.66),cat);
            if(u.z<.12){m=lid;}
            else if(dot(q,q)<1.){m=4u;}
            else if(dot(u.xy,u.xy)>.72||gap.x<.12){m=12u;}
            // Below the edge of a lid.
            if(u.z>=.12&&(gap.x<0.||gap.y<0.)){m=4u;}
        }else if(u.z>0.&&gap.x<=0.){
            // Lashes that get thicker to the outside and end in a flick.
            let long_=lash*(1.+.5*u.x);
            if(gap.x>-long_){m=4u;}
            else if(u.x>.72&&u.x<1.03&&abs(u.y-gap.z-.1-.9*(u.x-.72))<(.06+.8*lash)*(1.03-u.x)/.31){m=4u;}
        }
        let n=normalize(u/EYE_SIZE);
        eye_seen=m;
        best=vec4f(side*n.x+vec3f(0.,n.y,0.)+way*n.z,t);
    }
    return best;
}
// The badge and the tag of somebody, which are far finer than voxels.
fn plates(i:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit{
    var h=nearest;
    let info=handles.people[i].info;let eyes=handles.people[i].eyes;
    let who=sort_of(u32(info.y)%16u);let q=handles.people[i].parts[4u];
    let back=vec4f(-q.xyz,q.w);
    let ray=along_plate(turn(back,d));
    if(ray.z>=0.){return h;}
    for(var k=0u;k<2u;k++){
        let tag=k==1u;
        if(tag&&eyes.w<.5){continue;}
        let e=onto(turn(back,o-eyes.xyz),plate(tag,info.z>.5,info.w));
        var n=vec3f(0.,0.,1.);var t=-1.;var m=18u;
        if(tag){
            let best=slab(e,1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7)),vec3f(-TAG,-.4),vec3f(TAG,0.));
            if(best.w<=0.||best.w>=h.t){continue;}
            n=best.xyz;t=best.w;m=22u;
        }else{
            // Look at one depth after another, so that it has sides.
            for(var j=0;j<6;j++){
                let at=(-.06*f32(j)-e.z)/ray.z;
                let p=(e+ray*at).xy;
                if(at<=0.||crest(p,who)>0.){continue;}
                t=at;
                if(j>0){n=normalize(vec3f(p,.2));}
                break;
            }
            if(t<=0.||t>=h.t){continue;}
        }
        let p=(e+ray*t).xy;
        if(n.z>.9){
            if(tag&&p.y>TAG.y-.17){m=17u;}
            else if(!SHARP&&printed(p,tag,who,handles.people[i].name,eyes.w,.02)>.5){m=select(21u,23u,tag);}
        }
        let out=turn(q,along_plate(n));
        h=Hit(o+t*d+out*.02,out,clad(i)+m,t,0u);held=2u*i+k;
    }
    return h;
}
// The number of what somebody is made of, before the ink of figure.rs is added.
fn clad(i:u32)->u32{
    let k=u32(handles.people[i].info.y);
    return 2000u+64u*(k%16u)+1024u*((k/16u)%32u);
}
// What kind of animal somebody is: a fox, a cat, a synth or a weasel, or else a robot.
fn kin(i:u32)->u32{let k=u32(handles.people[i].info.y);return (k/4096u)%4u+4u*(k/131072u);}
// Whether somebody is a robot with a screen for a face.
fn telly(i:u32)->bool{return kin(i)==4u;}
// Whether somebody is a synth.
fn synthetic(i:u32)->bool{return kin(i)==2u;}
// Whether they have a helmet on. No suit of a synth or a robot has one.
fn helmeted(i:u32)->bool{return handles.people[i].info.z>.5&&!synthetic(i)&&!telly(i);}
// What a piece is made of: `m` is the ink of figure.rs. What glows has the color of eyes.
fn inked_as(i:u32,m:u32)->u32{
    if(m==15u){return 2015u+1024u*((u32(handles.people[i].info.y)/16384u)%8u);}
    // There is no blood in a robot, only wires and bare metal.
    if(telly(i)&&(m==24u||m==25u)){return clad(i)+select(9u,4u,m==24u);}
    return select(clad(i),gaze(i),m==26u||m==28u||m==3u||m==12u)+m;
}
// Whether a pixel of a screen that a synth has for an eye is lit: 11 long from the front to
// the back, and 7 high. `s` is the side of the head it is on.
fn screen_eye(i:u32,at:vec2f,s:f32)->bool{
    let person=handles.people[i];
    let shut=fract(person.info.x)/.9;let mood=person.ahead.w;
    let x=at.x-5.-s*clamp(round(person.gaze.x*5.),-1.,1.);
    let y=at.y-3.-clamp(round(person.gaze.y*4.),-1.,1.);
    let a=abs(x);let b=abs(y);
    // Out: a cross.
    if(shut>1.04){return a<2.5&&abs(a-b)<.1;}
    if(b>2.5){return false;}
    // Pinched together in pain.
    if(mood<-.35){let e=x+2.-b;return e>-.1&&e<1.1;}
    if(shut>.6){return a<2.5&&abs(y+1.)<.1;}
    if(shut>.2&&y>.5){return false;}
    // The pupil is an upright slit of pixels that are off. It goes farther than the eye.
    let px=abs(x-s*clamp(round(person.gaze.x*4.),-1.,1.));
    let py=select(b,abs(y+1.),mood>.35);
    if(px<.5&&py<select(1.5,.5,person.gaze.z>.5||mood>.35)){return false;}
    // Slanted down to the front in anger.
    if(mood>.35){return a<3.5&&y<=-.9+(x+3.)*.5;}
    if(person.gaze.z>.5){return a<2.5&&b<1.5;}
    // Longer than high, and pointed at the front and the back.
    return a+b<4.5&&a<3.5;
}
// The same on the slope between the eyes, counted from the middle, to the right and up: a
// line that is only there while they speak.
fn screen_top(i:u32,at:vec2f)->bool{
    let person=handles.people[i];
    if(fract(person.info.x)/.9>1.04){return false;}
    let open=min(1.,fract(person.info.z)/.4);let mood=person.ahead.w;
    if(open<.04||abs(at.x)>2.5){return false;}
    // It swings most in the middle. In anger it points ahead, and in pain it is jagged.
    let middle=max(0.,1.-abs(at.x)/4.5);
    var line=min(1.,open*2.)*3.4*middle*sin(at.x*1.25+open*7.);
    if(mood>.35){line-=3.4*middle;}
    if(mood<-.35){line+=(abs(at.x)%2.*3.-1.5)*min(1.,middle*3.);}
    return abs(at.y-round(line))<.1;
}
// Pixels are this large, with thin gaps between them for whoever is close enough.
const SCREEN=.305;
fn screen_gap(p:vec2f)->bool{
    let f=abs(fract(p)-.5);
    return pixel<.07&&max(f.x,f.y)>.43;
}
// The face on the right side of the glass: where the middle of the eye is, which is on the
// edge to the slope in front, the way it faces, and the ways to the
// back and up along it. Those are turned by 45 degrees, as all of the screen leans back by
// as much. figure.rs leaves room for it.
const PANEL_AT=vec3f(2.44,1.2,-1.897);
const PANEL_OUT=vec3f(.857,.3856,-.3428);
const PANEL_BACK=vec3f(.5153,-.6063,.6063);
const PANEL_UP=vec3f(-.0261,.6957,.7178);
// Where a ray goes into what is behind six planes: which of them it meets, and how far that
// is. 6 if it misses.
fn block(faces:array<vec4f,6>,o:vec3f,d:vec3f,most:f32)->vec2f{
    var planes=faces;var near=0.;var far=most;var side=6;
    for(var k=0;k<6;k++){
        let n=planes[k].xyz;let gap=planes[k].w-dot(n,o);let way=dot(n,d);
        if(abs(way)<1e-6){
            if(gap<0.){return vec2f(6.,most);}
            continue;
        }
        let t=gap/way;
        if(way<0.){if(t>near){near=t;side=k;}}else{far=min(far,t);}
    }
    if(side==6||near>=far){return vec2f(6.,most);}
    return vec2f(f32(side),near);
}
// The muzzle of a synth, which gets narrower and lower toward its flat front. figure.rs has
// only a core for its shadow.
fn muzzle_at(i:u32,o:vec3f,d:vec3f,most:f32)->vec4f{
    var planes=array<vec4f,6>(vec4f(.9389,0.,-.3443,3.8494),vec4f(-.9389,0.,-.3443,3.8494),
        vec4f(0.,.9889,-.1483,.445),vec4f(0.,-.9968,-.0797,3.2297),vec4f(0.,0.,-1.,6.),vec4f(0.,0.,1.,-2.9));
    let hit=block(planes,o,d,most);let side=i32(hit.x);
    if(side==6){return vec4f(0.,0.,0.,most);}
    let at=o+d*hit.y;
    eye_seen=jaws(i,at,select(2u,15u,at.y>-1.98));
    return vec4f(planes[side].xyz,hit.y);
}
// One block of glass around the head, from one eye over the top to the other: what is
// behind both faces, below the top and between the front and the back.
fn screen_at(i:u32,o:vec3f,d:vec3f,most:f32)->vec4f{
    let deep=dot(PANEL_AT,PANEL_OUT);let r=.70711;
    var planes=array<vec4f,6>(vec4f(PANEL_OUT,deep),vec4f(PANEL_OUT*vec3f(-1.,1.,1.),deep),
        vec4f(0.,1.,0.,2.2),vec4f(0.,-1.,0.,.1),vec4f(0.,r,-r,2.19),vec4f(0.,-r,r,.41));
    let hit=block(planes,o,d,most);let side=i32(hit.x);let near=hit.y;
    if(side==6){return vec4f(0.,0.,0.,most);}
    let at=o+d*near;
    eye_seen=27u;
    // Half of each eye is on the side, and the other half on the slope.
    var left=select(1.,-1.,side==1);var p=vec2f(-9.);
    if(side<2){
        let from_=at*vec3f(left,1.,1.)-PANEL_AT;
        p=vec2f(dot(from_,PANEL_BACK),dot(from_,PANEL_UP))/SCREEN+vec2f(5.5,3.5);
    }else if(side==4){
        left=select(1.,-1.,at.x<0.);
        p=vec2f(abs(at.x)-PANEL_AT.x,(at.y-PANEL_AT.y)/r)/SCREEN+vec2f(5.5,3.5);
        if(p.x<1.){
            // Between the eyes.
            let q=vec2f(at.x/SCREEN+.5,p.y);
            if(abs(q.y-3.5)<4.5&&!screen_gap(q)){eye_seen=select(28u,26u,screen_top(i,floor(q)-vec2f(0.,3.)));}
            return vec4f(planes[side].xyz,near);
        }
    }
    if(p.x>0.&&p.x<11.&&abs(p.y-3.5)<4.5&&!screen_gap(p)){eye_seen=select(28u,26u,screen_eye(i,floor(p),left));}
    return vec4f(planes[side].xyz,near);
}
// The glass in front of a robot. What is on it comes from telly.rs, 24 pixels to a number, in
// the place of a tail.
fn telly_at(i:u32,o:vec3f,d:vec3f,most:f32)->vec4f{
    let half=vec3f(.5*f32(TELLY_WIDE)*TELLY_DOT,.5*f32(TELLY_TALL)*TELLY_DOT,.4);
    let from_=o-TELLY_AT-vec3f(0.,0.,.4);
    let hit=slab(from_,1./select(d,vec3f(1e-6),abs(d)<vec3f(1e-6)),-half,half);
    if(hit.w<=0.||hit.w>=most){return vec4f(0.,0.,0.,most);}
    eye_seen=27u;
    let at=from_+d*hit.w;
    if(hit.z<-.5){
        let p=vec2f(half.x-at.x,half.y-at.y)/TELLY_DOT;
        let c=clamp(vec2i(floor(p)),vec2i(0),vec2i(TELLY_WIDE-1,TELLY_TALL-1));
        let n=u32(c.x+TELLY_WIDE*c.y);let k=n/24u;
        var bits=handles.people[i].parts[6u+k/4u][k%4u];
        if(k==11u){bits=-1.-bits;}
        if(!screen_gap(p)){eye_seen=select(28u,26u,((u32(bits)>>(n%24u))&1u)==1u);}
    }
    return hit;
}
// Whether somebody is a cat.
fn feline(i:u32)->bool{return kin(i)==1u;}
// The same for eyes, whose color takes the place of the fur.
fn gaze(i:u32)->u32{
    let k=u32(handles.people[i].info.y);
    return 2000u+64u*(k%16u)+1024u*((k/512u)%8u);
}
// Blood and torn cloth on a piece, the more the worse it is hurt: 1 to 13, 14 for one that
// came off at its upper end and 15 for what is left there. `p` is in cells from its corner.
fn torn(m:u32,hurt:u32,j:u32,p:vec3f,tall:f32)->u32{
    if(hurt==0u||m==0u){return m;}
    let c=vec3u(vec3i(floor(p))+64);let b=c/2u;
    let fine=f32(hash(c.x+131u*c.y+17161u*c.z+977u*j)&1023u)/1023.;
    let wide=f32(hash(b.x+131u*b.y+17161u*b.z+577u*j)&1023u)/1023.;
    let much=.55*wide+.45*fine;
    if((hurt==15u&&p.y<2.6+fine)||(hurt==14u&&p.y>tall-3.4-fine)){return select(24u,25u,fine>.8);}
    let most=.036*f32(min(hurt,9u));
    if(much>most){return m;}
    return select(25u,24u,much<.6*most);
}
// People, in voxels that are finer than cells. See figure.rs.
fn person_at(i:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit{
    var h=nearest;
        let ball=handles.people[i].ball;
        let to=ball.xyz-o;let ahead=dot(to,d);
        if(ahead<-ball.w||ahead-ball.w>h.t||dot(to,to)-ahead*ahead>ball.w*ball.w){return h;}
        let info=handles.people[i].info;
        let turned=handles.people[i].parts[1u];
        // Nobody looks out of an empty suit.
        var eye=vec4f(0.,0.,0.,1e9);
        if(handles.people[i].gaze.w<.5){eye=eyeballs(i,in_head(i,o),turn(vec4f(-turned.xyz,turned.w),d),h.t);}
        if(eye.w<h.t){
            let n=turn(turned,eye.xyz);
            h=Hit(o+eye.w*d+n*.02,n,inked_as(i,eye_seen)+select(0u,32u,helmeted(i)),eye.w,0u);
        }
        h=plates(i,o,d,h);
        for(var j=0u;j<u32(info.x);j++){
            let at=handles.people[i].parts[3u*j];let q=handles.people[i].parts[3u*j+1u];
            let size=handles.people[i].parts[3u*j+2u].xyz;
            // Hands have finer voxels than the rest.
            let sort=handles.people[i].parts[3u*j+2u].w;let own=sort%100.;let hurt=u32(max(0.,sort))/100u;
            if(sort<0.){continue;}
            let fine=select(info.w,own,own>1.5);
            let back=vec4f(-q.xyz,q.w);
            // The ray in voxels, with distances still in cells.
            let ray=turn(back,d)*fine;
            let dir=select(ray,vec3f(1e-6),abs(ray)<vec3f(1e-6));
            let from_=turn(back,o-at.xyz)*fine+size*.5;
            let inv=1./dir;
            let a=-from_*inv;let b=(size-from_)*inv;
            let lo=min(a,b);let hi=max(a,b);
            let near=max(lo.x,max(lo.y,lo.z));
            let far=min(h.t,min(hi.x,min(hi.y,hi.z)));
            let start=max(0.,near);
            if(start>=far){continue;}
            // Start close by, where numbers are small enough to be exact.
            let local=from_+dir*start;let sz=vec3i(size);
            var c=clamp(vec3i(floor(local+sign(dir)*.0005)),vec3i(0),sz-1);
            if(own>.5&&own<1.5){
                // A rounded surface: go along until there is more than half.
                let first=FOLK_BASE+u32(at.w);
                let soft=first+u32((sz.x*sz.y*sz.z+3)/4);
                var s=0.;var last=0.;
                for(var k=0;k<200;k++){
                    if(start+s>=far){break;}
                    let much=dense(soft,sz,local+dir*s);
                    if(much>.5){
                        for(var b=0;b<5;b++){
                            let half_=.5*(last+s);
                            if(dense(soft,sz,local+dir*half_)>.5){s=half_;}else{last=half_;}
                        }
                        let p=local+dir*s;let e=vec2f(1.2,0.);
                        let slope=vec3f(dense(soft,sz,p-e.xyy)-dense(soft,sz,p+e.xyy),
                            dense(soft,sz,p-e.yxy)-dense(soft,sz,p+e.yxy),
                            dense(soft,sz,p-e.yyx)-dense(soft,sz,p+e.yyx));
                        let up=normalize(slope+vec3f(1e-6));
                        // Its color is just below.
                        var m=0u;
                        for(var b=0;b<8&&m==0u;b++){
                            let g=clamp(vec3i(floor(p-up*(.4+.5*f32(b)))),vec3i(0),sz-1);
                            let v=u32(g.x+sz.x*(g.y+sz.y*g.z));
                            m=(pieces[first+v/4u]>>((v%4u)*8u))&255u;
                        }
                        if(j==0u){m=expression(i,in_head(i,o+(start+s)*d),m);}
                        m=torn(m,hurt,j,p/fine,size.y/fine);
                        let lamp=select(0u,32u,j==0u&&helmeted(i)&&(m<8u||m==10u||(m>=12u&&m<15u)));
                        let n=turn(q,up);
                        h=Hit(o+(start+s)*d+n*.08,n,inked_as(i,m)+lamp,start+s,0u);
                        break;
                    }
                    last=s;
                    s+=select(.1,.22,much<.02);
                }
                continue;
            }
            let step_=vec3i(sign(dir));
            var next=(vec3f(c)+step(vec3f(0),dir)-local)*inv;
            var t=0.;var n=-sign(dir)*axis(lo,near);
            for(var k=0;k<120;k++){
                let v=u32(c.x+sz.x*(c.y+sz.y*c.z));
                var m=(pieces[FOLK_BASE+u32(at.w)+v/4u]>>((v%4u)*8u))&255u;
                if(m!=0u){
                    if(j==0u){m=expression(i,in_head(i,o+(start+t)*d),m);}
                    m=torn(m,hurt,j,(vec3f(c)+.5)/fine,size.y/fine);
                    // The helmet has a lamp for the face in it.
                    let lamp=select(0u,32u,j==0u&&helmeted(i)&&(m<8u||m==10u||(m>=12u&&m<15u)));
                    h=Hit(o+(start+t)*d,turn(q,n),inked_as(i,m)+lamp,start+t,0u);break;
                }
                t=min(next.x,min(next.y,next.z));
                if(start+t>=far){break;}
                let side=axis(next,t);
                n=-sign(dir)*side;
                c+=step_*vec3i(side);
                if(any(c<vec3i(0))||any(c>=sz)){break;}
                next+=side*abs(inv);
            }
        }
    return h;
}
// Suits of the crew: orange, blue, green, yellow, red, purple, pink and white. Then
// those of raiders and of station staff.
fn suit_of(c:u32)->vec3f{
    let suits=array<vec3f,10>(vec3f(.92,.27,.015),vec3f(.02,.4,.68),vec3f(.13,.5,.05),vec3f(.9,.58,.03),
        vec3f(.62,.03,.025),vec3f(.27,.07,.58),vec3f(.9,.22,.44),vec3f(.8,.8,.78),
        vec3f(.06,.058,.06),vec3f(.03,.45,.3));
    return suits[min(c,9u)];
}
// What is printed on badges.
fn badge_ink(c:u32)->vec3f{
    if(c==8u){return vec3f(.8,.77,.7);}
    if(c==7u){return vec3f(.05,.07,.11);}
    return suit_of(c)*select(vec3f(.7),vec3f(.5,.2,.2),c==9u);
}
// What people and their clothes are colored.
fn coat(m:u32)->vec3f{
    let k=m%32u;let c=(m/64u)%16u;let who=sort_of(c);
    // Red, orange, brown, grey, black and white fur: most of it, paler parts, and brows.
    // These two are var, as naga makes bad SPIR-V when a constant array is looked up twice.
    var furs=array<vec3f,24>(
        vec3f(.4,.1,.035),vec3f(.78,.58,.43),vec3f(.12,.027,.013),
        vec3f(.7,.27,.055),vec3f(.86,.7,.52),vec3f(.2,.065,.018),
        vec3f(.36,.21,.11),vec3f(.7,.54,.38),vec3f(.1,.05,.028),
        vec3f(.23,.235,.25),vec3f(.6,.6,.6),vec3f(.055,.055,.06),
        vec3f(.03,.027,.029),vec3f(.2,.19,.19),vec3f(.11,.1,.1),
        vec3f(.8,.78,.74),vec3f(.9,.89,.86),vec3f(.3,.27,.25),
        // Green and teal, for scales.
        vec3f(.13,.33,.07),vec3f(.6,.68,.36),vec3f(.03,.1,.03),
        vec3f(.03,.3,.29),vec3f(.5,.7,.6),vec3f(.008,.075,.09));
    let f=min(m/3072u,7u);let tone=.72+.35*f32((m/1024u)%3u);
    // Yellow, amber, green, blue, brown, pink, violet and grey eyes, and their rims.
    var eyes=array<vec3f,16>(
        vec3f(.98,.6,.03),vec3f(.8,.34,.015),vec3f(.85,.26,.02),vec3f(.5,.11,.01),
        vec3f(.24,.62,.1),vec3f(.07,.33,.05),vec3f(.09,.44,.88),vec3f(.03,.19,.52),
        vec3f(.32,.14,.045),vec3f(.16,.06,.02),vec3f(.95,.26,.43),vec3f(.62,.1,.22),
        vec3f(.44,.19,.82),vec3f(.21,.07,.47),vec3f(.5,.56,.6),vec3f(.25,.29,.33));
    let e=2u*min(m/1024u,7u);
    // Gunmetal, steel, white, black, brass, red, blue and green skulls.
    var skulls=array<vec3f,8>(
        vec3f(.15,.158,.175),vec3f(.42,.44,.47),vec3f(.82,.82,.79),vec3f(.03,.031,.035),
        vec3f(.56,.34,.09),vec3f(.5,.04,.025),vec3f(.04,.17,.46),vec3f(.06,.27,.12));
    // Accents, suits, and bands on those, of both players, raiders and station staff.
    let trims=array<vec3f,4>(vec3f(.95,.3,.02),vec3f(.02,.5,.72),vec3f(.5,.03,.02),vec3f(.03,.42,.27));
    let suits=array<vec3f,4>(vec3f(.92,.27,.015),vec3f(.02,.4,.68),vec3f(.06,.058,.06),vec3f(.03,.45,.3));
    switch k{
        case 1u:{return min(furs[3u*f]*tone,vec3f(.9));}
        case 2u:{return min(furs[3u*f+1u]*(.6+.4*tone),vec3f(.92));}
        case 3u:{return eyes[e];}
        case 4u:{return vec3f(.018,.013,.015);}
        case 5u:{return vec3f(.92,.9,.9);}
        case 6u:{return vec3f(.82,.36,.37)*select(1.,.6,f==4u);}
        case 7u:{return min(furs[3u*f]*tone*.93,vec3f(.86));}
        case 8u:{return select(vec3f(.84,.84,.81),vec3f(.09,.088,.09),who==2u);}
        case 9u:{return vec3f(.4,.41,.43);}
        case 10u:{return select(vec3f(.12,.06,.035),vec3f(.012),f==4u);}
        case 14u:{return furs[3u*f+2u];}
        case 11u:{return vec3f(.95,.16,.36);}
        case 13u:{return vec3f(.11,.022,.024);}
        case 15u:{return skulls[min(m/1024u,7u)];}
        case 26u:{return eyes[e];}
        case 27u:{return vec3f(.01,.013,.017);}
        // Pixels that are off.
        case 28u:{return .01+eyes[e]*.018;}
        case 24u:{return vec3f(.36,.012,.012);}
        case 25u:{return vec3f(.07,.012,.012);}
        case 12u:{return eyes[e+1u];}
        case 16u:{return select(vec3f(.04,.05,.078),vec3f(.055,.045,.043),who==2u);}
        case 17u:{return select(suit_of(c),select(vec3f(.5,.03,.02),vec3f(.03,.42,.27),who==3u),who>=2u);}
        case 18u:{return select(select(vec3f(.85,.85,.8),vec3f(.5,.03,.02),who==2u),vec3f(.95,.6,.07),who==3u);}
        // Scars, leather, and warning paint.
        case 29u:{return mix(min(furs[3u*f]*tone,vec3f(.8)),vec3f(.78,.42,.36),.7);}
        case 30u:{return vec3f(.17,.075,.028);}
        case 31u:{return vec3f(.86,.47,.02);}
        case 21u:{return badge_ink(c);}
        case 22u:{return vec3f(.86,.86,.82);}
        case 23u:{return vec3f(.012,.014,.02);}
        case 19u:{return suit_of(c);}
        case 20u:{return select(select(vec3f(.84,.84,.8),vec3f(.07,.09,.13),c==7u),vec3f(.45,.03,.02),who==2u);}
        default:{return vec3f(1.,0.,1.);}
    }
}
// Whether one is in front of what is `most` away.
fn at_visor(o:vec3f,d:vec3f,most:f32)->bool{
    for(var i=0u;i<u32(handles.info.y);i++){
        let ball=handles.people[i].visor;let to=o-ball.xyz;let b=dot(to,d);
        let inside=b*b-dot(to,to)+ball.w*ball.w;
        if(helmeted(i)&&inside>0.&&b<0.&&-b-sqrt(inside)<most){return true;}
    }
    return false;
}
// Helmets have round glass in front, which only the eye notices. It is dark and shiny,
// and the face behind it only just shows.
// Third pass, from here on.
fn visors(seen:vec3f,o:vec3f,d:vec3f)->vec3f{
    var c=seen;
    for(var i=0u;i<u32(handles.info.y);i++){
        let info=handles.people[i].info;
        if(!helmeted(i)){continue;}
        let ball=handles.people[i].visor;let way=handles.people[i].ahead;
        let to=o-ball.xyz;let b=dot(to,d);
        let inside=b*b-dot(to,to)+ball.w*ball.w;
        if(inside<=0.){continue;}
        let t=-b-sqrt(inside);
        if(t<=0.||t>depth){continue;}
        let p=o+t*d;let n=(p-ball.xyz)/ball.w;
        if(dot(n,way.xyz)<HELMET_OPEN){continue;}
        let r=reflect(d,n);
        let f=.1+.6*pow(1.-max(0.,-dot(n,d)),4.);
        // The room in it: a dark deck, a light overhead, and brighter walls between.
        let room=min(1.,zone(p).y);
        var mirror=vec3f(.42,.45,.48)*(.1+.9*smoothstep(-.4,.7,r.y))*room;
        let lamp=smoothstep(.6,.66,r.y)*(1.-smoothstep(.86,.92,r.y))*(1.-smoothstep(.3,.36,abs(r.x)));
        mirror+=vec3f(6.)*lamp*room;
        // A soft streak up on one side, so that it looks like glass from anywhere.
        let across=vec2f(dot(n,cam.right.xyz)+.36,dot(n,cam.up.xyz)-.46);
        let bent=vec2f(across.x*.8+across.y*.6,across.y*.8-across.x*.6);
        mirror+=vec3f(1.3,1.4,1.5)*(1.-smoothstep(.5,1.,length(bent/vec2f(.24,.075))))*select(1.,.9*room,room>0.);
        // Outside it is the sky, and the sun with a glow around it.
        if(room<=0.){
            mirror+=min(rough_sky(r),vec3f(2.))+vec3f(.05,.06,.075)*smoothstep(-.3,.9,dot(r,cam.sun.xyz));
            let near=max(0.,dot(r,cam.sun.xyz));
            let sun=60.*pow(near,400.)+2.5*pow(near,24.);
            if(sun>.02){if(mainHull(p+n*.6,cam.sun.xyz,600.).m==0u){mirror+=vec3f(1.,.95,.86)*sun;}}
        }
        let raider=u32(info.y)%16u==8u;
        let tint=select(vec3f(.04,.05,.062),vec3f(.085,.034,.008),raider);
        c=c*tint+mirror*f;
    }
    return c;
}
fn piece_at(j:u32,o:vec3f,d:vec3f,nearest:Hit)->Hit{
    var h=nearest;
        let item=things.parts[j];
        let rot=mat3x3f(item.x.xyz,item.y.xyz,item.z.xyz);
        let fine=max(1.,item.x.w);
        let ray=transpose(rot)*d*fine;
        let dir=select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
        // As above, start close by.
        let skip=max(0.,dot(item.center.xyz-o,d)-length(item.size.xyz)*.5-2.);
        if(skip>=h.t){return h;}
        let local=transpose(rot)*(o-item.center.xyz)*fine+item.size.xyz*.5+dir*skip;
        let inv=1./dir;
        let a=-local*inv;
        let b=(item.size.xyz-local)*inv;
        let lo=min(a,b);let hi=max(a,b);
        let near=max(lo.x,max(lo.y,lo.z));
        var t=max(0.,near);
        let far=min(h.t-skip,min(hi.x,min(hi.y,hi.z)));
        if(t>=far){return h;}
        var n=-sign(dir)*axis(lo,near);
        for(var k=0;k<1200;k++){
            if(t>=far){break;}
            let p=local+dir*t+sign(dir)*.00015;
            let c=vec3u(p);
            let sz=vec3u(item.size.xyz);
            if(any(c>=sz)||any(p<vec3f(0))){break;}
            let q=c.x+sz.x*(c.y+sz.y*c.z);
            let m=(pieces[u32(item.center.w)+q/4u]>>((q%4u)*8u))&255u;
            if(m!=0u && m!=10u){
                lined=item.size.w>0.&&dot(n.yz,p.yz-item.size.yz*.5)<0.;
                h=Hit(o+(t+skip)*d,rot*n,select(m,4u,m>=15u&&m<30u&&m!=25u),t+skip,1u+j);break;
            }
            let next=(floor(p)+step(vec3f(0),dir)-local)*inv;
            t=min(next.x,min(next.y,next.z));n=-sign(dir)*axis(next,t);
        }
    return h;
}
// For looks where switches have numbers of their own.
fn renumber(h:Hit)->Hit{return h;}
// The nearest of what moves. Each node comes before all that is in its box, and knows
// where to go on after that, so there is nothing to remember on the way.
fn moving(o:vec3f,d:vec3f,nearest:Hit,switches:bool)->Hit{
    var h=nearest;
    let inv=1./select(d,vec3f(1e-7),abs(d)<vec3f(1e-7));
    let end=u32(cam.num.y);
    for(var k=0u;k<end;){
        let lo=things.nodes[2u*k];let hi=things.nodes[2u*k+1u];
        let a=(lo.xyz-o)*inv;let b=(hi.xyz-o)*inv;
        let s=min(a,b);let e=max(a,b);
        if(max(0.,max(s.x,max(s.y,s.z)))>min(h.t,min(e.x,min(e.y,e.z)))){k=u32(lo.w);continue;}
        k++;
        let leaf=u32(hi.w);
        if(leaf==0u){continue;}
        let i=leaf&4095u;
        switch leaf>>12u{
            case 1u:{h=gun_at(i,o,d,h);}
            case 2u:{h=thing(i,o,d,h);}
            case 3u:{h=piece_at(i,o,d,h);}
            case 4u:{h=person_at(i,o,d,h);}
            default:{if(switches){let w=handle_at(i,o,d,h);if(w.t<h.t){h=renumber(w);}}}
        }
    }
    return h;
}
fn trace(o:vec3f,d:vec3f,limit:f32)->Hit{return trace_all(o,d,limit,false);}
fn trace_all(o:vec3f,d:vec3f,limit:f32,switches:bool)->Hit{
    let h=mainHull(o,d,limit);
    if(deck>0u){return h;}
    lined=false;
    return moving(o,d,h,switches);
}
fn panel(h:Hit)->vec3f{
    if(deck>0u){return vec3f(.01,.05,.06);}
    var uv=vec2f(0);var page=0u;
    for(var i=0u;i<u32(cam.num.x);i++){
        let c=cam.panels[3u*i];let across=cam.panels[3u*i+1u].xyz;let down=cam.panels[3u*i+2u].xyz;
        if(u32(c.w)!=h.m){continue;}
        let d=h.p-c.xyz;let v=vec2f(dot(d,across),dot(d,down));
        let deep=abs(dot(d,cross(across,down)));
        if(deep<1.6&&all(v>vec2f(-1))&&v.x<33.&&v.y<25.){uv=v;page=u32(cam.panels[3u*i+1u].w);
            if(dead(c.w)){remark(50.+f32(i),h.p,c.xyz,across,down);return vec3f(.003);}
            remark(1.+f32(i),h.p,c.xyz,across,down);break;}
    }
    if(page>0u){return glass(uv,page);}
    return glass(uv,5856u+select(h.m-15u,h.m-22u,h.m>=26u)*768u);
}
// Text. Places are in letters, 32 by 24.
fn glass(uv:vec2f,text:u32)->vec3f{
    let q=clamp(uv,vec2f(0),vec2f(31.999,23.999));
    let cell=ui[text+u32(q.x)+32u*u32(q.y)];
    let ink=letter(cell,fract(q),pixel);
    let style=cell/256u;
    var fill=vec3f(.003,.011,.022);
    var fg=vec3f(.68,1.0,1.4);
    if(style==2u||style==10u||style==12u){fg=vec3f(2.,.42,.04);}
    if(style==3u){fg=vec3f(.008,.016,.02);fill=vec3f(.04,.82,.58);}
    if(style==4u){fill=vec3f(.014,.095,.105);fg=vec3f(.24,1.6,1.1);}
    if(style==5u){fill=vec3f(.093,.028,.016);fg=vec3f(1.45,.32,.065);}
    // Whether something works.
    if(style==6u){fill=vec3f(.42,1.25,.02);fg=vec3f(0.);}
    if(style==7u){fill=vec3f(.1,.105,.115);fg=vec3f(1.6);}
    if(style==8u){fill=vec3f(.95,.012,.016);fg=vec3f(1.6);}
    return mix(fill,fg,ink);
}

fn hash(k:u32)->u32{
    var x=k; x=(x^(x>>16u))*0x7feb352du;
    x=(x^(x>>15u))*0x846ca68bu;
    return x^(x>>16u);
}
var<private> seed:u32;
fn rand()->f32{seed=hash(seed+31u);return f32(seed)*2.3283064e-10;}
fn hemisphere(n:vec3f)->vec3f{
    let z=rand()*2.-1.;let a=rand()*6.283185;
    return normalize(n+vec3f(sqrt(1.-z*z)*vec2f(cos(a),sin(a)),z));
}
// The light on a door, for the air on its other side: good, bad or critical. Any brighter
// and they turn white.
fn beyond(h:Hit)->vec3f{
    let n=home(h).n;let k=h.m-231u;
    let grade=select(k/3u,k%3u,n.x+n.y+n.z>0.);
    if(grade==0u){return vec3f(.02,.95,.12);}
    if(grade==1u){return vec3f(1.2,.62,.01);}
    return vec3f(1.5,.03,.015);
}
fn albedo(h:Hit)->vec3f{
    let at=home(h);let c=vec3u(at.p-at.n*0.01);
    if(h.m>=2000u){return coat(h.m-2000u);}
    // The rock, the metal and the ice of asteroids.
    if(h.m==250u){
        // Dark iron with rust in patches. Crystals of nickel cross it in bright lines.
        let bit=f32(hash(c.x+c.y*192u+c.z*24576u)&255u)/255.;
        let patch_=f32(hash(c.x/4u+(c.y/4u)*192u+(c.z/4u)*24576u)&255u)/255.;
        let line=(c.x+2u*c.y+c.z)%37u<2u||(c.x+1024u-c.y+2u*c.z)%43u<2u;
        let base=select(vec3f(.075,.08,.09),vec3f(.085,.055,.04),patch_>.8);
        return select(base,vec3f(.2,.205,.225),line&&patch_<.7)*(.6+.6*bit);
    }
    if(h.m==249u){
        // Clear and blue, with frost on it.
        let bit=f32(hash(c.x/2u+(c.y/2u)*192u+(c.z/2u)*24576u)&255u)/255.;
        let frost=f32(hash(c.x/5u+(c.y/5u)*192u+(c.z/5u)*24576u)&255u)/255.;
        return mix(vec3f(.05,.16,.26),vec3f(.13,.25,.33),frost*frost)*(.7+.5*bit);
    }
    if(h.m==254u){
        let fleck=f32(hash(c.x/3u+(c.y/3u)*192u+(c.z/3u)*24576u)&255u)/255.;
        return vec3f(.075,.062,.052)*(.6+.7*fleck);
    }
    if(h.m==255u){return vec3f(.78,.33,.018)*(.75+.35*f32(hash(c.x+c.y*192u+c.z*24576u)&255u)/255.);}
    if(h.m>=89u&&h.m<100u){
        if(h.m==99u){return vec3f(.56,.56,.52);}
        if(h.m==89u){return vec3f(.02,.2,.6);}
        // Switches: plate, ink, slot, handle, metal, then lamps.
        let tint=array<vec3f,9>(vec3f(.05,.056,.064),vec3f(.85),vec3f(.012),vec3f(.9,.2,.02),
            vec3f(.42,.44,.46),vec3f(.05),vec3f(.02,.5,.2),vec3f(.6,.15,.005),vec3f(.6,.03,.02));
        return tint[min(h.m-90u,8u)];
    }
    if(h.m>=231u&&h.m<240u){return beyond(h)*.2;}
    if(h.m==246u){return vec3f(.07,.22,.035)*(.55+.9*f32(hash(c.x+c.y*192u+c.z*24576u)&255u)/255.);}
    if(h.m>=100u){return paint(h.m-100u)*(0.94+0.12*f32(hash(c.x+c.y*192u+c.z*24576u)&255u)/255.);}
    if(h.m>=32u){
        let i=3u*(h.m-32u);let c=cam.items[i];let q=cam.items[i+1u];
        if(cam.items[i+2u].w>1.5){return paint(u32(cam.items[i+2u].w-1.5));}
        if(cam.items[i+2u].w>.5){return cam.items[i+2u].xyz;}
        let p=turn(vec4f(-q.xyz,q.w),h.p-c.xyz)/c.w;let a=abs(p);
        // Dark corner frame, and a pale label across the middle.
        let mid=a.x+a.y+a.z-max(a.x,max(a.y,a.z))-min(a.x,min(a.y,a.z));
        if(mid>.84){return vec3f(.05);}
        let small=min(a.x,min(a.y,a.z));
        if(mid<.5&&small<.12){return vec3f(.7,.68,.6);}
        return cam.items[i+2u].xyz;
    }
    let grain=0.94+0.12*f32(hash(c.x+c.y*192u+c.z*24576u)&255u)/255.;
    switch h.m{
        case 14u:{return vec3f(.04,.78,.53)*grain;}
        // Air pipes, and the bands on them.
        case 30u:{return vec3f(.8,.8,.77)*grain;}
        case 31u:{return vec3f(.03,.42,.27)*grain;}
        case 12u:{return vec3f(.32,.015,.01);}
        case 23u:{return vec3f(.8);}
        case 24u:{return vec3f(.17,.15,.14)*grain;}
        case 25u:{
            let line=(vec3u(c.x,c.y,c.z)%4u)==vec3u(0);
            return select(vec3f(.012,.03,.11),vec3f(.05,.09,.2),u32(line.x)+u32(line.y)+u32(line.z)>=2u);
        }
        case 22u:{return vec3f(.2,.09,.04);}
        case 19u,20u,21u:{return vec3f(.94,.09,.008);}
        case 11u:{return select(vec3f(.8),vec3f(.03,.42,.27),fit().x>0.);}
        case 1u:{return vec3f(.75,.735,.69)*grain;}
        case 2u:{return vec3f(.39,.41,.43)*grain;}
        case 3u:{return vec3f(.105,.126,.15)*grain;}
        case 4u:{return vec3f(.023,.025,.029)*grain;}
        case 5u:{return vec3f(.74,.083,.018)*grain;}
        case 8u,28u,29u:{return vec3f(.008,.026,.041);}
        case 6u:{return vec3f(.11);}
        case 9u:{return vec3f(.63,.27,.09)*grain;}
        default:{return vec3f(.8);}
    }
}
fn zone(p:vec3f)->vec4f{
    if(fit().x>0.){
        let t=vec3i(floor(p/64.));
        if(any(t<vec3i(0))||any(t>=vec3i(7,7,8))){return vec4f(0);}
        let i=u32(t.x+7*(t.y+7*t.z));
        var bits=0u;
        if(deck==0u){bits=u32(cam.lit[i/64u][(i/16u)%4u]);}
        else{bits=u32(fleet.ships[deck-1u].lit[i/64u][(i/16u)%4u]);}
        return vec4f(0,f32((bits>>(i%16u))&1u)*plant().w,0,0);
    }
    for(var i=0u;i<4u;i++){if(p.z<cam.pod[i].x){return cam.pod[i]*vec4f(1,plant().w,1,1);}}
    return vec4f(0);
}
// Whether the emergency light of the tile at p is lit.
fn alert(p:vec3f)->f32{
    let t=vec3i(floor(p/64.));
    if(deck>0u||cam.cfg.x==0.||any(t<vec3i(0))||any(t>=vec3i(7,7,8))){return 0.;}
    let i=u32(t.x+7*(t.y+7*t.z));
    return f32((u32(cam.beacons[i/64u][(i/16u)%4u])>>(i%16u))&1u);
}
fn emission(h:Hit)->vec3f{
    let m=h.m;
    if(m>=2000u&&((m-2000u)&63u)==26u){return coat(m-2000u)*1.15;}
    if(m>=2000u&&((m-2000u)&32u)!=0u){return coat(m-2000u)*vec3f(.27,.255,.23);}
    if(m==12u){return vec3f(9.,.3,.12)*alert(h.p);}
    if(m>=89u&&m<100u){
        // The words can be read in the dark.
        if(m==91u){return vec3f(.34,.36,.36);}
        if(m==93u){return vec3f(.1,.02,.002);}
        if(m==96u){return vec3f(.1,2.2,.7);}
        if(m==97u){return vec3f(1.5,.17,.005);}
        if(m==98u){return vec3f(3.4,.12,.06);}
        if(m==89u){return vec3f(.01,.12,1.4);}
        return vec3f(0.);
    }
    if(m>=231u&&m<240u){return beyond(h);}
    if(m>=30u||m==25u){return vec3f(0);}
    if(m==24u){return vec3f(1.5,.26,.03)*plant().x;}
    if(m==23u){return vec3f(6.,5.8,5.2)*plant().z;}
    if(m==14u){return vec3f(.012,.21,.095);}
    if(m==22u){return vec3f(5.,1.9,.5)*fit().z;}
    if(m>=19u){return vec3f(.64,.055,.004);}
    if(m==11u){return vec3f(.32,.83,.54);}
    if(m==13u){return vec3f(.8,.19,.018);}
    let light=zone(h.p).y;
    if(m==6u){return vec3f(4.,3.85,3.6)*light;}
    if(m==7u){return vec3f(.45,1.8,2.4)*light;}
    return vec3f(0);
}
// GGX microfacet lobe. All lighting is accumulated in linear space.
fn spec(h:Hit,v:vec3f,l:vec3f)->vec3f{
    let half_dir=normalize(v+l);let nh=max(0.,dot(h.n,half_dir));
    let nv=max(.001,dot(h.n,v));let nl=max(.001,dot(h.n,l));
    let a=select(.25,.07,h.m==8u||h.m==9u||h.m==3u||h.m==255u||h.m==250u||h.m==249u);
    let f0=select(vec3f(.04),albedo(h),h.m==9u||h.m==255u||h.m==250u);
    let f=f0+(1.-f0)*pow(1.-clamp(dot(half_dir,v),0.,1.),5.);
    let denom=nh*nh*(a*a-1.)+1.;
    let k=a*.5;
    return a*a*f/(4.*denom*denom*mix(nv,1.,k)*mix(nl,1.,k));
}
// One exposure serves indoors and out, so these are weighed against the cabin lamps.
const SUN=vec3f(3.4,3.25,3.05);
const SKY=.5;
fn solar(h:Hit,v:vec3f,gloss:bool)->vec3f{
    let l=sunlight();
    let nl=dot(l,h.n);
    if(nl<=0.){return vec3f(0);}
    if(trace(h.p+.012*h.n,l,900.).m!=0u){return vec3f(0);}
    var brdf=albedo(h);
    if(gloss){brdf+=spec(h,v,l);}
    return SUN*nl*brdf;
}
// Two nearby fixture samples. Verify that the emitter still exists and is visible.
fn cabin(h:Hit,v:vec3f)->vec3f{
    var sum=vec3f(0);
    if(fit().x>0.){
        // Light from this tile and the neighbor on the nearest side, so
        // brightness carries through an open hatch.
        let tile=floor(h.p/64.)*64.+32.;
        let off=h.p-tile;let mag=abs(off);
        var side=vec3f(0,0,sign(off.z));
        if(mag.x>mag.z){side=vec3f(sign(off.x),0,0);}
        if(mag.y>max(mag.x,mag.z)){side=vec3f(0,sign(off.y),0);}
        for(var i=0;i<2;i++){
            let lamp=tile+side*f32(i)*64.+vec3f(.5,11.5,.5);
            let on=zone(lamp).y;let red=alert(lamp);
            let delta=lamp-h.p;let l=normalize(delta);
            let nl=dot(h.n,l);
            if(on+red==0.||nl<=0.){continue;}
            if(trace(h.p+h.n*.012,l,length(delta)-.1).m==0u){
                sum+=(vec3f(.95,.93,.88)*on+vec3f(1.3,.05,.03)*red)*albedo(h)*nl*330./(230.+dot(delta,delta));
            }
        }
        return sum;
    }
    if(h.p.x>135. && h.p.x<241. && h.p.z>118. && h.p.z<182.){
        let lamp=vec3f(clamp(h.p.x,160.,218.),select(80.,89.,h.p.x>183.),150.);
        let delta=lamp-h.p;
        if(trace(h.p+h.n*.012,normalize(delta),length(delta)-.1).m==0u){
            sum+=vec3f(.68,.86,1.)*albedo(h)*max(0.,dot(h.n,normalize(delta)))*290./(200.+dot(delta,delta))*zone(vec3f(96,64,150)).y;
        }
        return sum;
    }
    if(zone(h.p).y==0.||h.p.y>=89.||abs(h.p.x-96.)>39.){return sum;}
    for(var i=0;i<2;i++){
        let j=clamp(floor((h.p.z-22.)/32.),0.,7.);
        let jitter=select(.16,1.,cam.frame.z>0.);
        let light=vec3f(84.5+24.*f32(i)+7.*(rand()-.5)*jitter,89.5,38.5+j*32.+22.*(rand()-.5)*jitter);
        let dl=light-h.p;let l=normalize(dl);
        let nl=max(dot(l,h.n),0.);
        if(nl<=0.){continue;}
        let oc=trace(h.p+h.n*.012,l,length(dl)+.1);
        if(oc.m==6u && zone(oc.p).y>0.){
            let f=zone(oc.p).y*nl*max(l.y,0.)*185./(120.+dot(dl,dl));
            sum+=vec3f(1.,.95,.87)*f*(albedo(h)+min(spec(h,v,l),vec3f(.8)));
        }
    }
    return sum;
}
fn flood(h:Hit)->vec3f{
    var sum=vec3f(0);
    for(var i=0u;i<4u;i++){
        let lamp=cam.lamps[2u*i];
        if(lamp.w<.5){continue;}
        var at=lamp.xyz;var way=cam.lamps[2u*i+1u].xyz;
        // They are placed in the axes of the ship that the eye is on.
        if(deck>0u){at=over(at);way=along(way);}
        let delta=at-h.p;let l=normalize(delta);
        let nl=dot(h.n,l);let cone=smoothstep(.45,.8,dot(-l,way));
        if(nl<=0.||cone<=0.){continue;}
        if(trace(h.p+h.n*.012,l,length(delta)-1.).m==0u){
            sum+=vec3f(1.,.97,.88)*albedo(h)*nl*cone*9000./(900.+dot(delta,delta));
        }
    }
    return sum;
}
fn world(v:vec3f)->vec3f{if(bent==2u){return mat3x3f(cam.far_x.xyz,cam.far_y.xyz,cam.far_z.xyz)*v;}return mat3x3f(cam.basis_x.xyz,cam.basis_y.xyz,cam.basis_z.xyz)*v;}
fn sky(local:vec3f)->vec3f{return SKY*heavens(local);}
fn space_row(i:u32)->vec4f{if(bent==2u){return cam.far_space[i];}return cam.space[i];}
// Light of the stars and planets that can be seen from here. See space.wgsl.
fn heavens(local:vec3f)->vec3f{
    let c=space(select(cam.place.xyz,cam.far_place.xyz,bent==2u),world(local),2.*cam.forward.w/cam.frame.y);
    // It takes a moment for eyes to see much of the sky, but not next to all this.
    return select(1.,1.7,bent==2u)*pow(max(c,vec3f(0.)),vec3f(2.2))*(1.+2.*smoothstep(.9,1.5,max(c.r,max(c.g,c.b))));
}
fn rough_sky(local:vec3f)->vec3f{sp_rough=true;let c=sky(local);sp_rough=false;return c;}
fn sunshine()->vec3f{
    // No star shines into the throat, so that one ship passes from the light of one to that
    // of the other.
    let inside=cam.gate_z.w>0.&&bent==0u;
    let far=select(1.,smoothstep(.02,.6,abs(cam.gate_n.w)/max(cam.gate_r.z,1.)),inside);
    return far*SUN*select(cam.shine.rgb,cam.far_shine.rgb,bent==2u);}
// Whether the screen at p has a picture.
fn picture(p:vec3f)->bool{
    if(cam.cfg.x==0.){
        // The stock ship.
        return ((u32(cam.feeds[0].x)>>select(0u,1u,p.x>200.))&1u)>0u;
    }
    let t=vec3i(floor(p/64.));
    if(any(t<vec3i(0))||any(t>=vec3i(7,7,8))){return false;}
    let i=u32(t.x+7*(t.y+7*t.z));
    return ((u32(cam.feeds[i/64u][(i/16u)%4u])>>(i%16u))&1u)>0u;
}
// Lines across a screen. They fade out where they would be finer than the pixels,
// and when zoomed in on.
fn raster(h:Hit,d:vec3f)->f32{
    let v=select(h.p.y,h.p.z,abs(h.n.y)>.5);
    let pixel=2.*h.t*cam.forward.w/cam.frame.y;
    let show=smoothstep(.012,.04,pixel)*(1.-smoothstep(.12,.3,pixel));
    return 1.-.2*show*step(.5,fract(v*2.));
}
// Which of the screens at the helm p is on, and where from its top left corner.
fn monitor(p:vec3f,first:u32,end:u32)->vec3f{
    for(var i=first;i<end;i++){
        let c=cam.monitors[5u*i];
        if(c.w<.5){continue;}
        let a=cam.monitors[5u*i+1u];let b=cam.monitors[5u*i+2u];
        let r=p-c.xyz;let u=dot(r,a.xyz);let v=dot(r,b.xyz);
        if(u>=0.&&u<a.w&&v>=0.&&v<b.w&&abs(dot(r,cross(a.xyz,b.xyz)))<1.6){return vec3f(u,v,f32(i));}
    }
    return vec3f(0.,0.,-1.);
}
// The ray that a place on a screen stands for.
fn through(at:vec3f)->vec3f{
    let i=u32(at.z);
    let w=cam.monitors[5u*i+1u].w;let t=cam.monitors[5u*i+2u].w;
    let q=vec2f(2.*at.x-w,t-2.*at.y)/t*cam.monitors[5u*i+3u].w;
    return normalize(turn(cam.monitors[5u*i+4u],vec3f(q,-1.)));
}
// The nearest of what the other ships and the works of a station have on a ray, if it is
// nearer than what is there already. Leaves `deck` at the ship that it is on.
fn others_at(s:Seen,start:vec3f,toward:vec3f)->Seen{
    var h=s.h;var d=s.d;var found=0u;deck=0u;
    if(cam.fleet.w>0.&&cam.cfg.w==0.){
        let h2=scaffold(start,toward,h.t);
        if(h2.m!=0u){h=h2;}
    }
    for(var k=1u;k<=u32(cam.fleet.x);k++){
        deck=k;
        if(bent==2u&&works_state()<2.){continue;}
        let there=over(start);let ray=along(toward);
        if(has_works()){
            let h2=scaffold(there,ray,h.t);
            if(h2.m!=0u){h=h2;d=ray;found=k;}
        }
        if(!boxed(there,ray,fleet.ships[k-1u].lo.xyz,fleet.ships[k-1u].hi.xyz,h.t)){continue;}
        glazing=feed==0.&&cam.cfg.w==0.&&bent==0u;
        let h2=mainHull(there,ray,h.t);
        glazing=false;
        if(h2.m!=0u){h=h2;d=ray;found=k;}
    }
    deck=found;
    return Seen(h,d,s.c);
}
// 1 for a pixel whose ray went around the wormhole, and 2 if it went through.
var<private> bent:u32=0u;
struct Way {o:vec3f,d:vec3f,glow:vec3f}
// How large the sphere around a wormhole is `l` from the middle of its throat, and how fast
// that grows. See wormhole.rs.
fn hole_size(l:f32,r:vec3f)->vec2f{
    let u=abs(l)/r.z;
    if(u>=1.){return vec2f(r.y+abs(l)-r.z,sign(l));}
    return vec2f(r.x+r.z*u*u*u*(1.-.5*u),sign(l)*u*u*(3.-2.*u));
}
// Follows light through the curved space around the wormhole. That stays in a plane, so two
// numbers say where it is: how far from the middle of the throat, and how far around. Sets
// `bent`, and gives the ray that comes out, in cells of the ship the eye is on.
fn bend(o:vec3f,d:vec3f,h:Hit)->Way{
    var out=Way(o,d,vec3f(0));
    // The station that it belongs to.
    let was=deck;var at=0u;
    if(cam.fleet.w<2.){
        for(var k=1u;k<=u32(cam.fleet.x);k++){if(fleet.ships[k-1u].lo.w>=2.){at=k;}}
        if(at==0u){return out;}
    }
    deck=at;
    var p=o;var v=d;
    if(at>0u){p=over(o);v=along(d);}
    var inside=cam.gate_z.w>0.;
    // It grows out of nothing, and trembles until it is there.
    let r=cam.gate_r.xyz*cam.gate.w;
    var e=p-cam.gate.xyz;var l:f32;var n:vec3f;
    let own=was==0u&&at>0u;
    // The way there is shorter than it looks: go by where the ship is.
    let off=p-over_or(cam.mid.xyz,at);
    if(inside){l=cam.gate_n.w+dot(off,cam.gate_n.xyz);inside=l<r.z;}
    if(inside){
        let aside=off-cam.gate_n.xyz*dot(off,cam.gate_n.xyz);let here=hole_size(l,r);
        n=normalize(cam.gate_n.xyz*here.x+aside);
        // The way through, for an eye beside the middle of the ship, is not along n in there:
        // it leans as much as the sphere grows. Bring the ray over to n.
        let m=normalize(cam.gate_n.xyz+aside*here.y/here.x);
        let k=cross(m,n);let c=dot(m,n);
        v=v*c+cross(k,v)+k*dot(k,v)/(1.+c);
        if(h.m!=0u&&own&&h.t<1600.){deck=was;return out;}
    }else{
        let b=dot(e,v);let c=dot(e,e)-r.y*r.y;
        if(c>0.){
            let q=b*b-c;
            if(b>=0.||q<=0.){deck=was;return out;}
            let t=-b-sqrt(q);
            if(h.m!=0u&&h.t<t){deck=was;return out;}
            e+=v*t;l=r.z;n=e/r.y;
        }else{
            let far=length(e);n=e/max(far,1e-3);
            var lo=0.;var hi=r.z;
            for(var k=0;k<18;k++){let m=(lo+hi)*.5;if(hole_size(m,r).x<far){lo=m;}else{hi=m;}}
            l=(lo+hi)*.5;
        }
        // What is in there itself is seen as it is.
        if(h.m!=0u&&own&&distance(p+v*h.t,cam.gate.xyz)<r.y){deck=was;return out;}
    }
    var go=dot(v,n);var side=v-n*go;
    let turn_=length(side);
    side=select(normalize(cross(n,vec3f(.31,.8,.51))),side/max(turn_,1e-9),turn_>1e-6);
    var b=hole_size(l,r).x*turn_;
    let rough_=1.-smoothstep(.75,1.,cam.gate.w);
    if(rough_>0.&&!inside){
        let q=into_gate(n);let w=atan2(q.y,q.x);let t=cam.gate_y.w;
        b*=1.+rough_*.075*(sin(w*5.+t*3.1)+sin(w*9.-t*4.3)+sin(b/r.x*14.-t*9.));
    }
    // Leapfrog. The steps are shorter where space bends.
    var a=0.;var glow=0.;let start=l;
    var s=hole_size(l,r);var pull=b*b*s.y/(s.x*s.x*s.x);
    for(var k=0;k<420;k++){
        let step_=r.z*mix(.012,.04,smoothstep(.15,.8,abs(l)/r.z));
        let half_=go+pull*step_*.5;
        let before_=l;
        l+=half_*step_;
        let mid=hole_size((l+before_)*.5,r).x;
        a+=b/(mid*mid)*step_;
        s=hole_size(l,r);pull=b*b*s.y/(s.x*s.x*s.x);
        go=half_+pull*step_*.5;
        let u=l/(r.z*.16);glow+=exp(-u*u)*step_/r.z;
        if(abs(l)>=r.z&&l*go>0.){break;}
    }
    // Where it is out in flat space again.
    let through_=l<0.;
    let e2=n*cos(a)+side*sin(a);let f=side*cos(a)-n*sin(a);
    let turned=min(b/r.y,.99999);
    var w=e2*sqrt(1.-turned*turned)+f*turned;
    var q=e2*(r.y+max(abs(l)-r.z,0.));
    if(through_){
        // The other end looks the other way.
        w-=2.*cam.gate_x.xyz*dot(w,cam.gate_x.xyz);
        q-=2.*cam.gate_x.xyz*dot(q,cam.gate_x.xyz);
    }
    q+=cam.gate.xyz;
    if(at>0u){
        // Back to the axes of the ship that the eye is on.
        let ship=fleet.ships[at-1u];let back=vec4f(-ship.turn.xyz,ship.turn.w);
        q=turn(back,q-ship.at.xyz)+cam.mid.xyz;w=turn(back,w);
    }
    deck=at;
    bent=select(1u,2u,through_);
    // Light that goes around for long picks up some of what keeps it open.
    let waver=1.+1.5*rough_;
    out=Way(q,normalize(w),vec3f(.12,.2,.32)*(max(glow-.42,0.)*.22*waver+glow*rough_*.2));
    deck=0u;
    return out;
}
fn over_or(p:vec3f,at:u32)->vec3f{if(at==0u){return cam.mid.xyz;}return over(p);}
// Whether this pixel has its color already, and then no light falls on it.
var<private> done:bool=false;
var<private> sliced:bool=false;
// First pass: what is seen, and in which of the ships. A color only counts once it is
// `done`.
fn look_at(eye:vec3f,way:vec3f)->Seen{
    var out=Seen(Hit(eye,vec3f(0),0u,1e5,0u),way,vec3f(0));
    var o=eye;var d=way;var past=0.;
    let above=cam.cfg.w>0.&&eye.y>cam.cfg.w;
    if(above){
        if(d.y>=-.0001){return out;}
        past=(cam.cfg.w-eye.y)/d.y;
        o+=d*past;
    }
    var cut=false;
    glazing=cam.cfg.w==0.;
    var h=trace_all(o,d,1e5,true);
    glazing=false;
    // Rows of screens in view are at most 720 or so, and a cell is about a letter.
    pixel=clamp(h.t*.0014,.02,.4);
    // Screens without a picture are as near as any wall: nothing outside shows on them.
    out.h.t=h.t;
    h=tube_of(h,d);
    if(h.m==28u&&picture(h.p-h.n*.01)){
        // Carry on from the far side of the armor, nine cells on. That is the
        // view from there, and it lines up with the guns and the marks.
        feed=raster(h,d);
        let jump=9.05/max(.05,abs(dot(d,h.n)));
        o=h.p+d*jump;past+=h.t+jump;
        h=trace(o,d,1e5);
    }else if(h.m==29u){
        let at=monitor(h.p,0u,7u);
        if(at.z<0.){return settled(out,vec3f(.004));}
        let i=u32(at.z);
        // The state of a screen that is seen from afar is four more, and its
        // letters are twice as large.
        let state=cam.monitors[5u*i].w;
        let size=vec2f(cam.monitors[5u*i+1u].w,cam.monitors[5u*i+2u].w);
        if(dead(state)){
            remark(40.+at.z,h.p,cam.monitors[5u*i].xyz,cam.monitors[5u*i+1u].xyz,cam.monitors[5u*i+2u].xyz);
            return settled(out,vec3f(.003));
        }
        let q=at.xy*select(1.,.5,state%8.>4.);
        if(q.y<1.&&q.x<40.){
            // One line of text, a cell to the letter.
            let word=ui[10464u+i*40u+u32(q.x)];
            if(word!=0u){
                guide=600.;
                remark(20.+at.z,h.p,cam.monitors[5u*i].xyz,cam.monitors[5u*i+1u].xyz,cam.monitors[5u*i+2u].xyz);
                let ink=letter(word,fract(q),pixel);
                let style=word/256u;
                var back=vec3f(.014,.095,.105);var front=vec3f(.24,1.6,1.1);
                if(style==3u){back=vec3f(.04,.82,.58);front=vec3f(.008,.016,.02);}
                if(style==5u){back=vec3f(.093,.028,.016);front=vec3f(1.45,.32,.065);}
                return settled(out,mix(back,front,ink));
            }
        }
        let way=through(vec3f(askew(at.xy,size,harm_of(state),0.),at.z));
        if(state>8.){
            // A page of the sensor station, below the label and in the middle.
            let page=u32(state)/8u-1u;
            let wide=cam.monitors[5u*i+1u].w;let tall=cam.monitors[5u*i+2u].w-2.;
            let p=vec2f(at.x-.5*(wide-tall*4./3.),at.y-2.)*24./tall;
            if(any(p<vec2f(0))||p.x>=32.||p.y>=24.){return settled(out,vec3f(.003,.011,.022));}
            guide=600.;
            remark(20.+at.z,h.p,cam.monitors[5u*i].xyz,cam.monitors[5u*i+1u].xyz,cam.monitors[5u*i+2u].xyz);
            let start=10744u+page*768u;
            return settled(out,glass(p,start));
        }
        if(state%4.>=2.){
            // Carry on from the camera instead.
            if(harm_of(state).x>0.){remark(40.+at.z,h.p,cam.monitors[5u*i].xyz,cam.monitors[5u*i+1u].xyz,cam.monitors[5u*i+2u].xyz);}
            feed=raster(h,d);
            d=way;o=cam.monitors[5u*i+3u].xyz;
            ray_o=o;ray_d=d;
            h=trace(o,d,1e5);
        }
    }else if(h.m==26u&&cam.monitors[35].w>1.5){
        // Tactical is the world itself, from outside. What is written on it goes on later.
        let at=monitor(h.p,7u,8u);
        if(at.z<0.){return settled(out,vec3f(.004));}
        remark(27.,h.p,cam.monitors[35].xyz,cam.monitors[36].xyz,cam.monitors[37].xyz);
        feed=raster(h,d);
        let size=vec2f(cam.monitors[36].w,cam.monitors[37].w);
        d=through(vec3f(askew(at.xy,size,harm_of(cam.monitors[35].w),0.),at.z));o=cam.monitors[38].xyz;
        // Nothing nearer than this is there.
        cut=cam.place.w>0.;
        if(cut){o+=d*cam.place.w/max(dot(d,turn(cam.monitors[39],vec3f(0.,0.,-1.))),.05);}
        ray_o=o;ray_d=d;
        h=trace(o,d,1e5);
    }
    // The other hulls, each in its own axes. Lighting there works the same way.
    var all=others_at(Seen(h,d,vec3f(0)),o,d);
    if(cam.gate.w>.01&&cam.cfg.w==0.&&!cut){
        let way=bend(o,d,all.h);
        if(bent>0u){
            ray_o=way.o;ray_d=way.d;extra=way.glow;past=0.;
            // What is on this side can be seen around the wormhole. Of the other side only what
            // stands there: the station, which looks the same everywhere, and its ring.
            var first=Hit(ray_o,vec3f(0),0u,1e5,0u);
            if(bent==1u||(cam.fleet.w>=2.&&deck==0u)){
                if(bent==1u){first=trace(ray_o,ray_d,1e5);}else{first=mainHull(ray_o,ray_d,1e5);}
            }
            all=others_at(Seen(first,ray_d,vec3f(0)),ray_o,ray_d);
            glazed.w=1e6;
        }
    }
    h=all.h;d=all.d;
    lined=lined&&deck==0u&&bent==0u;
    sliced=(above||cut)&&h.t<.01;
    h.t+=past;
    return Seen(h,d,vec3f(0));
}
fn settled(s:Seen,c:vec3f)->Seen{done=true;var out=s;out.c=c;return out;}
// What is seen, the way to it in the axes of the ship on deck, and its color if that
// is known already.
struct Seen {h:Hit,d:vec3f,c:vec3f}
// Second pass: its color.
fn render(h:Hit,d:vec3f)->vec3f{
    let lamps=lined;
    // Material sliced by the cutaway reads as a flat plan.
    if(sliced&&h.m!=0u){guide=730.;return albedo(h)*1.1+vec3f(.05,.02,.01);}
    if(h.m==0u){return sky(d);}
    if((h.m>=15u&&h.m<=18u)||h.m==26u||h.m==27u){guide=600.;return panel(h);}
    if(h.m==28u||h.m==29u){
        // No signal.
        guide=640.;
        return vec3f(.006,.009,.011)*(.6+.8*f32(hash(u32(h.p.y*4.))&255u)/255.);
    }
    let base=albedo(h);
    guide=f32(select(min(h.m,27u),h.m-222u,h.m>=249u))*16.+dot(h.n,vec3f(1,2,3))+4.;
    // Letters are too small to be smoothed over.
    if(h.m>=89u&&h.m<100u){guide=1000.+f32(h.m);}
    if(h.m>=2000u){guide=f32(h.m)*8.+dot(h.n,vec3f(1,2,3));}
    var direct=vec3f(0);
    if(!lamps){direct=solar(h,-d,true);}
    if(direct.r>0.){guide+=256.;}
    var color=direct+cabin(h,-d)+emission(h);
    if(lamps){color+=base*vec3f(.5,.53,.5)*(.8+.2*h.n.y);}else{color+=flood(h);}
    if(cam.frame.w>0.&&feed==0.){
        color+=base*headlamp(h.p,h.n);
    }
    // INDIRECT START
    if(cam.frame.z<.5){return color+base*vec3f(.024,.038,.06)*cam.cfg.y;}
    let bounce=hemisphere(h.n);
    let second=trace(h.p+h.n*.012,bounce,500.);
    // One cosine-weighted diffuse bounce of sunlight. A faint cool environment
    // term provides shadow detail and short-range contact occlusion.
    var fill=vec3f(.024,.037,.062);
    if(second.m!=0u){
        fill*=.13+.87*smoothstep(0.,40.,second.t);
        fill+=.5*solar(second,-bounce,false)+.018*emission(second);
    }
    color+=base*fill*cam.cfg.y;
    if(h.m==8u||h.m==9u){
        let r=reflect(d,h.n);let refl=trace(h.p+.012*h.n,r,500.);
        if(refl.m!=0u){color+=.24*(solar(refl,-r,false)+emission(refl)+.08*albedo(refl));}
    }
    return color;
    // INDIRECT END
}
// Water in the air fogs while a room is pumped out or filled.
fn hazy(seen:vec3f,o:vec3f,d:vec3f)->vec3f{
    var c=seen;
    for(var i=0u;i<u32(HAZE_ROWS)/2u;i++){
        let lo=fleet.haze[2u*i];let hi=fleet.haze[2u*i+1u];
        if(lo.w<=0.){break;}
        deck=u32(hi.w);
        var eye=o;var ray=d;
        if(deck>0u){eye=over(o);ray=along(d);}
        let inv=1./select(ray,vec3f(1e-7),abs(ray)<vec3f(1e-7));
        let a=(lo.xyz-eye)*inv;let b=(hi.xyz-eye)*inv;
        let s=min(a,b);let e=max(a,b);
        let near=max(0.,max(s.x,max(s.y,s.z)));
        let far=min(depth,min(e.x,min(e.y,e.z)));
        if(far<=near){continue;}
        // It is as bright as the lights in the room.
        let light=.12+.88*zone((lo.xyz+hi.xyz)*.5).y;
        // From outside, the boxes stick out of the hull a little here and there.
        let thick=1.-exp(-max(0.,far-near-6.)*.034*lo.w);
        c=mix(c,vec3f(.24,.305,.39)*light,min(thick,.85));
        if(thick>.03){mark=0.;}
    }
    deck=0u;
    return c;
}
// Smooth noise in space, from 0 to 1.
fn wisps(p:vec3f)->f32{
    let i=vec3i(floor(p));let f=fract(p);let w=f*f*(3.-2.*f);
    var sum=0.;
    for(var k=0;k<8;k++){
        let o=vec3i(k&1,(k>>1u)&1,k>>2u);let c=i+o;
        let m=mix(1.-w,w,vec3f(o));
        sum+=m.x*m.y*m.z*f32(hash(u32(c.x*151+c.y*17581+c.z*777731))&255u)/255.;
    }
    return sum;
}
// What a window reflects, for looks that have no better idea.
fn reflected(p:vec3f,r:vec3f)->vec3f{
    let room=zone(p).y;
    if(room<=0.){return min(rough_sky(r),vec3f(1.));}
    return vec3f(.42,.45,.48)*room*(.3+.7*smoothstep(-.4,.7,r.y));
}
// The glare of the window in front of this pixel: the room in it, streaks that slide
// along as one walks by, and the sun, either in it or behind it.
fn window_glare(d0:vec3f)->vec3f{
    if(glazed.w>=min(depth,1e5)){return vec3f(0);}
    deck=glazed_deck;
    var o=cam.eye.xyz;var d=d0;
    if(deck>0u){o=over(o);d=along(d0);}
    let n=glazed.xyz;let p=o+d*glazed.w+n*.05;let r=reflect(d,n);
    let flat=1.-max(0.,-dot(d,n));
    let f=.05+.6*pow(flat,4.);
    var c=min(reflected(p,r),vec3f(1.6))*f;
    // The light on this side of it. Out in space there is only the sun.
    let room=zone(p+n).y;
    let l=sunlight();let side=dot(l,n);
    var sun=0.;
    let near=max(0.,dot(select(d,r,side>0.),l));
    if(near>.3||(room<=0.&&side>0.)){
        sun=select(0.,1.,mainHull(p+n*select(-1.2,.6,side>0.),l,900.).m==0u);
    }
    let across=select(vec3f(1.,0.,0.),vec3f(0.,0.,1.),abs(n.x)>.5);
    let up=select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(n.y)>.5);
    let s=dot(p,across+up*.55)/22.+dot(r,across+up*.55)*.9;
    let k=fract(s);
    let streak=smoothstep(.12,.2,k)*(1.-smoothstep(.42,.5,k))+.6*smoothstep(.56,.6,k)*(1.-smoothstep(.66,.7,k));
    let lit=max(.8*room,select(.12,.9*sun,side>0.)*step(room,0.));
    c+=vec3f(.038,.041,.044)*streak*lit;
    // Seen against the sun, dust on it lights up.
    let glint=select(.5*pow(near,10.),14.*pow(near,500.)+.55*pow(near,20.),side>0.);
    c+=vec3f(1.,.9,.74)*glint*sun;
    deck=0u;
    return c;
}
// The lamp on the head of the one who plays, which is not where the picture is taken
// from if they are seen from behind.
fn headlamp(p:vec3f,n:vec3f)->f32{return headlamp_at(p,n)*headlamp_clear(p,n);}
fn headlamp_at(p:vec3f,n:vec3f)->f32{
    let to=p-vec3f(cam.basis_x.w,cam.basis_y.w,cam.basis_z.w);
    let t=max(length(to),.01);let way=to/t;
    return pow(max(0.,dot(way,vec3f(cam.eye.w,cam.right.w,cam.ship.w))),22.)*max(0.,-dot(way,n))*1100./(350.+t*t);
}
fn headlamp_clear(p:vec3f,n:vec3f)->f32{
    let at=vec3f(cam.basis_x.w,cam.basis_y.w,cam.basis_z.w);
    let to=p-at;let t=max(length(to),.01);let way=to/t;
    if(dot(way,vec3f(cam.eye.w,cam.right.w,cam.ship.w))<.7){return 0.;}
    if(distance(at,cam.eye.xyz)<1.){return 1.;}
    // Only walls are in its way, not their own head or what they carry.
    return select(1.,0.,mainHull(p+n*.02,-way,t-.1).m!=0u);
}
// Whether a ray meets the item that a click would take.
fn picked(o:vec3f,d:vec3f)->bool{
    if(cam.box_lo.w<0.){
        // One on a stack is part of the hull.
        let inv=1./select(d,vec3f(1e-7),abs(d)<vec3f(1e-7));
        return slab(o,inv,cam.box_lo.xyz,cam.box_hi.xyz).w<1e9;
    }
    // A suit, which is the last of the people.
    if(cam.box_lo.w>999.){
        // The helmet is hollow, but not for this.
        let glass=handles.people[13].visor;let to=glass.xyz-o;let far=dot(to,d);
        if(helmeted(13u)&&far>0.&&dot(to,to)-far*far<glass.w*glass.w){return true;}
        return person_at(13u,o,d,Hit(vec3f(0.),vec3f(0.),0u,1e5,0u)).t<1e5;
    }
    return thing(u32(cam.box_lo.w)-1u,o,d,Hit(vec3f(0.),vec3f(0.),0u,1e5,0u)).t<1e5;
}
// A line around the shape of it, just outside.
fn contour(o:vec3f,d:vec3f)->bool{
    let mid=(cam.box_lo.xyz+cam.box_hi.xyz)*.5;
    let to=mid-o;let far=dot(to,d);
    let wide=max(.0032,3.*cam.forward.w/cam.frame.y);
    let r=length(cam.box_hi.xyz-mid)+wide*max(far,0.)*2.;
    if(far<-r||dot(to,to)-far*far>r*r||picked(o,d)){return false;}
    for(var k=0;k<8;k++){
        let a=f32(k)*.7853982;
        if(picked(o,normalize(d+wide*(cos(a)*cam.right.xyz+sin(a)*cam.up.xyz)))){return true;}
    }
    return false;
}
fn placement(o:vec3f,d:vec3f)->bool{
    if(cam.num.z==0.){return false;}
    if(cam.box_lo.w!=0.){return contour(o,d);}
    let inv=1./select(d,vec3f(1e-7),abs(d)<vec3f(1e-7));
    let a=(cam.box_lo.xyz-o)*inv;let b=(cam.box_hi.xyz-o)*inv;
    let lo=min(a,b);let hi=max(a,b);
    let near=max(lo.x,max(lo.y,lo.z));let far=min(hi.x,min(hi.y,hi.z));
    if(near>far||far<0.){return false;}
    for(var i=0;i<2;i++){
        let t=select(near,far,i==1);
        let p=o+d*t;let w=vec3f(.0022*t);
        let edge=(abs(p-cam.box_lo.xyz)<w)|(abs(p-cam.box_hi.xyz)<w);
        if(u32(edge.x)+u32(edge.y)+u32(edge.z)>=2u){return true;}
    }
    return false;
}
// The first row of every pixel, close together, since nearly all work is on those. Then the
// second of every pixel, and behind them all the four that few pixels need.
fn next_row(i:u32)->u32{return u32(cam.frame.x)*u32(cam.frame.y)+i;}
fn seldom(i:u32)->u32{return u32(cam.frame.x)*u32(cam.frame.y)*2u+i*4u-2u;}
// A direction in one number, exact along the axes.
fn fold(n:vec3f)->u32{
    let p=n.xy/max(1e-9,abs(n.x)+abs(n.y)+abs(n.z));
    return pack2x16snorm(select(p,(1.-abs(p.yx))*select(vec2f(-1.),vec2f(1.),p>=vec2f(0.)),n.z<0.));
}
fn unfold(k:u32)->vec3f{
    let p=unpack2x16snorm(k);var n=vec3f(p,1.-abs(p.x)-abs(p.y));
    let t=max(-n.z,0.);
    n=vec3f(n.xy-select(vec2f(-t),vec2f(t),n.xy>=vec2f(0.)),n.z);
    return normalize(n);
}
// For looks that have screens of glass and draw their text again, and nothing without.
fn tube_of(h:Hit,d:vec3f)->Hit{return h;}
fn behind_pane(c:vec3f,i:u32)->vec3f{return c;}
fn note(i:u32){}
fn remarked(i:u32){}
// How far away what a pixel shows is, from the first of its rows.
fn how_far(a:vec4u)->f32{return select(bitcast<f32>(a.x),1e6,(a.z&65535u)==0u&&(a.w&(1u<<12u))==0u);}
// Whether a pixel has to go through air(). Where nothing is in the air, only windows do,
// and the visors of people.
fn is_airy(a:vec4u)->bool{return cam.glow.y>0.||(a.w&(3u<<16u))!=0u;}
// The picture, evened out over all looks since something moved. The last number tells
// surfaces apart: 0 is the sky, and below that is a text that is drawn again later.
fn keep_sample(i:u32,c:vec3f,g:f32){
    let new_=min(c,vec3f(6e4));
    if(cam.frame.z<.5){history[i]=vec2u(pack2x16float(new_.rg),pack2x16float(vec2f(new_.b,g)));return;}
    let last=history[i];let b=unpack2x16float(last.y);
    let all=mix(vec3f(unpack2x16float(last.x),b.x),new_,2./(2.+cam.frame.z));
    history[i]=vec2u(pack2x16float(all.rg),pack2x16float(vec2f(all.b,b.y)));
}
fn index(id:vec2u)->u32{return id.x+id.y*u32(cam.frame.x);}
fn put(i:u32,c:vec3f,far:f32,g:f32){
    kept[next_row(i)]=vec4u(pack2x16float(min(c.rg,vec2f(6e4))),pack2x16float(vec2f(min(c.b,6e4),0.)),bitcast<u32>(far),bitcast<u32>(g));
}
// What pixels seldom have, and only then is written and read: glass, a screen that
// shows another place, or a window in front.
fn put_more(i:u32){
    let k=seldom(i);
    kept[k+2u]=vec4u(bitcast<vec3u>(pane_p),fold(pane_n));
    kept[k+3u]=vec4u(bitcast<vec2u>(pane_q),bitcast<u32>(feed),bitcast<u32>(mark));
    kept[k+4u]=vec4u(bitcast<vec3u>(ray_o),fold(ray_d));
    kept[k+5u]=vec4u(bitcast<u32>(glazed.w),fold(glazed.xyz),pack2x16float(extra.rg),pack2x16float(vec2f(extra.b,f32(glazed_deck+8u*bent))));
}
fn get_more(i:u32){
    let k=seldom(i);
    let a=kept[k+2u];pane_p=bitcast<vec3f>(a.xyz);pane_n=unfold(a.w);
    let b=kept[k+3u];pane_q=bitcast<vec2f>(b.xy);feed=bitcast<f32>(b.z);mark=bitcast<f32>(b.w);
    let c=kept[k+4u];
    if(feed>0.){ray_o=bitcast<vec3f>(c.xyz);ray_d=unfold(c.w);}
    let e=kept[k+5u];let last=unpack2x16float(e.w);
    glazed=vec4f(unfold(e.y),bitcast<f32>(e.x));glazed_deck=u32(last.y)&7u;bent=u32(last.y)/8u;extra=vec3f(unpack2x16float(e.z),last.x);
}
var<private> uv:vec2f;
// How far from the middle of the pixel the ray is.
var<private> shake:vec2f;
// The ray of a pixel, the same in every pass.
fn aim(id:vec2u,i:u32){
    seed=hash(i+u32(cam.frame.z)*198491317u);
    shake=select(vec2f(0.),vec2f(rand(),rand())-.5,cam.frame.z>0.);
    uv=(2.*(vec2f(id)+.5+shake)-cam.frame.xy)/cam.frame.y;
    let seen=helmet(uv);
    ray_o=cam.eye.xyz;
    ray_d=normalize(cam.forward.xyz+cam.forward.w*(seen.x*cam.right.xyz-seen.y*cam.up.xyz));
}
@compute @workgroup_size(8,8)
fn see(@builtin(global_invocation_id) id:vec3u){
    if(all(id.xy<vec2u(cam.frame.xy))){see_one(id.xy);}
}
fn see_one(id:vec2u){
    let i=index(id);
    aim(id,i);
    let s=look_at(ray_o,ray_d);
    let h=s.h;
    // The picture ahead is seen along the same ray, so its brightness is all there is to it.
    let easy=bent==0u&&feed>0.&&pane==0.&&mark==0.&&glazed.w>=h.t&&distance(ray_o,cam.eye.xyz)<=.01;
    let more=!easy&&(bent>0u||feed>0.||pane>0.||mark>0.||glazed.w<h.t);
    if(pane>0.&&feed==0.&&!done){pane_p=h.p;}
    let bits=deck|(held<<3u)|(u32(pane)<<9u)|select(0u,1u<<11u,lined)|select(0u,1u<<12u,done)|select(0u,1u<<13u,more)|select(0u,1u<<14u,sliced)|select(0u,1u<<16u,at_visor(ray_o,ray_d,h.t))|select(0u,1u<<17u,glazed.w<h.t)|select(0u,u32(feed*255.+.5)<<24u,easy);
    kept[i]=vec4u(bitcast<u32>(h.t),fold(h.n),h.m|(h.own<<16u),bits);
    if(done){put(i,s.c,h.t,guide);}
    if(more){put_more(i);}
}
// For looks that cast shadows in a pass of their own.
fn take_cast(b:vec4u){}
// What was found for a pixel. On a screen with a picture of elsewhere the way there
// starts at the camera.
fn take_hit(i:u32,a:vec4u)->Hit{
    var h=Hit(vec3f(0),unfold(a.y),a.z&65535u,bitcast<f32>(a.x),a.z>>16u);
    pane=f32((a.w>>9u)&3u);held=(a.w>>3u)&63u;lined=(a.w&(1u<<11u))!=0u;sliced=(a.w&(1u<<14u))!=0u;
    feed=f32(a.w>>24u)/255.;
    if((a.w&(1u<<13u))!=0u){
        get_more(i);
        if(bent>0u){let c=kept[seldom(i)+4u];ray_o=bitcast<vec3f>(c.xyz);ray_d=unfold(c.w);}
    }
    depth=select(h.t,1e6,h.m==0u&&(a.w&(1u<<12u))==0u);pixel=clamp(h.t*.0014,.02,.4);
    deck=a.w&7u;
    var o=ray_o;var d=ray_d;
    if(deck>0u){o=over(o);d=along(d);}
    h.p=o+d*h.t;
    if(pane>0.&&feed==0.&&(a.w&(1u<<12u))==0u){let q=h.p;h.p=pane_p;pane_p=q;}
    return h;
}
@compute @workgroup_size(8,8)
fn light(@builtin(global_invocation_id) id:vec3u){
    if(all(id.xy<vec2u(cam.frame.xy))){light_one(id.xy);}
}
// On a screen, the picture of another place.
fn on_screen(c:vec3f)->vec3f{
    let grey=dot(c,vec3f(.3,.6,.1));
    return (mix(vec3f(grey),c,.8)*vec3f(.86,1.02,1.06)+vec3f(.004,.013,.016))*feed;
}
// The glass of the sensor station, where a page lies over a picture of outside.
fn scoped(m:f32)->bool{return m>=27.&&m<28.;}
// A tube with a hole in it and nothing written there: from 40 one at the desk, and from 50
// a panel. The last pass draws what is wrong with it.
fn holed(m:f32)->bool{return m>=40.&&m<100.;}
fn light_one(id:vec2u){
    let i=index(id);
    aim(id,i);seed=hash(seed);
    let a=kept[i];let b=kept[next_row(i)];
    var h=take_hit(i,a);
    let more=(a.w&(1u<<13u))!=0u;let over_=mark;
    var c=vec3f(unpack2x16float(b.x),unpack2x16float(b.y).x);
    if((a.w&(1u<<12u))==0u){
        take_cast(b);
        guide=0.;
        var d=ray_d;
        if(deck>0u){d=along(d);}
        c=render(h,d);
        if(bent>0u&&mark==0.){c+=extra;}
        bent=0u;
    }else{guide=bitcast<f32>(b.w);}
    deck=0u;
    if(feed>0.){
        c=on_screen(c);
        // Only the page over it is left.
        mark=select(0.,over_,scoped(over_)||holed(over_));
    }
    c=behind_pane(c,i);
    let still=mark>0.&&!more&&is_airy(a);
    if(more||still){put_more(i);if(still){kept[i].w=a.w|(1u<<13u);}}
    note(i);
    if(is_airy(kept[i])){put(i,c,depth,guide);}else{keep_sample(i,c,select(guide,-1.,mark>0.));}
}
@compute @workgroup_size(8,8)
fn air(@builtin(global_invocation_id) id:vec3u){
    if(all(id.xy<vec2u(cam.frame.xy))){air_one(id.xy);}
}
fn air_one(id:vec2u){
    let i=index(id);
    let a=kept[i];
    aim(id,i);seed=hash(seed+7u);
    let d=ray_d;
    let b=kept[next_row(i)];
    if((a.w&(1u<<13u))!=0u){get_more(i);}
    guide=bitcast<f32>(b.w);depth=select(how_far(a),1e6,bent>0u);
    var sample_color=vec3f(unpack2x16float(b.x),unpack2x16float(b.y).x);
    let marked=mark;
    sample_color=visors(sample_color,ray_o,ray_d);
    sample_color=hazy(sample_color,ray_o,ray_d);
    // Dust and gates are drawn as soft lines in front of whatever is behind.
    // The rim of a screen repeats the edge of its picture, so none of them go there.
    let lines=select(u32(cam.glow.x),0u,((a.w>>9u)&3u)==2u);
    for(var k=0u;k<lines;k++){
        let a=cam.sparks[2u*k];let b=cam.sparks[2u*k+1u];
        let u=b.xyz-a.xyz;let w=ray_o-a.xyz;
        let uu=dot(u,u);let ud=dot(u,ray_d);let uw=dot(u,w);let dw=dot(ray_d,w);
        let flat=uu-ud*ud;
        var s=0.;
        if(flat>1e-3*uu&&uu>0.){s=clamp((uw-ud*dw)/flat,0.,1.);}
        let q=a.xyz+u*s-ray_o;
        let t=dot(q,ray_d);
        if(t<=0.||t>depth+a.w){continue;}
        let off=q-ray_d*t;
        // Never thinner than a pixel or so.
        let wide=max(a.w,t*.0022);
        let g=exp(-dot(off,off)/(wide*wide))*abs(b.w)*min(1.,a.w*a.w/(wide*wide)+.25);
        if(b.w<-50.){
            // Not a light but a line with a hook on it.
            let there=smoothstep(1.15,.75,length(off)/wide)*step(t,depth+a.w);
            let n=dot(normalize(off+vec3f(1e-5)),cam.up.xyz)*.5+.5;
            sample_color=mix(sample_color,select(vec3f(.5,.17,.03),vec3f(.2,.2,.21),b.w<-65.)*(.45+.55*n),there);
            continue;
        }
        if(g<.004){continue;}
        guide=700.;
        sample_color+=g*select(vec3f(.35,.75,1.2),mix(vec3f(1.4,.42,.06),vec3f(1.5,1.2,.8),clamp(g*.25,0.,1.)),b.w>0.);
    }
    if(placement(cam.eye.xyz,d)){
        guide=720.;sample_color=select(vec3f(5.,.35,.05),vec3f(.2,3.4,2.2),cam.num.z==1.);
    }
    // Sight rails are fixed to the rotating carriage and recoil on discharge.
    if(cam.tool.z>0. && cam.tool.w>0.){
        sample_color+=vec3f(.32,.8,1.)*max(0.,cam.gun.z-.48)*8./(.02+dot(uv,uv)*8.);
    }
    if(cam.tool.x>0. && uv.y>0. && uv.y<.98 && abs(uv.x-uv.y*.78)<.005){
        guide=710.;sample_color=select(vec3f(5.,.2,.012),vec3f(.01,1.9,.83),cam.tool.y>0.);
    }
    if(cam.num.w>0.){
        // Television picture from a torpedo.
        let line=.86+.14*f32((id.y*448u/u32(cam.frame.y))%2u);
        let level=dot(sample_color,vec3f(.3,.6,.1))*1.6+.012+.03*rand();
        sample_color=vec3f(.78,1.,.84)*level*line*(1.-.22*dot(uv,uv)*.4);
        guide=690.;
    }
    // Behind a flame.
    if(guide>=690.&&guide<=720.){mark=0.;}
    let gleam=window_glare(d);
    sample_color+=gleam;
    // Screens behind it are drawn again later, without this.
    if(mark>0.&&mark<100.){extra+=gleam;}
    if(mark!=marked||(mark>0.&&mark<100.)){remarked(i);}
    keep_sample(i,sample_color,select(guide,-1.,mark>0.));
}
