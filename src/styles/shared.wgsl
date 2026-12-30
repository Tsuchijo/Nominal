// What all three shaders of the cassette look agree on: its colors, and the shape of the
// tubes. src/crt.rs has the same shape.
const PAGE_GAIN=1.9;
const LABEL_INK=array<vec3f,2>(vec3f(1.6,.75,.1),vec3f(.05,.02,.004));
const LABEL_ON=array<vec3f,2>(vec3f(.03,.012,.0),vec3f(1.4,.66,.08));
const LABEL_BAD=array<vec3f,2>(vec3f(1.7,.2,.05),vec3f(.08,.01,.004));
const RIM=vec3f(.004,.004,.0035);
const LETTER=48u;
fn aces(x:vec3f)->vec3f{return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),vec3f(0),vec3f(1));}
fn encode(c:vec3f)->vec3f{return select(c*12.92,1.055*pow(max(c,vec3f(0)),vec3f(1./2.4))-.055,c>vec3f(.0031308));}
// From light to the color of a pixel of the picture.
fn grade(p:vec2u,x:vec3f)->vec3f{
    let q=(vec2f(p)+.5)/cam.frame.xy*2.-1.;
    let n=f32(p.x)*.731+f32(p.y)*1.417+f32((p.x*p.y)%97u);
    let grain=fract(sin(n*12.9898)*43758.547)-.5;
    // The same everywhere, so that nothing changes on the way through a hatch.
    var c=encode(aces(x*1.55));
    c=mix(c,c*c*(3.-2.*c),.25);
    c+=vec3f(.012,.012,.016)*(1.-c);
    return clamp(c*(1.-.2*dot(q,q))+grain*.035,vec3f(0),vec3f(1));
}
// Columns and rows of a panel, from one number.
fn pane_size(w:f32)->vec2f{return vec2f(32.-floor(w/100.),w%100.);}
fn depth_of(size:vec2f)->f32{return min(size.x*.035,1.6);}
// Where a line of sight meets the glass, -1 to 1 each way, that crosses the flat front
// at `at`. Then the part of the picture there.
fn bulge(at:vec2f,lean:vec2f,size:vec2f)->vec2f{
    let half_=size*.5;
    var q=(at-half_)/half_;
    for(var k=0;k<3;k++){q=(at+lean*depth_of(size)*.5*dot(q,q)-half_)/half_;}
    return q;
}
fn bow(q:vec2f)->vec2f{return q*(1.+.05*q.yx*q.yx);}
// Brighter in the middle, and in the shadow of the bezel at the rim.
fn shadowed(q:vec2f)->f32{
    return (1.12-.21*dot(q,q))*(1.-.75*smoothstep(.93,1.,max(abs(q.x),abs(q.y))));
}
fn glowing(c:vec3f)->vec3f{return c*c*(.3+.7*c)*PAGE_GAIN;}
// Names of screens: the place in the picture of a letter, and its colors.
fn shape_at(q:vec2f)->vec2f{
    return clamp(((q-.5)*vec2f(.74,1.)+.5)*f32(LETTER),vec2f(0),vec2f(f32(LETTER)-1.));
}
fn named(ink:f32,style:u32)->vec3f{
    let fore=select(select(LABEL_INK[0],LABEL_ON[0],style==3u),LABEL_BAD[0],style==5u);
    let back=select(select(LABEL_INK[1],LABEL_ON[1],style==3u),LABEL_BAD[1],style==5u);
    return mix(back,fore,ink);
}
