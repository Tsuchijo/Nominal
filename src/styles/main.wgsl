// The main look. A hauler that has been out for thirty years: padded walls, plain white
// lamps, warm sunlight, grime, and large flat panels with pipes across them.
const HANDLE_INK=vec3f(.95,.6,.16);
const HANDLE_GRIP=vec3f(.95,.36,.03);
const HANDLE_PLATE=vec3f(.1,.098,.09);
// One exposure serves indoors and out, so the sun and the sky are weighed against
// the cabin lamps.
const SUN=vec3f(1.8,1.36,.86);
const SKYLIGHT=vec3f(.28,.25,.21);
const LAMP=vec3f(1.16,1.13,1.07);
// The style of what is being looked at. styles.toml has them all, and styles.rs puts
// names such as WALL and RUST in front of this, for the rows of a style.
@group(0) @binding(16) var<storage,read> styles_:array<vec4f>;
var<private> style:u32=0u;
fn tint(k:u32)->vec3f{return styles_[style*STYLE_ROWS+k].rgb;}
fn wear_of()->vec4f{return styles_[style*STYLE_ROWS+WEAR];}
fn style_here()->u32{return u32(select(cam.fleet.z,fit().w,deck>0u));}
const FILL=vec3f(.017,.02,.025);
// On the outside of ships, so that their dark side can still be seen.
const STARLIGHT=vec3f(.075,.072,.07);
const BOUNCE=.55;
const SOFT=.012;
fn sheen(d:vec3f)->vec3f{return SKYLIGHT*mix(vec3f(.016,.016,.016),vec3f(.34,.33,.31),smoothstep(-.2,1.,d.y));}
// Bounced light where there is no time to follow it.
fn usual(h:Hit,n:vec3f,gap:f32)->vec3f{
    let inside=indoor(h.p+n);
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
// Plates of ships that were mended often have the color of what they were before.
fn plate_tint(k:f32,p:vec3f)->vec3f{
    let share=wear_of().y;
    if(share==0.){return tint(SKIN);}
    let q=fract(k*7.31);
    // A plate here and there, and now and then all of a module.
    if(q<share*.3){return tint(PATCH1+min(3u,u32(q/share*13.3)));}
    let whole=h3(vec3i(floor(p/64.))+vec3i(31,7,3));
    if(whole<share){return tint(PATCH1+min(3u,u32(whole/share*4.)));}
    return tint(SKIN);
}
// Metal and paint, and not lights, screens or people.
fn ages(m:u32)->bool{return m<6u||m==9u||m==19u||(m>=30u&&m<32u)||(m>=88u&&m<100u);}
// One of the pieces of graffiti.rs, at a place in it from 0 to 1.
fn sprayed(k:u32,at:vec2f)->vec4f{
    let size=vec2f(192.,80.);
    let q=clamp(at*size-.5,vec2f(0.),size-1.001);let i=vec2u(q);let f=fract(q);
    var sum=vec4f(0.);
    for(var j=0u;j<4u;j++){
        let o=vec2u(j&1u,j>>1u);let w=mix(1.-f,f,vec2f(o));
        let c=unpack4x8unorm(spray[k*15360u+(i.y+o.y)*192u+i.x+o.x]);
        sum+=vec4f(c.rgb*c.rgb*c.a,c.a)*w.x*w.y;
    }
    return vec4f(sum.rgb/max(sum.a,.001),sum.a);
}
@group(0) @binding(17) var<storage,read> spray:array<u32>;
// What was sprayed on a wall. Big pieces first, and tags wherever there was space.
fn graffiti(p:vec3f,n:vec3f,share:f32)->vec4f{
    let uv=vec2f(dot(p,sideways(n))*sign(dot(n,vec3f(-1.,1.,1.))),-dot(p,upward(n)));
    let face=i32(dot(n,vec3f(1,2,3)))+i32(floor(dot(p,abs(n))/40.))*7;
    var out=vec4f(0.);
    for(var j=0;j<2;j++){
        let small=j==1;
        let grid=select(vec2f(176.,96.),vec2f(82.,47.),small);
        let c=vec2i(floor(uv/grid));
        let id=vec3i(c,face+20*j);
        let r=vec4f(h3(id),h3(id+vec3i(17,3,5)),h3(id+vec3i(5,29,1)),h3(id+vec3i(9,2,41)));
        if(r.x>share*select(.85,.6,small)){continue;}
        let size=select(vec2f(160.,66.),vec2f(62.,26.),small)*(.8+.35*r.y);
        let a=(r.z-.5)*.34;
        let mid=(vec2f(c)+.5+(vec2f(r.w,fract(r.w*7.))-.5)*.22)*grid;
        var q=uv-mid;q=vec2f(q.x*cos(a)-q.y*sin(a),q.x*sin(a)+q.y*cos(a))/size+.5;
        if(any(q<vec2f(0.))||any(q>vec2f(1.))){continue;}
        let s=sprayed(select(0u,8u,small)+u32(fract(r.y*13.)*7.99),q);
        out=vec4f(mix(out.rgb,s.rgb,s.a),max(out.a,s.a));
    }
    return out;
}
fn aged(s0:Surf,at:Hit,w:vec4f)->Surf{
    var s=s0;let p=at.p;let n=at.n;let uv=flatten2(p,n);
    let outside=at.m==94u||at.m==97u;
    // Boxes and pipes came from other ships as well.
    if(!outside&&(at.m==95u||at.m==89u||at.m==88u||at.m==1u)){
        let k=h3(vec3i(floor(p/11.)));
        if(k<w.y*.3){s.a=mix(s.a,tint(PATCH1+u32(k/(w.y*.3)*3.99))*(.7+.4*noise3(p*1.3)),.8);}
    }
    var rusty=0.;
    if(w.x>0.){
        // It starts in patches and at the edges of plates, and runs down from there.
        let patch_=noise3(p*.055+3.)*.62+noise3(p*.21)*.26+noise3(p*.8)*.12;
        let runs=noise3(vec3f(uv.x*.55,uv.y*.045,dot(n,vec3f(1.,2.,3.))));
        let k=smoothstep(1.02-w.x*.6,1.17-w.x*.6,patch_+.3*runs);rusty=k;
        let deep=noise3(p*.33+11.)*.7+noise3(p*1.9)*.3;
        let c=tint(RUST)*mix(vec3f(.3,.27,.3),vec3f(1.25,1.12,1.),smoothstep(.25,.75,deep));
        s.a=mix(s.a,c,k*.92);s.r=mix(s.r,.93,k);s.m*=1.-k;
        // Flakes that stand off a little.
        s.n=normalize(s.n+(vec3f(noise3(p*1.1),noise3(p*1.1+9.),noise3(p*1.1+21.))-.5)*.5*k*(1.-far_off));
    }
    if(w.z>0.&&(outside||at.m==90u||at.m==95u||at.m==89u||at.m==99u||at.m==1u)){
        let g=graffiti(p,n,w.z*select(.45,1.,outside||at.m==95u));
        let worn=smoothstep(.72,.5,noise3(p*.4)*.6+noise3(p*1.9)*.4)*(1.-.5*rusty);
        s.a=mix(s.a,g.rgb,g.a*(.45+.55*worn));s.r=mix(s.r,.5,g.a);s.m*=1.-g.a;
    }
    return s;
}
// What moves is looked at in its own axes, and faces the way it is turned.
fn surf(h:Hit)->Surf{
    if(h.own==WORKS){return built(h);}
    if(h.own==RING){
        on_ring=true;var s=built(unturned(h));on_ring=false;
        s.n=reel(s.n,-1.);
        return s;
    }
    let at=home(h);
    let piece=is_chunk(h.own);chunk=select(0u,h.own,piece);
    adrift=h.own>0u&&!piece;style=style_here();
    if(h.own>0u){
        // Pieces and guns look like the ship they are from, and loose things like none.
        style=0u;
        if(h.own<1001u){style=u32(max(0.,-things.parts[h.own-1u].size.w));}
        if(h.own>2000u){style=u32(max(0.,fleet.guns[3u*(h.own-2001u)].w-1.));}
    }
    var s=texture_of(h,at);
    let w=wear_of();
    if(w.x+w.y+w.z>0.&&ages(h.m)){s=aged(s,at,w);}
    if(h.own>0u){s.n=axes(h.own)*s.n;}
    chunk=0u;
    return s;
}
// The large blocks around a station. They are made of the same plates and paint, and the
// upper bits say how much of the light of a lamp there is.
const MADE=array<u32,19>(94u,94u,95u,3u,96u,88u,30u,5u,1u,89u,94u,2u,7u,6u,4u,4u,12u,95u,4u);
fn built(h0:Hit)->Surf{
    var h=h0;let raw=h0.m-1200u;let k=min(raw&63u,18u);let lit=f32(raw>>6u)/3.;
    h.m=MADE[k];adrift=true;style=style_here();
    let c=vec3i(floor(blocks_at(h.p-h.n*.05)));
    var s:Surf;
    if(k==12u){
        // Rooms behind the windows, each with its own light, and frames around them.
        let uv=flatten2(h.p,h.n);let f=abs(fract(uv/8.)-.5);
        let bar=smoothstep(.4,.44,max(f.x,f.y*.94))*(1.-far_off);
        let own=.35+.9*h3(c/vec3i(3,4,3));
        s=Surf(vec3f(.05),.25,0.,mix(tint(GLOW),tint(LAMP_COLOR)*1.2,.7*h3(c/vec3i(3,4,3)+9))*own*(1.-.93*bar),h.n);
        return s;
    }
    if(k==13u){return Surf(vec3f(.2),.5,0.,tint(LAMP_COLOR)*7.,h.n);}
    if(k==16u){return Surf(vec3f(.2,.02,.01),.5,0.,vec3f(6.,.25,.08),h.n);}
    if(k==14u){return Surf(vec3f(.02,.024,.028),.2,0.,vec3f(0.),h.n);}
    if(k==18u){
        // Solar cells.
        let f=abs(fract(flatten2(h.p,h.n)/vec2f(12.,8.))-.5);
        let grid=smoothstep(.45,.48,max(f.x,f.y))*(1.-far_off);
        return Surf(mix(vec3f(.018,.03,.1),vec3f(.3,.32,.34),grid*.6)*(.8+.4*h3(c/vec3i(3,3,3))),.28,.3,vec3f(0.),h.n);
    }
    s=texture_of(h,h);
    if(k==17u){s.a=tint(PIPE)*vec3f(.9,.6,.4);}
    let w=wear_of();
    if(ages(h.m)){s=aged(s,h,w);}
    // Each block is a little different, and its edges are worn.
    s.a*=.86+.28*h3(c);
    grand=true;adrift=false;
    let e=rim_at(blocks_at(h.p),h.n,.07);
    grand=false;adrift=true;
    s.a=mix(s.a,s.a*1.5+.03,e*(1.-far_off));
    s.e+=s.a*(tint(LAMP_COLOR)*vec3f(1.,.8,.55)*lit*lit*.8+vec3f(.022,.021,.024));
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
            var a=tint(WALL)*(.88+.2*noise3(p*2.3));
            a*=mix(1.,.62,dirt(p+9.))*(1.-.75*tuft);
            let low=tile_at(p).y;
            a*=mix(.5,1.,smoothstep(-24.,-6.,low));
            return Surf(a,.6,0.,vec3f(0),nn);
        }
        case 91u:{return metal(p,n,tint(TRIM),.8);}
        case 92u:{
            // Open grating over the dark, with a worn yellow edge.
            let t=tile_at(p);
            let g=abs(fract(uv/vec2f(2.,4.))-.5);
            let hole=step(g.x,.3)*step(g.y,.36);
            let edge=step(26.5,max(abs(t.x),abs(t.z)));
            let stripe=step(.5,fract((uv.x+uv.y)/7.));
            var s=metal(p,n,mix(tint(FLOOR),mix(vec3f(.03),tint(EDGE),stripe),edge),.7);
            s.a*=mix(1.,.1,hole*(1.-edge));
            return s;
        }
        case 93u:{
            let g=fract(uv/12.);let line=step(min(min(g.x,1.-g.x),min(g.y,1.-g.y)),.04);
            return metal(p,n,tint(CEILING)*(1.-.6*line),.6);
        }
        case 94u,97u:{
            // Steel plates, laid over one another in rows like shingles. The grid is
            // that of the ship, so it runs on from one module to the next.
            let show=1.-far_off;
            let z=styles_[style*STYLE_ROWS+WEAR+1u].xy;
            let row=floor(uv.y/z.y);
            let q=vec2f(uv.x+fract(row*.382)*z.x,uv.y);
            let c=vec2f(floor(q.x/z.x),row);
            let face=i32(dot(n,vec3f(1,2,3)));
            let k=h3(vec3i(vec2i(c),face));
            let f=vec2f(q.x-c.x*z.x,q.y-row*z.y);
            var base=plate_tint(k,p-n)*(.72+.5*k);
            // Its own edge catches the light, and that of the next one shades it.
            let line=mix(.35,.8,far_off);
            let lip=max(1.-smoothstep(line*.5,line,f.y),1.-smoothstep(line*.5,line,f.x));
            let shade_=max(smoothstep(z.y-2.4,z.y,f.y),smoothstep(z.x-2.2,z.x,f.x));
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
        case 95u:{return metal(p,n,tint(PLATE),.8);}
        case 96u:{return metal(p,n,tint(RAIL),.6);}
        case 88u:{return metal(p,n,tint(TUBING),1.);}
        case 89u:{
            // White, with the coolant lines showing.
            let l=abs(fract(uv.y/3.)-.5);
            var s=metal(p,n,tint(RADIATOR)*(1.-.35*(1.-far_off)*step(.4,l)),.2);
            s.r=.4;return s;
        }
        case 99u:{
            // Quilted cloth, grey-green, sewn in long pads.
            let q=(fract(uv/vec2f(16.,8.))-.5)*2.;let k=q*q*q*q*q;
            let nn=normalize(n+(sideways(n)*k.x+upward(n)*k.y)*.7*(1.-.6*far_off)+(vec3f(noise3(p*.5),noise3(p*.5+9.),noise3(p*.5+17.))-.5)*.35);
            let seam=smoothstep(.9,1.,max(abs(q.x),abs(q.y)));
            return Surf(tint(BLANKET)*(.85+.25*noise3(p*1.1))*mix(1.,.65,dirt(p))*(1.-.4*seam),.7,0.,vec3f(0),nn);
        }
        case 98u:{return Surf(vec3f(.05,.05,.049),.9,0.,vec3f(0),n);}
        case 1u:{return metal(p,n,tint(HULL),.6);}
        case 2u:{return metal(p,n,tint(PANEL),.7);}
        case 3u:{return metal(p,n,tint(FRAME),.5);}
        case 4u:{return metal(p,n,tint(BLACK),.3);}
        case 5u,19u,20u,21u:{let c=tint(ACCENT);var s=metal(p,n,c,.3);s.a=mix(s.a,c,.4*(1.-s.m));return s;}
        case 6u:{return Surf(vec3f(.12),.6,0.,tint(LAMP_COLOR)*4.2*light,n);}
        case 7u:{return Surf(vec3f(.2,.05,.02),.5,0.,tint(GLOW)*light,n);}
        case 9u,13u:{return Surf(tint(METAL)*(.85+.2*noise3(p*2.)),.4,.35,emission(h),n);}
        case 11u:{
            // Unused docking ports are only painted. They light up in the yard.
            if(light==0.&&cam.cfg.y<=1.&&fit().x>0.){return metal(p,n,vec3f(.3,.24,.12),.7);}
            return Surf(vec3f(.5,.27,.03),.6,0.,vec3f(1.5,.62,.06),n);}
        case 30u:{return metal(p,n,tint(PIPE),.7);}
        case 31u:{return metal(p,n,tint(BAND),.6);}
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
