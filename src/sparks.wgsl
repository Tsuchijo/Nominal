// Streaks of light over the picture, one quad for each, in pixels of the window. The
// renderer puts the structs of trace.wgsl and visor.wgsl in front. See fx.rs.
@group(0) @binding(0) var<uniform> cam:View;
@group(0) @binding(1) var<uniform> window:vec4f;
@group(0) @binding(2) var<storage,read> kept:array<vec4u>;
@group(0) @binding(3) var<storage,read> fogs:array<vec4f>;
// Ends in cells, with the width and how soft it is, and then its color.
struct Streak{@location(0) a:vec4f,@location(1) b:vec4f,@location(2) color:vec4f}
struct Out{@builtin(position) at:vec4f,@location(0) p:vec2f,@location(1) @interpolate(flat) ends:vec4f,
    @location(2) @interpolate(flat) look:vec4f,@location(3) @interpolate(flat) color:vec4f,
    @location(4) @interpolate(flat) screen:u32}
// From what is seen there to the place in the view: helmet() the other way around.
fn placed(p:vec3f)->vec2f{
    let s=vec2f(dot(p,cam.right.xyz),-dot(p,cam.up.xyz))/(dot(p,cam.forward.xyz)*cam.forward.w);
    var q=s;
    for(var k=0;k<4;k++){
        let out=max(length(q/vec2f(1.7777778,1.))-.45,0.)/.55;
        q=s/(1.+cam.up.w*out*out);
    }
    return q;
}
fn spin(q:vec4f,v:vec3f)->vec3f{let t=2.*cross(q.xyz,v);return v+q.w*t+cross(q.xyz,t);}
// Every four corners are one look at all of it: first by eye, and then by the camera of
// each screen, laid out on that screen.
@vertex fn vs(@builtin(vertex_index) corner:u32,s:Streak)->Out{
    let i=corner&3u;let through=corner>>2u;
    var out:Out;
    out.at=vec4f(2.,2.,0.,1.);out.screen=through;
    let row=5u*(max(through,1u)-1u);
    let watch=cam.monitors[row+3u];
    let back=cam.monitors[row+4u]*vec4f(-1.,-1.,-1.,1.);
    var a=s.a.xyz-cam.eye.xyz;var b=s.b.xyz-cam.eye.xyz;
    var za=dot(a,cam.forward.xyz);var zb=dot(b,cam.forward.xyz);
    if(through>0u){
        a=spin(back,s.a.xyz-watch.xyz);b=spin(back,s.b.xyz-watch.xyz);
        za=-a.z;zb=-b.z;
    }
    let least=1.5;
    if(za<least&&zb<least){return out;}
    if(za<least){a=mix(b,a,(zb-least)/(zb-za));za=least;}
    if(zb<least){b=mix(a,b,(za-least)/(za-zb));zb=least;}
    var p:vec2f;var q:vec2f;
    var real=s.a.w/(min(za,zb)*cam.forward.w);
    if(through>0u){
        let across=cam.monitors[row+1u];let down=cam.monitors[row+2u];
        let from_=cam.monitors[row].xyz-cam.eye.xyz;
        let tall=down.w;
        let qa=(a.xy/(za*watch.w)*vec2f(1.,-1.)*tall+vec2f(across.w,tall))*.5;
        let qb=(b.xy/(zb*watch.w)*vec2f(1.,-1.)*tall+vec2f(across.w,tall))*.5;
        // Nothing of it on this screen.
        if(max(qa.x,qb.x)<-2.||max(qa.y,qb.y)<-2.||min(qa.x,qb.x)>across.w+2.||min(qa.y,qb.y)>tall+2.){return out;}
        let far=dot(from_+.5*(across.xyz*across.w+down.xyz*tall),cam.forward.xyz);
        if(far<1.){return out;}
        let wa=from_+across.xyz*clamp(qa.x,-20.,across.w+20.)+down.xyz*clamp(qa.y,-20.,tall+20.);
        let wb=from_+across.xyz*clamp(qb.x,-20.,across.w+20.)+down.xyz*clamp(qb.y,-20.,tall+20.);
        if(dot(wa,cam.forward.xyz)<1.||dot(wb,cam.forward.xyz)<1.){return out;}
        p=placed(wa);q=placed(wb);
        real=s.a.w/(min(za,zb)*watch.w)*tall*.5/(far*cam.forward.w);
    }else{p=placed(a);q=placed(b);}
    let soft=s.b.w>.5;
    // Never thinner than about a pixel, but dimmer then.
    let pixel=2./window.y;
    let wide=max(real*.5,pixel*select(.8,1.,soft));
    var light=clamp(real*.5/wide,.16,1.);
    if(soft){light=light*light;}
    // How far around it there is something to draw.
    let reach=wide*select(4.5,2.6,soft);
    var way=q-p;let long=length(way);
    way=select(vec2f(1.,0.),way/max(long,1e-6),long>1e-5);
    let side=vec2f(-way.y,way.x);
    let e=vec2f(f32(i&1u),f32(i>>1u));
    let at=mix(p-way*reach,q+way*reach,e.x)+side*reach*(e.y*2.-1.);
    out.at=vec4f(at.x*window.y/window.x,-at.y,0.,1.);
    out.p=at;out.ends=vec4f(p,q);out.look=vec4f(wide,1./length(a),1./length(b),s.b.w);out.color=vec4f(s.color.rgb*light,s.a.w);
    return out;
}
@fragment fn fs(v:Out)->@location(0) vec4f{
    let e=v.ends.zw-v.ends.xy;let q=v.p-v.ends.xy;
    let t=clamp(dot(q,e)/max(dot(e,e),1e-9),0.,1.);
    let r=length(q-e*t)/v.look.x;
    let far=1./mix(v.look.y,v.look.z,t);
    // Behind something?
    let size=cam.frame.xy;
    let i=vec2u(clamp((vec2f(v.p.x*window.y/window.x,v.p.y)*.5+.5)*size,vec2f(0),size-1.));
    let own=i.x+i.y*u32(size.x);let k=own;
    let depth=select(bitcast<f32>(kept[k].x),1e6,(kept[k].z&65535u)==0u);
    let soft=v.look.w>.5;
    let there=clamp((depth-far)/select(1.5,v.color.w*.4+2.,soft)+1.,0.,1.);
    if(there<=0.){discard;}
    // Only where this pixel is seen from the same place.
    var from_=cam.eye.xyz;
    if((kept[k].w&(1u<<13u))!=0u&&unpack2x16float(kept[u32(size.x)*u32(size.y)*2u+own*4u+3u].w).y<8.){from_=bitcast<vec3f>(kept[u32(size.x)*u32(size.y)*2u+own*4u+2u].xyz);}
    let there_=select(cam.eye.xyz,cam.monitors[5u*(max(v.screen,1u)-1u)+3u].xyz,v.screen>0u);
    // And not on the rim of a screen.
    if(distance(from_,there_)>.05||(v.screen>0u&&((kept[k].w>>9u)&3u)==2u)){discard;}
    var light=0.;var white=0.;
    if(soft){
        light=exp(-r*r*3.2)+.16*exp(-r*1.8)*(1.-smoothstep(1.6,2.6,r));
        white=exp(-r*r*14.)*1.5;
    }else{
        // Brighter at the front, where it is now.
        light=(exp(-r*r)+.09*exp(-r*.9)*(1.-smoothstep(3.,4.5,r)))*(1.-.75*t);
        white=exp(-r*r*3.)*.35*(1.-t);
    }
    var c=(v.color.rgb*light+vec3f(dot(v.color.rgb,vec3f(.3,.5,.2)))*white)*there;
    // Smoke in front of it.
    let f=(i.x/2u+i.y/2u*((u32(size.x)+1u)/2u))*2u;
    if(fogs[f+1u].z<far){c*=.25+.75*fogs[f].a;}
    // Bright on bright gets whiter, not flat.
    c=1.-exp(-c*1.2);
    if(SRGB_TARGET){c=c*c;}
    return vec4f(c,1.);
}
