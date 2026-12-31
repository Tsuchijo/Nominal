// Clouds, shock waves, jets of air and flames: everything in space that has no surface.
// It goes after trace.wgsl. One look for every four pixels, which resolve.wgsl lays over
// the picture. fx.rs has the same numbers.
@group(0) @binding(18) var<storage,read> airs:array<vec4f>;
// Light and how much gets through, then which way the picture behind is bent, how far
// off the first of it is, and how far the picture itself.
@group(0) @binding(19) var<storage,read_write> fogs:array<vec4f>;
const CLOUDS_AT=9u;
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
@compute @workgroup_size(8,8)
fn fog(@builtin(global_invocation_id) half_:vec3u){
    let wide=fog_width();
    let id=min(half_.xy*2u,vec2u(cam.frame.xy)-1u);
    if(half_.x>=wide||half_.y*2u>=u32(cam.frame.y)+1u){return;}
    let i=index(id);let out=2u*(half_.x+half_.y*wide);
    // The last one of all says whether there is anything.
    if(all(half_.xy==vec2u(0u))){fogs[arrayLength(&fogs)-1u]=vec4f(airs[0].x);}
    if(airs[0].x==0.){fogs[out]=vec4f(0.,0.,0.,1.);fogs[out+1u]=vec4f(0.,0.,1e6,1e6);return;}
    seed=hash(half_.x*1973u+half_.y*9277u);
    uv=(2.*(vec2f(id)+1.)-cam.frame.xy)/cam.frame.y;
    let seen=helmet(uv);
    var o=cam.eye.xyz;
    var d=normalize(cam.forward.xyz+cam.forward.w*(seen.x*cam.right.xyz-seen.y*cam.up.xyz));
    var far=how_far(kept[i]);
    // A screen with a picture of elsewhere.
    if((kept[i].w&(1u<<13u))!=0u){
        let c=kept[seldom(i)+4u];let from_=bitcast<vec3f>(c.xyz);
        if(distance(from_,o)>.01){o=from_;d=unfold(c.w);}
    }
    var sum=vec3f(0);var clear=1.;var bend=vec2f(0);var first=1e6;
    for(var k=0u;k<u32(airs[0].x);k++){
        let at=CLOUDS_AT+4u*k;
        var c=array<vec4f,4>(airs[at],airs[at+1u],airs[at+2u],airs[at+3u]);
        let kind=u32(c[1].x);
        var one:vec4f;
        switch kind{
            case 0u:{one=puff(c,o,d,far);}
            case 1u:{one=shell(c,o,d,far,&bend);}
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
