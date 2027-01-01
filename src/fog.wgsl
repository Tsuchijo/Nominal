// Clouds, shock waves, jets of air and flames: everything in space that has no surface.
// It goes after trace.wgsl. One look for every four pixels, which resolve.wgsl lays over
// the picture. fx.rs has the same numbers.
@group(0) @binding(18) var<storage,read> airs:array<vec4f>;
// Light and how much gets through, then which way the picture behind is bent, how far
// off the first of it is, and how far the picture itself.
@group(0) @binding(19) var<storage,read_write> fogs:array<vec4f>;
const CLOUDS_AT=9u;
// Two noises that repeat after GRAIN cells, one number for each cell. They are made once,
// since a fire looks at them for every cube.
fn grain(c:vec3i)->vec2f{
    let g=vec3u(c&vec3i(GRAIN-1));let k=g.x+GRAIN*(g.y+GRAIN*g.z);
    let v=airs[AIR_ROWS+k/4u][k&3u];
    return vec2f(floor(v)/1023.,fract(v));
}
fn fog_width()->u32{return (u32(cam.frame.x)+1u)/2u;}
fn blaze(h:f32)->vec3f{
    let k=max(h,0.);
    return vec3f(3.6*pow(k,1.4),1.75*pow(k,2.6),.8*pow(k,5.));
}
fn turmoil(p:vec3f)->f32{return .62*wisps(p)+.26*wisps(p*2.3+11.)+.12*wisps(p*5.1+5.);}
fn in_sun(p:vec3f)->f32{return select(1.,0.,mainHull(p,cam.sun.xyz,900.).m!=0u);}
// More of it goes on ahead than back.
fn ahead(d:vec3f)->f32{return .7+1.6*pow(max(0.,dot(d,cam.sun.xyz)),5.);}
// Color and thickness of one of them, seen along a ray that ends at `most`.
fn puff(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32)->vec4f{
    let r=c[0].w;let w=o-c[0].xyz;
    let h=dot(w,d);let q=h*h-dot(w,w)+r*r;
    if(q<=0.){return vec4f(0);}
    let near=max(0.,-h-sqrt(q));let far=min(most,-h+sqrt(q));
    if(far<=near){return vec4f(0);}
    let steps=8;let pace=(far-near)/f32(steps);
    let heat=c[1].z;let seed=c[1].w;
    var sum=vec3f(0);var clear=1.;
    var sun=-1.;let room=zone(c[0].xyz).y;
    var lamps=vec3f(.02)+vec3f(.5,.48,.44)*room;
    for(var k=0u;k<u32(airs[0].y);k++){
        let at=airs[1u+2u*k];let to=distance(at.xyz,c[0].xyz)/max(at.w*.4,1.);
        lamps+=airs[2u+2u*k].rgb*.05/(1.+to*to);
    }
    let shift=rand();
    for(var k=0;k<steps;k++){
        let p=(w+d*(near+pace*(f32(k)+shift)))/r;
        let n=turmoil(p*2.1+vec3f(seed,seed*.37,-seed));
        let deep=1.-dot(p,p);
        let much=clamp((deep*.8+(n-.53)*3.4)*1.5,0.,1.)*smoothstep(0.,.25,deep);
        if(much<=.004){continue;}
        // One look at the sun for all of it.
        if(sun<0.&&c[3].w>0.){sun=in_sun(c[0].xyz+(w+d*near)*.6);}
        let thick=1.-exp(-much*c[1].y*pace/r*4.);
        // Bright on the side of the sun, and dark on the other.
        let side=.35+.65*clamp(.5+.8*dot(p,cam.sun.xyz)+(n-.5),0.,1.);
        let hot=heat*clamp(.12+2.3*(n-.22),0.,1.35)*(.5+.65*deep);
        let light=c[3].rgb*(lamps+sunshine()*.5*max(sun,0.)*c[3].w*side*ahead(d))+blaze(hot)*.62*(.25+1.1*smoothstep(.36,.62,n));
        sum+=clear*thick*light;clear*=1.-thick;
        if(clear<.03){break;}
    }
    return vec4f(sum,1.-clear);
}
// A cone along an axis: air from a hole, or the flame of a motor.
fn plume(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32)->vec4f{
    let flame=c[1].x>2.5;
    let axis=c[2].xyz;let r0=c[1].y;let long=c[1].z;let time=c[1].w;
    // Look only where the ray is in a ball around all of it.
    let w=o-(c[0].xyz+axis*long*.5);let ball=long*.5+r0*2.;
    let h=dot(w,d);let q=h*h-dot(w,w)+ball*ball;
    if(q<=0.){return vec4f(0);}
    let near=max(0.,-h-sqrt(q));let far=min(most,-h+sqrt(q));
    if(far<=near){return vec4f(0);}
    let side=normalize(select(cross(axis,vec3f(0,1,0)),vec3f(1,0,0),abs(axis.y)>.9));
    let up=cross(side,axis);
    // Where it comes closest to the axis, and how far to either side to look.
    let v=o-c[0].xyz;let dn=dot(d,axis);let flat=max(1.-dn*dn,.02);
    let mid=clamp((dn*dot(v,axis)-dot(v,d))/flat,near,far);
    let grow=select(.28,.1,flame);
    let wide=(r0+long*grow*1.6)*1.6/sqrt(flat);
    let first=max(near,mid-wide);let last=min(far,mid+wide);
    if(last<=first){return vec4f(0);}
    let pace=(last-first)/12.;let shift=rand();
    var sum=0.;var hot=vec3f(0);
    for(var k=0;k<12;k++){
        let p=v+d*(first+pace*(f32(k)+shift));
        let x=dot(p,axis);
        if(x<0.||x>long){continue;}
        let r=r0+x*grow;let across=vec2f(dot(p,side),dot(p,up))/r;
        let off=dot(across,across);
        if(off>4.){continue;}
        let left=1.-x/long;
        if(flame){
            let beads=.7+.3*cos(x*.55-time*40.);
            let g=exp(-off*2.6)*left*left;
            hot+=mix(vec3f(1.6,.5,.12),vec3f(2.6,2.1,1.6),exp(-off*3.)*left)*g*beads;
            sum+=g*.2;
            continue;
        }
        // Streaks widen with the cone, and are long.
        let n=wisps(vec3f(across*3.2+7.,x*.09-time*9.))*wisps(vec3f(across*6.+31.,x*.16-time*14.));
        sum+=exp(-off*2.2)*left*left*(.25+2.6*n)/(1.+x*.05/r0);
    }
    if(flame){return vec4f(hot*pace*.55/r0,1.-exp(-sum*pace*.2/r0));}
    let thick=1.-exp(-sum*pace*c[0].w*1.1/(r0+3.));
    if(thick<.01){return vec4f(0);}
    // Mist of ice. In the sun it is as bright as anything, and next to nothing without.
    let at=c[0].xyz+axis*(r0+2.);
    let sun=.5*in_sun(at)+.5*in_sun(at+axis*long*.35);
    let light=vec3f(.12,.14,.17)+sunshine()*vec3f(.95,1.05,1.3)*sun*ahead(d)*1.5;
    return vec4f(light*thick,thick*.85);
}
// What the star boils off a comet: a haze around it and two tails. Gas goes straight away
// from the star and is blue, and pale dust lags behind and spreads.
fn comet(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32)->vec4f{
    let core=c[0].w;let long=c[1].y;let power=c[1].z;let time=c[1].w;
    let axis=c[2].xyz;let own=c[2].w;let side=c[3].xyz;
    let w=o-(c[0].xyz+axis*long*.45);let ball=long*.55+core*3.;
    let h=dot(w,d);let q=h*h-dot(w,w)+ball*ball;
    if(q<=0.){return vec4f(0);}
    let near=max(0.,-h-sqrt(q));let far=min(most,-h+sqrt(q));
    if(far<=near){return vec4f(0);}
    let up=cross(side,axis);
    // Where it comes closest to the axis, and how far to either side to look.
    let v=o-c[0].xyz;let dn=dot(d,axis);let flat=max(1.-dn*dn,.01);
    let mid=clamp((dn*dot(v,axis)-dot(v,d))/flat,near,far);
    let wide=(core*2.6+long*.34)/sqrt(flat);
    let first=max(near,mid-wide);let last=min(far,mid+wide);
    if(last<=first){return vec4f(0);}
    let pace=(last-first)/20.;let shift=rand();
    var gas=0.;var dust=0.;
    for(var k=0;k<20;k++){
        let p=v+d*(first+pace*(f32(k)+shift));
        let x=dot(p,axis);let t=x/long;
        let haze=exp(-max(length(p)/core-.8,0.)*2.6);
        gas+=haze*.42;dust+=haze*.26;
        if(t<=0.||t>=1.){continue;}
        let s=vec2f(dot(p,side),dot(p,up));
        let left=(1.-t)*(1.-t)*smoothstep(0.,.03,t);
        // Streaks run out along it.
        let a=core*.55+x*.045;let e=dot(s,s)/(a*a);
        if(e<5.){
            let n=wisps(vec3f(s/a*2.6+own,x/core*.35-time*.5));
            gas+=exp(-e*1.6)*left*sqrt(core/a)*(.25+1.9*n*n)*1.9;
        }
        let b=core*.75+x*.15;let g=s-vec2f(x*t*.42,0.);let f=dot(g,g)/(b*b);
        if(f<5.){
            let n=wisps(vec3f(g/b*1.7-own,x/core*.22-time*.22));
            dust+=exp(-f*1.5)*left*(core/b)*(.4+1.2*n)*.8;
        }
    }
    let k=pace/core*power;
    let light=(vec3f(.16,.5,1.4)*gas+vec3f(1.05,.9,.7)*dust)*sunshine()*k;
    return vec4f(light,1.-exp(-(gas+dust)*k*.22));
}
fn dice(g:vec3i,n:i32)->u32{return hash(u32(g.x*73+g.y*5171+g.z*90001+n));}
// Full flames are yellow and orange. They get red as the air runs out, and blue at last.
fn flame_color(v:f32,air:f32)->vec3f{
    let full=select(select(select(vec3f(.75,.07,.01),vec3f(2.1,.42,.04),v>.16),vec3f(3.1,1.15,.13),v>.42),vec3f(3.7,2.6,.95),v>.72);
    let red=select(select(vec3f(.4,.035,.008),vec3f(1.1,.14,.02),v>.3),vec3f(2.,.48,.06),v>.65);
    let blue=select(select(vec3f(.03,.1,.75),vec3f(.12,.4,1.7),v>.3),vec3f(.7,1.3,2.6),v>.62);
    return mix(blue,mix(red,full,smoothstep(.35,.75,air)),smoothstep(.08,.25,air));
}
// The ball that all of one thing in `airs` is in, from its first three rows.
fn around(a:vec4f,b:vec4f,c:vec4f)->vec4f{
    let kind=u32(b.x);
    // Jets and plumes are long.
    if(kind==2u||kind==3u){return vec4f(a.xyz+c.xyz*b.z*.5,b.z*.5+b.y*2.);}
    // Flames stand off the wall, so the middle of them does as well.
    // Without much air there is no smoke, which needs the most room.
    if(kind==4u){
        if(b.z<.3){return vec4f(a.xyz-c.xyz*(1.+4.*b.y),8.+8.*b.y);}
        return vec4f(a.xyz-c.xyz*(3.+7.*b.y),9.+10.*b.y);
    }
    return a;
}
// A fire out of cubes on the grid of the ship, and its smoke. It stands off whatever it
// sits on, which can be a floor as well as a ceiling, and leans when the ship is pushed.
fn flames(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32)->vec4f{
    let size=c[1].y;let air=c[1].z;let seed_=c[1].w;
    let seat=c[2].xyz;let time=c[2].w;let tilt=c[3].xyz;
    let ball=around(c[0],c[1],c[2]);let r=ball.w;let w=o-ball.xyz;
    let h=dot(w,d);let q=h*h-dot(w,w)+r*r;
    if(q<=0.){return vec4f(0);}
    let near=max(0.,-h-sqrt(q));let far=min(most,-h+sqrt(q));
    if(far<=near){return vec4f(0);}
    // Far away its cubes are 2 and then 4 cells large, and the small things are left out.
    // All of that begins closer by when the GPU has no time, but never the largest ones. Some pixels change first.
    let apart=length(o-c[0].xyz);let eased=apart*exp2(1.5*airs[0].w);let step_=eased*(.93+.14*rand());
    let B=select(select(1.,2.,step_>100.),4.,step_>240.&&apart>100.);let fine=B<1.5;
    // Both noises move away from the wall.
    let own=vec3f(seed_,seed_*2.7,seed_*7.1);
    let rise=vec3i(floor(seat*time*13.+own));let drift=vec3i(floor(seat*time*5.4+own.zxy));
    // Cells of another ship are not in line with those of this one.
    let zero=select(c[0].xyz,floor(c[0].xyz),c[3].w>.5);let mid=c[0].xyz-zero;
    // Hardly there at the end. Each cube further back adds less then, so that one still
    // sees cubes and also what is behind them.
    let calm=1.-smoothstep(.05,.3,air);
    let solid=mix(.2,1.,smoothstep(0.,.8,air));let fade=pow(mix(.45,1.,smoothstep(.1,.85,air)),B);var share=1.;
    var veil=.36*min(size,1.)*smoothstep(.3,.7,air)*(1.-smoothstep(200.,290.,eased));
    let wide=mix(2.5+6.5*size,1.5+4.*size,calm);let tall=mix(3.+8.5*size,2.+6.*size,calm)*mix(.6,1.,max(calm,smoothstep(.2,.8,air)));
    let wild=mix(2.5,.6,calm);
    let dd=select(d,vec3f(1e-5),abs(d)<vec3f(1e-5));
    let p0=(o+dd*near-zero)/B;var cell=floor(p0);let go=sign(dd);let dt=abs(B/dd);
    var side=select(p0-cell,cell+1.-p0,go>vec3f(0))*dt;var t=0.;var face=vec3f(0);
    var sum=vec3f(0);var clear=1.;
    for(var k=0;k<90;k++){
        if(near+t>=far-.02||clear<.05){break;}
        let place=(cell+.5)*B;var m=place-mid;
        let off=3.-dot(m,seat);
        if(off>-.5*B){
            m-=tilt*max(off,0.)*.75;
            let up=3.-dot(m,seat);let flat_=m-seat*dot(m,seat);let lat=length(flat_);
            let g=vec3i(floor(place));
            let dome=length(vec2f(lat/wide,up/tall));
            var v=.95-.95*dome-.12*max(up,0.)/tall;
            if(v>-.5*wild&&dome<1.6){
                v+=(grain(g+rise).x-.53)*wild;
                if(v>0.){
                    let j=f32(dice(g,i32(time*12.))&255u)/255.;
                    let s=fract((o+dd*(near+t+.001)-zero)/B);let e=min(s,1.-s)+abs(face);
                    // The edges are darker, so that one sees cubes.
                    let rim=select(1.,.72,fine&&min(min(e.x,e.y),e.z)<.1);
                    let a=(1.-pow(1.-select(.9,.6,v<.16)*solid,B))*share;share*=fade;
                    sum+=clear*flame_color(v+(j-.5)*.12,air)*(.82+.18*abs(face.y)-.12*abs(face.x))*rim*a;clear*=1.-a;
                }
            }
            // Smoke goes all ways from the wall, and hangs there.
            let edge=max(0.,lat-8.)*.1+max(0.,up-17.)*.1+max(0.,9.-up)*.1;
            if(up>3.&&edge<1.4&&size*air>.1&&veil>.01){
                let v2=(grain(g+drift).y-.64)*6.-edge;
                if(v2>0.){
                    // Never so thick that nobody finds the way out.
                    let a=1.-pow(1.-veil,B);veil*=pow(.8,B);
                    sum+=clear*(vec3f(.7,.28,.084)/(1.+up*.16)*size+.035)*.3*(.8+.2*abs(face.y))*a;clear*=1.-a;
                }
            }
            // Sparks fly straight on.
            if(fine&&up>5.&&lat<11.&&air>.4){
                let id=dice(vec3i(floor(flat_+.5)),i32(seed_));
                if((id&127u)==0u){
                    let at=fract(time*(.25+f32((id>>8u)&63u)/200.)+f32((id>>16u)&255u)/255.)*26.;
                    if(abs(up-at)<.6){sum+=clear*vec3f(3.2,1.,.15)*(1.-at/26.)*solid;clear*=1.-.8*solid;}
                }
            }
        }
        if(side.x<side.y&&side.x<side.z){t=side.x;side.x+=dt.x;cell.x+=go.x;face=vec3f(1,0,0);}
        else if(side.y<side.z){t=side.y;side.y+=dt.y;cell.y+=go.y;face=vec3f(0,1,0);}
        else{t=side.z;side.z+=dt.z;cell.z+=go.z;face=vec3f(0,0,1);}
    }
    return vec4f(sum,1.-clear);
}
// What a fire leaves on the cells around it. Embers glow for a while.
fn soot(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32)->vec4f{
    let at=o+d*(most+.08);
    if(distance(at,c[0].xyz)>c[0].w){return vec4f(0);}
    let cell=floor(at);let m=cell+.5-c[0].xyz-c[2].xyz*3.;
    let s=1.-length(m)/(4.+15.*c[1].y)+(grain(vec3i(cell)).x-.53)*1.7;
    if(s<=0.){return vec4f(0);}
    let a=select(select(.45,.72,s>.18),.9,s>.4);
    var col=vec3f(.012,.01,.009);
    let j=dice(vec3i(cell),0);
    if(s>.12&&s<.6&&(j&15u)==0u){
        // One after the other goes out.
        let left=smoothstep(0.,.25,c[1].z-f32((j>>8u)&255u)/340.);
        col+=vec3f(1.7,.3,.03)*(.6+.4*sin(c[2].w*4.+f32(j&255u)))*left;
    }
    return vec4f(col*a,a);
}
// A shell of gas that has just begun to spread, and what it does to the light behind.
fn shell(c:array<vec4f,4>,o:vec3f,d:vec3f,most:f32,bend:ptr<function,vec2f>)->vec4f{
    let r=c[0].w;let w=c[0].xyz-o;
    let mid=dot(w,d);let off=o+d*mid-c[0].xyz;let b=length(off)/r;
    if(b>=1.){return vec4f(0);}
    let half_=sqrt(1.-b*b)*r;
    // What is in front of it is not bent.
    let front=mid-half_;let back=mid+half_;
    if(front>most||back<0.){return vec4f(0);}
    let power=c[1].y;
    let inner=.94;
    let path=sqrt(1.-b*b)-select(0.,sqrt(max(inner*inner-b*b,0.)),b<inner);
    let share=select(1.,.5,back>most)*select(1.,.5,front<0.);
    let n=wisps(off/r*5.+3.);
    let edge=smoothstep(.6,.96,b)*smoothstep(1.,.97,b);
    // Strongest at the rim, and out from the middle.
    let way=off/max(length(off),1e-3);
    *bend+=vec2f(dot(way,cam.right.xyz),-dot(way,cam.up.xyz))*edge*power*share*.05*min(1.,r/max(mid,1.)*2.);
    let thin=(path*path*2.2+.02)*(.25+1.5*n*n)*power*share;
    let sun=select(.25,1.,zone(c[0].xyz).y==0.);
    return vec4f(c[3].rgb*(vec3f(.12)+vec3f(1.5,1.6,1.75)*sun)*thin,min(thin*.1,.3));
}
fn fog_ray(p:vec2f)->vec3f{
    let seen=helmet((2.*p-cam.frame.xy)/cam.frame.y);
    return normalize(cam.forward.xyz+cam.forward.w*(seen.x*cam.right.xyz-seen.y*cam.up.xyz));
}
// Which of them are anywhere in this square of 8 by 8 looks, a bit for each. Most are not.
const MASKS=(CLOUD_COUNT+31u)/32u;
var<workgroup> here_:array<atomic<u32>,MASKS>;
fn sift(square:vec2u,own:u32){
    let lo=vec2f(square*16u);let axis=fog_ray(lo+8.);
    var low=1.;
    for(var k=0u;k<4u;k++){low=min(low,dot(axis,fog_ray(lo+vec2f(vec2u(k&1u,k>>1u))*18.-1.)));}
    let wide=acos(clamp(low,-1.,1.));
    for(var k=own;k<min(u32(airs[0].x),CLOUD_COUNT);k+=64u){
        let at=CLOUDS_AT+4u*k;let ball=around(airs[at],airs[at+1u],airs[at+2u]);
        let to=ball.xyz-cam.eye.xyz;let far=length(to);
        if(far<=ball.w||acos(clamp(dot(to/far,axis),-1.,1.))<wide+asin(min(ball.w/far,1.))){atomicOr(&here_[k/32u],1u<<(k%32u));}
    }
}
@compute @workgroup_size(8,8)
fn fog(@builtin(global_invocation_id) half_:vec3u,@builtin(workgroup_id) square:vec3u,@builtin(local_invocation_index) own:u32){
    sift(square.xy,own);
    workgroupBarrier();
    let wide=fog_width();
    let id=min(half_.xy*2u,vec2u(cam.frame.xy)-1u);
    // A row too many would end up where it says whether there is anything.
    if(half_.x>=wide||half_.y>=(u32(cam.frame.y)+1u)/2u){return;}
    let i=index(id);let out=2u*(half_.x+half_.y*wide);
    // The last one of all says whether there is anything.
    if(all(half_.xy==vec2u(0u))){fogs[arrayLength(&fogs)-1u]=vec4f(airs[0].x);}
    if(airs[0].x==0.){fogs[out]=vec4f(0.,0.,0.,1.);fogs[out+1u]=vec4f(0.,0.,1e6,1e6);return;}
    seed=hash(half_.x*1973u+half_.y*9277u);
    uv=(2.*(vec2f(id)+1.)-cam.frame.xy)/cam.frame.y;
    var o=cam.eye.xyz;var d=fog_ray(vec2f(id)+1.);var elsewhere=false;
    var far=how_far(kept[i]);
    // Soot is on the ship, and not on people and things.
    var hull=(kept[i].z&65535u)!=0u&&(kept[i].z>>16u)==0u;
    // A screen with a picture of elsewhere.
    if((kept[i].w&(1u<<13u))!=0u){
        let c=kept[seldom(i)+4u];let from_=bitcast<vec3f>(c.xyz);
        if(unpack2x16float(kept[seldom(i)+5u].w).y>=8.){far=1e6;}
        else if(distance(from_,o)>.01){o=from_;d=unfold(c.w);hull=false;elsewhere=true;}
    }
    var sum=vec3f(0);var clear=1.;var bend=vec2f(0);var first=1e6;
    let count=min(u32(airs[0].x),CLOUD_COUNT);
    // The nearest is the lowest bit.
    var word=0u;var bits=0u;var next=0u;
    loop{
        while(bits==0u&&word*32u<count){
            bits=atomicLoad(&here_[word]);
            if(elsewhere){bits=0xffffffffu>>(32u-min(count-word*32u,32u));}
            next=word*32u;word++;
        }
        if(bits==0u){break;}
        let k=next+firstTrailingBit(bits);bits&=bits-1u;
        let at=CLOUDS_AT+4u*k;
        var c=array<vec4f,4>(airs[at],airs[at+1u],airs[at+2u],airs[at+3u]);
        let kind=u32(c[1].x);
        var one:vec4f;
        switch kind{
            case 0u:{one=puff(c,o,d,far);}
            case 1u:{one=shell(c,o,d,far,&bend);}
            case 4u:{one=flames(c,o,d,far);}
            case 5u:{one=select(vec4f(0),soot(c,o,d,far),hull);}
            case 6u:{one=comet(c,o,d,far);}
            default:{one=plume(c,o,d,far);}
        }
        if(one.a<=0.&&all(one.rgb<=vec3f(0))){continue;}
        first=min(first,max(0.,dot(c[0].xyz-o,d)));
        sum+=clear*one.rgb;clear*=1.-one.a;
        if(clear<.02){break;}
    }
    fogs[out]=vec4f(sum,clear);
    fogs[out+1u]=vec4f(bend,first,far);
}
