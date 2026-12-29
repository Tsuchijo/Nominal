// Letters and switches, for both trace.wgsl and display.wgsl. Whoever uses this has
// the text of hud.rs, and the font after it, in `ui`.
// Switches on the walls near the eye, far smaller than cells. Rows of each: the middle
// of its back and kind, right and how far it is thrown, up and lamp, half its size and
// the length of its label, that text, and the words at both ends of its throw.
struct Handle{at:vec4f,right:vec4f,up:vec4f,size:vec4f,label:vec4u,words:vec4u}
// Then people: a ball around all of them; the number of pieces, clothes, whether there
// is a visor, and voxels to a cell; the visor; and the way it faces, and their mood. Three rows for each
// piece: its middle and model, turn, and size in voxels.
struct Person{ball:vec4f,info:vec4f,visor:vec4f,ahead:vec4f,parts:array<vec4f,45>}
struct Handles{info:vec4f,list:array<Handle,48>,people:array<Person,9>}
// How much of a letter covers a place in its cell, both ways from 0 to 1. The font is
// distances to the outlines, after all of the text. `soft` is a pixel, in cells.
const FONT=290296u;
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
// The words on the front of a switch at p, from the middle of its plate. `soft` is a
// pixel, in cells of the ship.
fn inked(p:vec2f,w:Handle,soft:f32)->f32{
    let half=w.size.xy;
    let on=letters(w.words,0u);let away=letters(w.words,8u);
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
