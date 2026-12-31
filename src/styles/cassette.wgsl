// CASSETTE. A hauler that has been out for thirty years: padded walls, plain white
// lamps, warm sunlight, grime, and large flat panels with pipes across them.
const HANDLE_INK=vec3f(.95,.6,.16);
const HANDLE_GRIP=vec3f(.95,.36,.03);
const HANDLE_PLATE=vec3f(.1,.098,.09);
// One exposure serves indoors and out, so the sun and the sky are weighed against
// the cabin lamps.
const SUN=vec3f(1.8,1.36,.86);
const SKYLIGHT=vec3f(.28,.25,.21);
const LAMP=vec3f(1.16,1.13,1.07);
// Stations are done in sage, cream and mustard, under warmer lamps.
const STATION_LAMP=vec3f(1.2,1.14,.95);
var<private> civil:bool=false;
fn either(ship:vec3f,station:vec3f)->vec3f{return select(ship,station,civil);}
const FILL=vec3f(.017,.02,.025);
const BOUNCE=.55;
const SOFT=.012;
fn sheen(d:vec3f)->vec3f{return SKYLIGHT*mix(vec3f(.016,.016,.016),vec3f(.34,.33,.31),smoothstep(-.2,1.,d.y));}
// Bounced light where there is no time to follow it.
fn usual(h:Hit,n:vec3f,gap:f32)->vec3f{
    let inside=zone(h.p+n).y;
    return mix(SUN*.026,vec3f(.35,.32,.28),inside)*(.4+.6*gap);
}
fn dirt(p:vec3f)->f32{return smoothstep(.35,.75,fbm(p*.09));}
// Paint with grime on it, and bare metal where edges are worn. No rust.
fn metal(p:vec3f,n:vec3f,base:vec3f,wear:f32)->Surf{
    let g=dirt(p);
    // The finest grain would only flicker from afar.
    let fine=mix(noise3(p*1.7),.5,far_off);
    let e=rim_at(p,n,.45)*smoothstep(.4,.65,noise3(p*.6)+.2*wear)*(1.-far_off)*(1.-stair);
    var a=base*(.78+.26*fine)*mix(1.,.6,g);
    a=mix(a,vec3f(.5,.49,.47),e*.6);
    return Surf(a,mix(.62,.4,e),mix(.0,.8,e),vec3f(0),n);
}
// What moves is looked at in its own axes, and faces the way it is turned.
fn surf(h:Hit)->Surf{
    let at=home(h);
    adrift=h.own>0u;civil=!adrift&&fit().x>1.5;
    var s=texture_of(h,at);
    if(h.own>0u){s.n=axes(h.own)*s.n;}
    return s;
}
fn texture_of(h:Hit,at:Hit)->Surf{
    let p=at.p;let n=at.n;let uv=flatten2(p,n);
    let light=zone(h.p+h.n).y;
    switch h.m{
        case 90u:{
            // Quilted: each pad bulges, and is stitched along its edge.
            let q=fract((uv+4.-32.)/9.)*9.-4.5;
            let bend=q/4.5;let k=bend*bend*bend*bend*bend;
            let nn=normalize(n+(sideways(n)*k.x+upward(n)*k.y)*.9);
            let tuft=smoothstep(.75,.35,length(q));
            var a=either(vec3f(.6,.575,.52),vec3f(.27,.38,.27))*(.88+.2*noise3(p*2.3));
            a*=mix(1.,.62,dirt(p+9.))*(1.-.75*tuft);
            let low=tile_at(p).y;
            a*=mix(.5,1.,smoothstep(-24.,-6.,low));
            return Surf(a,.6,0.,vec3f(0),nn);
        }
        case 91u:{return metal(p,n,either(vec3f(.2,.2,.197),vec3f(.66,.6,.44)),.8);}
        case 92u:{
            // Open grating over the dark, with a worn yellow edge.
            let t=tile_at(p);
            let g=abs(fract(uv/vec2f(2.,4.))-.5);
            let hole=step(g.x,.3)*step(g.y,.36);
            let edge=step(26.5,max(abs(t.x),abs(t.z)));
            let stripe=step(.5,fract((uv.x+uv.y)/7.));
            var s=metal(p,n,mix(either(vec3f(.2,.2,.198),vec3f(.34,.31,.25)),mix(vec3f(.03),either(vec3f(.7,.38,.03),vec3f(.72,.46,.05)),stripe),edge),.7);
            s.a*=mix(1.,.1,hole*(1.-edge));
            return s;
        }
        case 93u:{
            let g=fract(uv/12.);let line=step(min(min(g.x,1.-g.x),min(g.y,1.-g.y)),.04);
            return metal(p,n,either(vec3f(.36,.355,.34),vec3f(.56,.54,.44))*(1.-.6*line),.6);
        }
        case 94u,97u:{
            // Steel plates, laid over one another in rows like shingles. The grid is
            // that of the ship, so it runs on from one module to the next.
            let show=1.-far_off;
            let row=floor(uv.y/13.);
            let q=vec2f(uv.x+fract(row*.382)*34.,uv.y);
            let c=vec2f(floor(q.x/34.),row);
            let face=i32(dot(n,vec3f(1,2,3)));
            let k=h3(vec3i(vec2i(c),face));
            let f=vec2f(q.x-c.x*34.,q.y-row*13.);
            var base=either(vec3f(.35,.346,.328),vec3f(.36,.43,.34))*(.72+.5*k);
            // Its own edge catches the light, and that of the next one shades it.
            let line=mix(.35,.8,far_off);
            let lip=max(1.-smoothstep(line*.5,line,f.y),1.-smoothstep(line*.5,line,f.x));
            let shade_=max(smoothstep(10.6,13.,f.y),smoothstep(31.8,34.,f.x));
            base*=(1.+.35*lip)*(1.-.68*shade_*shade_);
            // Another layer: here and there a larger plate over several of these.
            let big=vec2f(uv.x+7.,uv.y+5.)/vec2f(51.,26.);let bc=floor(big);
            let bf=(big-bc)*vec2f(51.,26.);let bk=h3(vec3i(vec2i(bc),face+9));
            let bm=min(bf,vec2f(51.,26.)-bf);let be=min(bm.x,bm.y);
            if(bk<.34){
                base*=mix(1.,.86+.9*bk,step(1.,be));
                base*=1.-.6*(1.-smoothstep(0.,1.,abs(be-.6)));
            }
            // Rivets along the laps.
            let r1=length(vec2f((fract(f.x/4.25)-.5)*4.25,f.y-1.3));
            base*=1.-.5*smoothstep(.42,.25,r1)*show;
            if(h.m==97u){base*=.72;}
            // No two lie quite level.
            let lean=(vec2f(h3(vec3i(vec2i(c),face+3)),h3(vec3i(vec2i(c),face+5)))-.5)*.2;
            var s=metal(p,normalize(n+sideways(n)*lean.x+upward(n)*(lean.y+.03)),base,.5);
            s.a*=1.-.3*smoothstep(.52,.85,noise3(vec3f(uv.x*.35,uv.y*.05,k*2.)));
            return s;
        }
        case 95u:{return metal(p,n,either(vec3f(.27,.27,.26),vec3f(.5,.47,.36)),.8);}
        case 96u:{return metal(p,n,either(vec3f(.62,.36,.05),vec3f(.75,.47,.05)),.6);}
        case 88u:{return metal(p,n,either(vec3f(.2,.2,.195),vec3f(.45,.43,.34)),1.);}
        case 89u:{
            // White, with the coolant lines showing.
            let l=abs(fract(uv.y/3.)-.5);
            var s=metal(p,n,vec3f(.74,.74,.73)*(1.-.35*(1.-far_off)*step(.4,l)),.2);
            s.r=.4;return s;
        }
        case 99u:{
            // Quilted cloth, grey-green, sewn in long pads.
            let q=(fract(uv/vec2f(16.,8.))-.5)*2.;let k=q*q*q*q*q;
            let nn=normalize(n+(sideways(n)*k.x+upward(n)*k.y)*.7*(1.-.6*far_off)+(vec3f(noise3(p*.5),noise3(p*.5+9.),noise3(p*.5+17.))-.5)*.35);
            let seam=smoothstep(.9,1.,max(abs(q.x),abs(q.y)));
            return Surf(either(vec3f(.165,.175,.145),vec3f(.4,.3,.12))*(.85+.25*noise3(p*1.1))*mix(1.,.65,dirt(p))*(1.-.4*seam),.7,0.,vec3f(0),nn);
        }
        case 98u:{return Surf(vec3f(.05,.05,.049),.9,0.,vec3f(0),n);}
        case 1u:{return metal(p,n,either(vec3f(.44,.435,.41),vec3f(.58,.55,.43)),.6);}
        case 2u:{return metal(p,n,either(vec3f(.23,.23,.222),vec3f(.24,.29,.23)),.7);}
        case 3u:{return metal(p,n,either(vec3f(.085,.08,.07),vec3f(.07,.09,.07)),.5);}
        case 4u:{return metal(p,n,vec3f(.028,.026,.024),.3);}
        case 5u,19u,20u,21u:{let c=either(vec3f(.86,.3,.025),vec3f(.75,.45,.03));var s=metal(p,n,c,.3);s.a=mix(s.a,c,.4*(1.-s.m));return s;}
        case 6u:{return Surf(vec3f(.12),.6,0.,vec3f(4.9,4.75,4.45)*light,n);}
        case 7u:{return Surf(vec3f(.2,.05,.02),.5,0.,vec3f(1.5,.34,.04)*light,n);}
        case 9u,13u:{return Surf(vec3f(.74,.42,.13)*(.85+.2*noise3(p*2.)),.4,.35,emission(h),n);}
        case 11u:{
            // Unused docking ports are only painted. They light up in the yard.
            if(light==0.&&cam.cfg.y<=1.&&fit().x>0.){return metal(p,n,vec3f(.3,.24,.12),.7);}
            return Surf(vec3f(.5,.27,.03),.6,0.,vec3f(1.5,.62,.06),n);}
        case 30u:{return metal(p,n,vec3f(.42,.415,.4),.7);}
        case 31u:{return metal(p,n,vec3f(.5,.3,.05),.6);}
        default:{}
    }
    var a=albedo0(h);
    if(h.m>=32u&&h.m<88u||h.m>=100u&&h.m<231u){a=mix(vec3f(dot(a,vec3f(.3,.6,.1))),a,.75)*vec3f(.86,.84,.8)*(.7+.5*noise3(p*1.5));}
    return Surf(a,.6,0.,emission(h),n);
}
fn compose(h:Hit,s:Surf,l:Light,fill:vec3f,gap:f32,mirror:vec3f)->vec3f{
    return s.a*(1.-s.m*.7)*(l.sun+l.lamp*(.35+.65*gap)+fill)+l.shine+mirror*gap+s.e;
}
fn mist(c:vec3f,t:f32,d:vec3f,inside:f32)->vec3f{
    if(inside==0.){return c;}
    return mix(c,vec3f(.1,.1,.098),1.-exp(-min(t,600.)*.0007));
}
fn sky(local:vec3f)->vec3f{return SKYLIGHT*far_sky(local);}
fn far_sky(local:vec3f)->vec3f{
    let d=world(local);let sun=world(cam.sun.xyz);
    let s=stars(d,190.,.12,.1);
    var col=vec3f(1.,.86,.66)*s.x*(.15+1.5*pow(s.y,6.));
    // Brown dust across it.
    let band=exp(-pow(dot(d,normalize(vec3f(.25,.9,.32)))*2.2+.25*(fbm(d*3.)-.5),2.)*3.);
    let cloud=fbm(d*4.+11.);
    col=col*(1.-.6*band*cloud)+vec3f(.10,.036,.012)*band*pow(cloud,1.6)*1.9+vec3f(.004,.014,.014)*fbm(d*2.+30.);
    let disk=max(dot(d,sun),0.);
    col+=vec3f(1.,.8,.5)*(select(0.,90.,disk>.99998)+.5*pow(disk,1800.)+.05*pow(disk,40.));
    // A rusty giant with a ring.
    let g=planet(d,vec3f(6400,-5000,-16600),6330.);
    let axis=normalize(vec3f(.34,.9,-.22));
    if(g.w<1.){
        let n=g.xyz;let lat=dot(n,axis)+.02*fbm(n*9.);
        let b=.5+.3*sin(26.*lat)+.2*sin(71.*lat+3.*fbm(n*6.));
        col=mix(vec3f(.12,.035,.012),vec3f(.62,.33,.14),b)*(.02+1.9*max(dot(n,sun),0.));
        col+=vec3f(.5,.2,.06)*pow(g.w,14.)*max(dot(n,sun)+.2,0.)*.5;
    }
    let o=cam.ship.xyz;let to=vec3f(6400,-5000,-16600)-o;
    let t=dot(to,axis)/dot(d,axis);
    let r=length(d*t-to)/6330.;
    if(t>0.&&r>1.25&&r<2.1&&(g.w>1.||t<dot(to,d))){
        let bands=.35+.65*noise3(vec3f(r*34.,1.,2.))*noise3(vec3f(r*9.,5.,2.));
        col=mix(col,vec3f(.75,.52,.32)*1.1,bands*.75*smoothstep(1.25,1.32,r)*smoothstep(2.1,1.95,r));
    }
    return col;
}
