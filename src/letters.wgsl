// Letters and switches, for both trace.wgsl and display.wgsl. Whoever uses this has
// the text of hud.rs, and the font after it, in `ui`.
// Switches on the walls near the eye, far smaller than cells. Rows of each: the middle
// of its back and kind, right and how far it is thrown, up and lamp, half its size and
// the length of its label, that text, and the words at both ends of its throw.
struct Handle{at:vec4f,right:vec4f,up:vec4f,size:vec4f,label:vec4u,words:vec4u}
// Then people: a ball around all of them; the number of pieces, clothes, whether there
// is a visor, and voxels to a cell; the visor; and the way it faces, and their mood; where the eyes are and the length of
// their name; that; and where they look from the middle of their eyes, right and up,
// how hard, and whether it is an empty suit. Clothes have 16 times the
// fur and 512 times the eyes added. Three rows for each piece:
// its middle and model, turn, and size in voxels.
struct Person{ball:vec4f,info:vec4f,visor:vec4f,ahead:vec4f,eyes:vec4f,name:vec4u,gaze:vec4f,parts:array<vec4f,45>}
struct Handles{info:vec4f,list:array<Handle,48>,people:array<Person,14>}
// The state of a screen, from the fraction in one of its numbers: how bad it is, from 0 to
// 1 where it is dead, and where the glass broke, from 0 to 1 each way. See src/crt.rs.
fn harm_of(w:f32)->vec3f{
    let k=u32(fract(w)*262144.+.5);
    return vec3f(f32(k>>12u),f32((k>>6u)&63u),f32(k&63u))/63.;
}
fn dead(w:f32)->bool{return harm_of(w).x>.995;}
fn roll(n:f32)->f32{return fract(sin(n*12.9898+4.1)*43758.547);}
// Where a tube that is broken takes its picture from, in cells: torn sideways in rows near
// the break, and drawn toward it. Now and then all of it slips. Time 0 holds still.
fn askew(at:vec2f,size:vec2f,harm:vec3f,time:f32)->vec2f{
    if(harm.x<=0.){return at;}
    let hole=harm.yz*size;let to=hole-at;
    let near=exp(-abs(to.y)/(size.y*(.05+.35*harm.x)));
    let row=floor(at.y*2.);let beat=floor(time*11.);
    let tear=(roll(row*1.7+beat*7.)-.5)*step(roll(row+beat*3.),.25+.6*harm.x);
    var p=at+to*exp(-length(to)/(1.+5.*harm.x))*.35*harm.x;
    p.x+=tear*near*harm.x*7.+(roll(row*5.3)-.5)*near*harm.x*2.;
    let slip=roll(floor(time*1.7));
    if(time>0.&&slip<harm.x*.3){p.x+=sin(at.y*.7+time*23.)*harm.x*1.6;}
    if(time>0.&&slip<harm.x*.1){p.y+=fract(time*1.7)*size.y;}
    return p-size*floor(p/size);
}
// How much of a letter covers a place in its cell, both ways from 0 to 1. The font is
// distances to the outlines, after all of the text. `soft` is a pixel, in cells.
const FONT=16888u;
fn letter(c:u32,p:vec2f,soft:f32)->f32{
    let q=clamp(p*32.-.5,vec2f(0),vec2f(30.999));
    let i=vec2u(q);let f=fract(q);
    var d=vec4f(0);
    for(var n=0u;n<4u;n++){
        let k=(c&127u)*1024u+(i.y+n/2u)*32u+i.x+n%2u;
        d[n]=f32((ui[FONT+k/4u]>>(8u*(k%4u)))&255u);
    }
    let far=mix(mix(d.x,d.y,f.x),mix(d.z,d.w,f.x),f.y)/255.-.5;
    return clamp(far*.25/max(soft,.01)+.5,0.,1.);
}
// How much ink of a line of n letters around its middle is at p, one unit each.
fn engraved(p:vec2f,text:vec4u,first:u32,n:f32,soft:f32)->f32{
    let x=p.x+.5*n;let y=.5-p.y;
    if(x<0.||x>=n||y<0.||y>=1.){return 0.;}
    let k=first+u32(x);
    let c=(text[k/4u]>>(8u*(k%4u)))&127u;
    return select(0.,letter(c,fract(vec2f(x,y)),soft),c>0u);
}
fn letters(text:vec4u,first:u32)->f32{
    var n=0.;
    for(var k=first;k<first+8u;k++){if(((text[k/4u]>>(8u*(k%4u)))&127u)>0u){n+=1.;}}
    return n;
}
// Where the handle of a toggle on a board stands, up from the middle of its plate.
fn bat_at(half:vec2f)->f32{return select(0.,-.38*half.y,half.y>.8);}
// A padlock around p: shut and solid, or an outline with its shackle up and open.
fn padlock(p:vec2f,shut:bool,soft:f32)->f32{
    let b=abs(p-vec2f(0.,-.3))-vec2f(.52,.4);
    var d=max(b.x,b.y);
    if(!shut){d=max(d,-d-.15);}
    let q=p-vec2f(0.,select(.42,.26,shut));
    var bow=abs(length(q)-.32)-.08;
    if(q.y<0.){
        bow=max(abs(abs(q.x)-.32)-.08,-.4-q.y);
        // One leg ends in the air.
        if(!shut&&q.x>0.){bow=1.;}
    }
    return clamp(.5-min(d,bow)/max(soft,.004),0.,1.);
}
// How far the cap of a key stands out.
fn key_top(w:Handle)->f32{return mix(.95,.5,w.right.w);}
// The words on the front of a switch at p, from the middle of its plate. `soft` is a
// pixel, in cells of the ship.
fn inked(p:vec2f,w:Handle,soft:f32)->f32{
    let half=w.size.xy;
    if(w.at.w>5.5){
        // A key.
        let l=min(.72*half.y,(2.*half.x-.4)/w.size.z);
        var ink=engraved((p-vec2f(0.,-.14*half.y))/vec2f(l,l*1.15),w.label,0u,w.size.z,soft/l);
        // What does the same on the keyboard, in a frame in the upper left corner.
        if(letters(w.words,0u)>0.){
            let q=p-vec2f(.55-half.x,half.y-.46);
            let b=max(abs(q.x),abs(q.y));
            ink=max(ink,clamp(.5-(abs(b-.33)-.03)/max(soft,.004),0.,1.));
            ink=max(ink,engraved(q/.56,w.words,0u,1.,soft/.56));
        }
        return ink;
    }
    if(w.at.w>3.5){
        // The tag of a shelf: a padlock, and what is behind it.
        if(w.up.w<.5){return 0.;}
        let a=min(.78,(2.*half.x-2.2)/max(w.size.z,1.));
        return max(engraved((p-vec2f(.75,0.))/vec2f(a,1.3),w.label,0u,w.size.z,soft/a),
            padlock(p-vec2f(1.05-half.x,0.),w.up.w<1.5,soft));
    }
    let on=letters(w.words,0u);let away=letters(w.words,8u);
    if(w.size.w>1.5){
        // Nothing there yet.
        let l=min(.5,half.y*.6);
        return engraved(p/vec2f(l,l*1.2),w.label,0u,w.size.z,soft/l);
    }
    if(w.size.w>.5){
        // On a board of its own.
        let q=p-vec2f(.35,bat_at(half));
        let s=min(.6,half.y*.62);
        var ink=max(engraved((q-vec2f(-1.55,0.))/vec2f(s*.8,s),w.words,8u,away,soft/s),
            engraved((q-vec2f(1.6,0.))/vec2f(s*.8,s),w.words,0u,on,soft/s));
        if(half.y>.8){
            // Its name, as large as there is space for.
            let l=min(min(.62,half.y*.62),(2.*half.x-.4)/w.size.z);
            ink=max(ink,engraved((p-vec2f(0.,half.y-.12-.5*l))/vec2f(l,l*1.2),w.label,0u,w.size.z,soft/l));
        }
        return ink;
    }
    if(w.at.w<.5){
        // A row of the panel: lamp, OFF, the slot and ON.
        let s=min(.62,1.5*half.y);
        return max(engraved((p-vec2f(-1.8,0.))/s,w.words,8u,away,soft/s),engraved((p-vec2f(2.55,0.))/s,w.words,0u,on,soft/s));
    }
    // Upright: the label, one word, the slot, and the other word.
    let s=min(.62,(2.*half.x-.5)/w.size.z);
    let u=min(.6,(2.*half.x-.5)/max(on,away));
    return max(engraved((p-vec2f(0.,half.y-.62))/s,w.label,0u,w.size.z,soft/s),
        max(engraved((p-vec2f(0.,half.y-1.5))/u,w.words,0u,on,soft/u),engraved((p-vec2f(0.,.55-half.y))/u,w.words,8u,away,soft/u)));
}

// Badges and name tags are plates on the chest. Places on them are from their middle, to
// the right and up for whoever reads them, and out.
fn spun(q:vec4f,v:vec3f)->vec3f{return v+2.*cross(q.xyz,cross(q.xyz,v)+q.w*v);}
// Whether somebody is one of the crew, 0, a raider, 2, or staff, 3, by their clothes.
fn sort_of(cloth:u32)->u32{return select(0u,cloth-6u,cloth>=8u);}
const TAG=vec2f(1.06,.42);
// Its middle from the eyes, with the front as Z. That is just in front of the clothes.
fn plate(tag:bool,suited:bool,grain:f32)->vec3f{
    if(suited){return vec3f(select(-2.55,2.35,tag),-6.9,select(2.14,2.26,grain>2.5));}
    let out=select(select(1.66,2.14,grain<1.5),1.86,grain>2.5);
    return vec3f(select(-1.8,1.8,tag),-7.1,out);
}
// From the axes of a chest to those of a plate, for a place and a way.
fn onto(p:vec3f,at:vec3f)->vec3f{return vec3f(at.x-p.x,p.y-at.y,-p.z-at.z);}
fn along_plate(d:vec3f)->vec3f{return vec3f(-d.x,d.y,-d.z);}
// How far a place is outside of a badge: a disc for the crew, a jagged piece of metal for
// raiders, and a shield for station staff.
fn crest(p:vec2f,who:u32)->f32{
    if(who<2u){return length(p)-.82;}
    let a=abs(p.x);
    if(who==2u){return max(max(a*.86+p.y*.5-.5,-p.y-.72+.12*abs(fract(p.x*2.6)-.5)),p.y-.8);}
    let low=.74*sqrt(max(0.,1.-max(0.,-p.y)*max(0.,-p.y)/.86));
    return max(a-low,p.y-.78+.16*a*(1.4-a));
}
fn star(p0:vec2f,r:f32)->f32{
    // Five points: fold everything onto one half of one of them.
    let turn_=6.2831853/5.;
    var a=atan2(p0.x,p0.y);
    a=abs(a-turn_*round(a/turn_));
    let q=length(p0)*vec2f(sin(a),cos(a));
    let inner=r*.42*vec2f(sin(.5*turn_),cos(.5*turn_));
    let side=normalize(vec2f(r-inner.y,inner.x));
    return dot(q-vec2f(0.,r),side);
}
// What is on it, in one color.
fn emblem(p:vec2f,who:u32)->f32{
    if(who<2u){
        // A planet with a ring, and a star, in a border.
        let border=abs(length(p)-.7)-.045;
        let q=vec2f(.9*p.x+.436*p.y,.9*p.y-.436*p.x);
        let oval=length(q*vec2f(1.,3.4));
        let ring=(abs(oval-.56)-.07)*.45;
        let globe=length(p)-.3;
        let behind=(abs(oval-.56)-.17)*.45;
        let ball=select(max(globe,-behind),globe,q.y>0.);
        let hidden=select(ring,max(ring,-globe),q.y>0.);
        return min(min(border,min(ball,hidden)),star(p-vec2f(-.3,.42),.15));
    }
    if(who==2u){
        // Claw marks.
        let q=vec2f(p.x+.3*p.y,p.y-.12);
        var d=9.;
        for(var k=-1;k<2;k++){
            let y=q.y+.1*f32(k*k);
            d=min(d,abs(q.x-.27*f32(k))-.085*(1.-y*y/.24));
        }
        return d;
    }
    return min(abs(crest(p,3u)+.12)-.028,star(p-vec2f(0.,-.02),.44));
}
// How much ink there is at p. `soft` is a pixel, in cells.
fn printed(p:vec2f,tag:bool,who:u32,name:vec4u,n:f32,soft:f32)->f32{
    if(!tag){return clamp(.5-emblem(p,who)/max(soft,.004),0.,1.);}
    let w=min(.3,1.9/max(n,1.));let h=min(.56,2.3*w);
    return engraved((p+vec2f(0.,.09))/vec2f(w,h),name,0u,n,soft/h);
}
