// What a system looks like from anywhere in it, and the sector from outside. The map and
// the sky outside the windows are the same picture. Whoever uses this has the function
// space_row(), and heavens.rs says what is in the rows. Colors are those of the screen.
const SPACE_FIRST=6u; // row of the first planet, or star of the sector
const SPACE_EACH=4u;
fn sp_h(c:vec3i)->f32{
    var n=(u32(c.x)*73856093u)^(u32(c.y)*19349663u)^(u32(c.z)*83492791u);
    n=(n^(n>>13u))*1274126177u;n=n^(n>>16u);n*=2654435769u;
    return f32((n>>8u)&65535u)/65535.;
}
fn sp_n(p:vec3f)->f32{
    let i=vec3i(floor(p));let f=fract(p);let u=f*f*(3.-2.*f);
    let a=mix(mix(sp_h(i),sp_h(i+vec3i(1,0,0)),u.x),mix(sp_h(i+vec3i(0,1,0)),sp_h(i+vec3i(1,1,0)),u.x),u.y);
    let b=mix(mix(sp_h(i+vec3i(0,0,1)),sp_h(i+vec3i(1,0,1)),u.x),mix(sp_h(i+vec3i(0,1,1)),sp_h(i+vec3i(1,1,1)),u.x),u.y);
    return mix(a,b,u.z);
}
// For reflections and light off the walls, where nobody sees the fine parts.
var<private> sp_rough:bool=false;
fn sp_fbm(p0:vec3f)->f32{
    var p=p0;var a=.5;var s=0.;
    if(sp_rough){return .62*sp_n(p)+.35*sp_n(p*2.03+7.1);}
    for(var i=0;i<5;i++){s+=a*sp_n(p);p=p*2.03+7.1;a*=.5;}
    return s;
}
// Which way the band of the galaxy goes.
const SP_BAND=vec3f(.2406,.9624,.1925);
fn sp_clouds(d:vec3f,warm:vec3f,cold:vec3f)->vec3f{
    // Three steps are enough for something this soft.
    let e=d*2.+3.;let w=.5*sp_n(e)+.25*sp_n(e*2.03+7.1)+.125*sp_n(e*4.12+21.5)+.047;
    let q=dot(d,SP_BAND)*2.6+(w-.5)*1.1;
    let band=exp(-q*q);
    if(band<.01){return vec3f(.006,.004,.008);}
    let n=sp_fbm(d*3.2+w*1.6);let k=sp_fbm(d*7.+n*2.);
    let dust=smoothstep(.42,.72,k);
    let tone=mix(warm,cold,smoothstep(.35,.65,sp_n(d*1.7+20.)));
    return tone*pow(n,1.6)*band*5.2*(1.-.75*dust)+vec3f(.006,.004,.008);
}
// Stars that keep their size on the screen.
fn sp_stars(d:vec3f,pix:f32)->vec3f{
    var sum=vec3f(0.);
    if(sp_rough){return sum;}
    for(var j=0;j<2;j++){
        let grid=select(46.,21.,j==1);
        let p=d*grid;let c=vec3i(floor(p));
        let k=sp_h(c+vec3i(0,0,91*j));
        let near=1.-abs(dot(d,SP_BAND));
        if(k>.10+.16*near*near){continue;}
        let at=(vec3f(c)+.2+.6*vec3f(sp_h(c+vec3i(7,1,3)),sp_h(c+vec3i(1,9,5)),sp_h(c+vec3i(4,2,8))))/grid;
        // It would be cut off if it were not on the sphere in here.
        if(abs(length(at)-1.)*grid>.36){continue;}
        let own=sp_h(c+vec3i(13,17,19));
        let b=.25+.75*own*own*own*own;
        let size=pix*(.75+select(.3,1.1,j==1)*own*own*own);
        let r=length(d-normalize(at))/size;
        let tint=select(vec3f(1.,.95,1.),vec3f(1.,.78,.55),fract(own*17.)<.3);
        sum+=tint*b*exp(-r*r*1.1);
    }
    return sum;
}
fn sp_spin(p:vec3f,a:f32)->vec3f{
    let c=cos(a);let s=sin(a);
    let q=vec3f(c*p.x+s*p.z,p.y,c*p.z-s*p.x);
    // Leaning a little.
    return vec3f(q.x*.955+q.y*.296,q.y*.925-q.x*.287-q.z*.247,q.z*.969+q.y*.236);
}
fn sp_planet(n:vec3f,at:vec3f,e:vec3f,i:u32,lamp:vec3f,t:f32,fine_:f32)->vec3f{
    let r1=space_row(i+1u);let r2=space_row(i+2u);let r3=space_row(i+3u);
    let a=r1.rgb;let b=r2.rgb;let c=r3.rgb;let kind=u32(r1.w);let seed=r2.w;
    let v=sp_spin(n,t*.02+seed);let p=v*2.4+seed;
    let l=normalize(-at);
    let fine=mix(.5,sp_fbm(p*11.),fine_);
    let f=sp_fbm(p)+(fine-.5)*.05;let g=sp_fbm(p*3.+f*2.);
    var k=a;var lit=0.;var bump=(g-.5)*.5;
    switch kind{
        case 0u:{
            k=mix(a,b,smoothstep(.35,.65,f))*(.65+.7*g);
            k=mix(k,c,smoothstep(.62,.7,sp_fbm(p*1.7+9.))*.5);
        }
        case 1u:{
            let s=smoothstep(.5,.53,f+.12*(g-.5));k=mix(a,mix(b,b*.55,g),s);
            let cloud=smoothstep(.52,.72,sp_fbm(v*vec3f(2.5,4.5,2.5)+seed*2.+t*.004+f));
            k=mix(k,c,cloud*.9);bump*=s;
        }
        case 2u:{
            let w=sp_fbm(v*vec3f(2.,7.,2.)+seed);let y=v.y*9.+w*1.7;
            k=mix(a,b,.5+.5*sin(y*1.7));k=mix(k,c,smoothstep(.2,1.,sin(y*3.1+1.))*.55);
            k*=.82+.36*sp_fbm(v*vec3f(3.,26.,3.)+w*2.);bump=0.;
        }
        case 3u:{
            let r=abs(sp_fbm(p*2.)-.5);k=mix(b,a,smoothstep(0.,.07,r));
            k=mix(k,c,smoothstep(.5,.8,g));bump*=.6;
        }
        case 4u:{
            let r=abs(sp_fbm(p*1.8+g*.4)-.5);k=a*(.5+g);lit=smoothstep(.045,0.,r);
        }
        case 5u:{
            let q=p+vec3f(sp_fbm(p*1.3+t*.003),sp_fbm(p*1.3+4.),0.)*1.6;let w=sp_fbm(q*vec3f(1.,2.2,1.));
            k=mix(a,b,smoothstep(.3,.7,w));k=mix(k,c,smoothstep(.6,.8,sp_fbm(q*2.))*.6);bump=0.;
        }
        default:{
            let dune=.5+.5*sin(v.y*14.+f*9.+sp_n(p*4.)*2.);k=mix(a,b,dune*.6+.4*g);
            k=mix(k,c,smoothstep(.55,.75,f)*.7);bump*=.4;
        }
    }
    if(kind!=2u&&kind!=5u){k*=.7+.6*fine;bump+=(fine-.5)*.7;}
    let to=dot(n,l);
    let day=max(to+bump*.7*smoothstep(0.,.3,to),0.);
    let rim=pow(1.-max(dot(n,e),0.),3.);
    let o=k*lamp*(day*1.15+.055)+b*rim*(.05+.55*smoothstep(-.2,.6,to))+vec3f(1.,.32,.06)*lit*1.4;
    return pow(o,vec3f(.85));
}
// Light around a star, by how far off it is.
fn sp_glow(x:f32)->f32{
    if(x>=1.){return 0.;}
    if(x<.08){return mix(1.,.75,x/.08);}
    if(x<.2){return mix(.75,.3,(x-.08)/.12);}
    if(x<.45){return mix(.3,.08,(x-.2)/.25);}
    return mix(.08,0.,(x-.45)/.55);
}
// Dust or hot gas that lies flat around a star.
fn sp_flat(o:vec3f,d:vec3f,r0:f32,r1:f32,c:vec3f,much:f32,hot:f32,t:f32)->vec4f{
    if(abs(d.y)<1e-4){return vec4f(0.,0.,0.,-1.);}
    let far=-o.y/d.y;if(far<=0.){return vec4f(0.,0.,0.,-1.);}
    let q=(o+d*far).xz;let r=length(q);let u=(r-r0)/(r1-r0);
    if(u<=0.||u>=1.){return vec4f(0.,0.,0.,-1.);}
    let w=atan2(q.y,q.x)+t*mix(.004,.5,hot)/max(r*.3,.2)+log(r)*2.;
    let p=vec3f(cos(w)*r,sin(w)*r,1.)*mix(.55,1.6,hot);
    let n=sp_fbm(p+sp_fbm(p*2.));
    let e=smoothstep(0.,.12,u)*pow(1.-u,1.4);
    return vec4f(mix(c,vec3f(1.,.93,.8),hot*pow(1.-u,3.))*much*e*(.25+n*1.5),far);
}
// A ball that shines, and what is around it: color, how much it covers, and how far.
struct Shine{ball:vec4f,far:f32,glow:vec3f}
fn sp_star(o:vec3f,d:vec3f,at:vec3f,r:f32,c:vec3f,plain:f32,pix:f32,t:f32)->Shine{
    var s=Shine(vec4f(0.),1e9,vec3f(0.));
    let to=at-o;let along=dot(to,d);
    if(along<=0.){return s;}
    s.far=along;
    let sep=length(d*along-to);
    s.glow=c*(.85*sp_glow(sep/(r*4.5))+.28*sp_glow(sep/(r*13.)));
    let cover=clamp((r-sep)/max(pix*along,1e-5)+.5,0.,1.);
    if(cover>0.){
        let n=normalize(d*(along-sqrt(max(r*r-sep*sep,0.)))-to);
        let e=max(dot(n,-d),0.);
        let a=sp_fbm(n*5.+vec3f(0.,t*.05,0.));let m=sp_fbm(n*14.-t*.08+a);
        var k=mix(c*.5,mix(c,vec3f(1.,.95,.85),.4),smoothstep(.3,.85,a*.7+m*.4));
        k=mix(k,mix(c,vec3f(1.),.5*e),plain);
        s.ball=vec4f(k*(.5+.7*pow(e,.6)),cover);
    }
    return s;
}
fn sp_both(a:Shine,b:Shine)->Shine{
    var s=a;s.glow+=b.glow;
    if(b.ball.a>0.&&(a.ball.a<=0.||b.far<a.far)){
        s.ball=vec4f(mix(a.ball.rgb*a.ball.a,b.ball.rgb,b.ball.a),max(a.ball.a,b.ball.a));s.far=b.far;
    }
    s.far=min(a.far,b.far);
    return s;
}
// The middle of a system, at any size.
fn sp_heart(o:vec3f,d:vec3f,at:vec3f,kind:u32,r:f32,c:vec3f,second:vec3f,plain:f32,pix:f32,t:f32)->Shine{
    if(kind==1u){
        let w=vec3f(cos(t*.12),0.,-sin(t*.12));
        return sp_both(sp_star(o,d,at-w*r*1.05,r,c,plain,pix,t),sp_star(o,d,at+w*r*1.6,r*.7,second,plain,pix,t));
    }
    if(kind==3u){
        // Light goes all around it, and nothing comes out.
        var s=Shine(vec4f(0.),1e9,vec3f(0.));
        let to=at-o;let along=dot(to,d);if(along<=0.){return s;}
        s.far=along;let sep=length(d*along-to);
        s.glow=vec3f(1.,.54,.25)*.4*sp_glow(sep/(r*5.5));
        let black=clamp((r*.8-sep)/max(pix*along,1e-5)+.5,0.,1.);
        let x=sep/r;
        let ring=smoothstep(.79,.84,x)*smoothstep(1.02,.86,x)*1.5;
        // Tilted, so that it is never only a line.
        let lean=vec3f(0.,.3153,.9490);let up=vec3f(0.,.9490,-.3153);
        let oo=o-at;let q=sp_flat(vec3f(oo.x,dot(oo,up),dot(oo,lean)),vec3f(d.x,dot(d,up),dot(d,lean)),r*1.15,r*3.4,vec3f(1.,.48,.19),1.5,1.,t);
        var ink=vec3f(1.,.72,.42)*ring;
        s.glow*=1.-black;
        if(q.w>0.){
            if(q.w<along||black<.5){ink+=q.rgb;}
        }
        s.ball=vec4f(ink,black);
        if(black<=0.){s.glow+=ink;}
        return s;
    }
    var s=sp_star(o,d,at,select(r,max(r,.22),plain>.5),c,plain,pix,t);
    if(kind==2u){
        // Two beams that sweep around.
        let long=select(9.,3.2,plain>.5);
        let tilt=.55;let w=t*.8;
        let axis=vec3f(sin(tilt)*cos(w),cos(tilt),sin(tilt)*sin(w));
        let oo=o-at;let b=dot(d,axis);let m=max(1.-b*b,1e-4);
        let far=(b*dot(oo,axis)-dot(oo,d))/m;let on=dot(oo,axis)+b*far;
        if(far>0.&&abs(on)<long){
            let off=length(oo+d*far-axis*on)/(abs(on)*.055+.01);
            let u=1.-abs(on)/long;
            s.glow+=vec3f(.5,.8,1.)*u*u*.75*sqrt(max(1.-off*off,0.))/max(sqrt(m),.35);
        }
    }
    return s;
}
fn sp_over(c:vec3f,s:Shine)->vec3f{
    // Added light never makes a color flat.
    let lit=c+s.glow*(1.-.5*c);
    return mix(lit,s.ball.rgb+s.glow*.25,s.ball.a);
}
fn sp_system(o:vec3f,d:vec3f,pix:f32)->vec3f{
    let r0=space_row(0u);let count=u32(r0.y);let t=r0.z;
    let heart=space_row(1u);let second=space_row(2u);let disc=space_row(3u);
    var col=sp_clouds(sp_spin(d,r0.w),space_row(4u).rgb,space_row(5u).rgb)+sp_stars(d,pix);
    let star=sp_heart(o,d,vec3f(0.),u32(heart.w),second.w,heart.rgb,second.rgb,0.,pix,t);
    let lamp=mix(heart.rgb,vec3f(1.),.6);
    // The nearest planet and the nearest ring that this ray meets.
    var best=1e9;var who=0u;var cover=0.;
    var ring=1e9;var band=vec4f(0.);var air=vec3f(0.);
    for(var k=0u;k<count;k++){
        let i=SPACE_FIRST+SPACE_EACH*k;let p=space_row(i);
        let to=p.xyz-o;let along=dot(to,d);
        let ringed=space_row(i+3u).w>.5;
        let sep2=dot(to,to)-along*along;
        let reach=p.w*select(1.12,2.45,ringed)+pix*max(along,0.);
        if(along<=0.||sep2>reach*reach){continue;}
        let sep=sqrt(max(sep2,0.));
        if(ringed){
            let axis=normalize(vec3f(.276,.912,.303));
            let far=dot(to,axis)/dot(d,axis);
            let at=d*far-to;let r=length(at)/p.w;
            if(far>0.&&far<ring&&r>1.38&&r<2.36){
                let n=sp_fbm(vec3f(r*16.,1.,2.))*.7+sp_n(vec3f(r*60.,3.,1.))*.4;
                let e=smoothstep(1.4,1.48,r)*smoothstep(2.35,2.2,r)*(1.-.85*smoothstep(.03,0.,abs(r-1.93)));
                let l=normalize(-(p.xyz+at));let s=dot(at,l);
                let dark=s<0.&&length(at-s*l)<p.w;
                ring=far;
                band=vec4f(mix(space_row(i+1u).rgb,space_row(i+2u).rgb,n)*lamp*select(.95,.08,dark),e*smoothstep(.25,.75,n)*.9);
            }
        }
        let c=clamp((p.w-sep)/max(pix*along,1e-5)+.5,0.,1.);
        if(c>0.&&along<best){best=along;who=i;cover=c;}
        if(sep>p.w&&sep<p.w*1.12){
            let n=normalize(d*along-to);let k=1.-(sep/p.w-1.)/.12;
            air+=space_row(i+2u).rgb*k*k*k*(.03+.42*smoothstep(-.3,.7,dot(n,normalize(-p.xyz))));
        }
    }
    let first=star.far<best;
    if(!first){col=sp_over(col,star);}
    col+=air;
    if(ring>best){col=mix(col,band.rgb,band.a);}
    if(cover>0.){
        let p=space_row(who);let to=p.xyz-o;let along=dot(to,d);
        let sep2=dot(to,to)-along*along;
        let at=o+d*(along-sqrt(max(p.w*p.w-sep2,0.)));
        // The finest detail only shows from close by.
        let size=p.w/max(pix*along,1e-6);
        let c=sp_planet(normalize(at-p.xyz),at,-d,who,lamp,t,smoothstep(20.,90.,size));
        col=mix(col,c,cover);
    }
    if(ring<best){col=mix(col,band.rgb,band.a);}
    if(first){col=sp_over(col,star);}
    if(disc.w>.5){
        let wide=second.w*1.8+select(0.,3.,u32(heart.w)==3u);
        let q=sp_flat(o,d,wide,17.,disc.rgb,.5,0.,t);
        if(q.w>0.&&(cover<=0.||q.w<best)&&(star.ball.a<=0.||q.w<star.far)){col+=q.rgb;}
    }
    return col;
}
// The galaxy lies in thin layers, with its middle far off to one side.
fn sp_galaxy(o:vec3f,d:vec3f,pix:f32)->vec3f{
    let core=vec3f(130.,26.,-340.);
    var sum=vec3f(0.);
    let base=atan2(-core.z,-core.x)-log(364./26.)/.27;
    for(var j=0;j<5;j++){
        let y=core.y+(f32(j)-2.)*6.;
        let far=(y-o.y)/select(d.y,1e-4,abs(d.y)<1e-4);
        if(far<=0.||far>1600.){continue;}
        let q=(o+d*far).xz-core.xz;let r=length(q);
        if(r>620.){continue;}
        let grazing=min(1.,abs(d.y)*9.);
        let turn=atan2(q.y,q.x)-base-log(max(r,6.)/26.)/.27;
        let arm=pow(.5+.5*cos(turn*2.),2.2);
        let n=sp_fbm(vec3f(q*.03,f32(j)*3.));let m=sp_fbm(vec3f(q*.011,9.));
        let thin=1.-abs(f32(j)-2.)*.3;
        let fade=smoothstep(600.,240.,r)*smoothstep(20.,70.,r);
        let near=smoothstep(4.,60.,far);
        let tone=mix(vec3f(.36,.17,.09),mix(vec3f(.12,.27,.32),vec3f(.24,.14,.24),smoothstep(.35,.65,m)),smoothstep(.3,.6,n));
        sum+=tone*(arm*.9+.10)*smoothstep(.25,.8,n)*fade*thin*grazing*near*.42;
        // Stars of its own.
        for(var k=0;k<2;k++){
            let grid=select(5.,13.,k==1);
            let c=vec2i(floor(q/grid));let h=sp_h(vec3i(c,j*7+k));
            if(h>.16+.5*arm){continue;}
            let at=(vec2f(c)+.2+.6*vec2f(sp_h(vec3i(c,j+40)),sp_h(vec3i(c,j+60))))*grid;
            let to=vec3f(at.x+core.x,y,at.y+core.z)-o;
            let size=max(length(to)*pix*.8,select(.16,.3,k==1));
            let w=length(cross(to,d))/size;
            let lum=.2+.55*h*h*8.;
            let share=min(1.,pow(select(.16,.3,k==1)/(length(to)*pix*.8),1.)*1.8+.12);
            sum+=mix(vec3f(1.,.79,.54),vec3f(.61,.75,1.),fract(h*37.))*min(lum,.8)*exp(-w*w)*share*smoothstep(620.,420.,r)*near;
        }
    }
    let to=core-o;let along=max(dot(to,d),0.);
    let off=d*along-to;let sep=length(off*vec3f(1.,1.7,1.));
    sum+=vec3f(1.,.72,.44)*.5*sp_glow(sep/165.)+vec3f(1.,.89,.72)*.8*sp_glow(sep/55.);
    return sum;
}
fn sp_sector(o:vec3f,d:vec3f,pix:f32)->vec3f{
    let r0=space_row(0u);let t=r0.z;
    var col=sp_clouds(d,space_row(4u).rgb,space_row(5u).rgb)*.6+sp_galaxy(o,d,pix);
    var all=Shine(vec4f(0.),1e9,vec3f(0.));
    for(var k=0u;k<u32(r0.y);k++){
        let i=SPACE_FIRST+SPACE_EACH*k;let p=space_row(i);
        let to=p.xyz-o;let along=dot(to,d);
        let reach=p.w*13.+4.;
        if(along<=0.||dot(to,to)-along*along>reach*reach){continue;}
        let a=space_row(i+1u);
        let s=sp_heart(o,d,p.xyz,u32(a.w),p.w,a.rgb,space_row(i+2u).rgb,1.,pix,t);
        all=sp_both(all,s);
    }
    return sp_over(col,all);
}
// `pix` is how large a pixel is at a distance of one.
fn space(o:vec3f,d:vec3f,pix:f32)->vec3f{
    let mode=u32(space_row(0u).x);
    if(mode==1u){return sp_sector(o,d,pix);}
    if(mode==2u){return vec3f(.012,.008,.006);}
    return sp_system(o,d,pix);
}
