// Draws the text of screens and switches again, for each pixel of the window. trace.wgsl
// has left a mark where one is seen, with the light on it that comes from elsewhere.
@group(0) @binding(5) var<storage,read> aux:array<vec4f>;
@group(0) @binding(6) var<storage,read> shapes:array<u32>;
@group(0) @binding(7) var sheets:texture_2d_array<f32>;
@group(0) @binding(8) var even:sampler;
@group(0) @binding(9) var<uniform> handles:Handles;
struct Pane{corner:vec3f,across:vec3f,down:vec3f,size:vec2f,off:f32}
fn sight(p:vec2f)->vec3f{
    let uv=helmet((2.*p-screen)/screen.y);
    return normalize(cam.forward.xyz+cam.forward.w*(uv.x*cam.right.xyz-uv.y*cam.up.xyz));
}
// Place on the glass, as from bulge().
fn on_glass(g:Pane,d:vec3f)->vec2f{
    let out=cross(g.down,g.across);
    let face=dot(d,out);
    let r=cam.eye.xyz+d*((dot(g.corner-cam.eye.xyz,out)+g.off)/face)-g.corner;
    let lean=vec2f(dot(d,g.across),dot(d,g.down))/max(.1,abs(face));
    return bulge(vec2f(dot(r,g.across),dot(r,g.down)),lean,g.size);
}
fn page(k:u32,uv:vec2f)->vec4f{
    return vec4f(glowing(textureSampleLevel(sheets,even,uv/vec2f(32.,24.),i32(k),0.).rgb),1.);
}
fn shape(c:u32,p:vec2u)->f32{
    let q=min(p,vec2u(LETTER-1u));
    return f32(shapes[c*LETTER*LETTER+q.y*LETTER+q.x])/255.;
}
// What a screen shows at a place in cells, if that is drawn here.
fn shown(id:u32,at:vec2f)->vec4f{
    if(id<20u){
        let m=u32(cam.panels[3u*(id-1u)].w);
        let own=cam.panels[3u*(id-1u)+1u].w;
        return page(select(select(m-15u,m-22u,m>=26u),10u+u32((own-13816.)/768.+.01),own>0.),at);
    }
    if(id==27u){
        // Over the picture of outside, with what is written there and nothing in between.
        let t=textureSampleLevel(sheets,even,at/vec2f(32.,24.),4,0.);
        return vec4f(glowing(t.rgb/max(t.a,1e-3)),t.a);
    }
    let i=5u*(id-20u);
    let state=cam.monitors[i].w;
    let q=at*select(1.,.5,state%8.>4.);
    if(q.y<1.&&q.x<40.){
        let word=ui[10464u+(id-20u)*40u+u32(q.x)];
        if(word!=0u){
            let c=max(word&127u,32u)-32u;
            let g=shape_at(fract(q));let a=vec2u(g);let f=fract(g);
            let ink=mix(mix(shape(c,a),shape(c,a+vec2u(1u,0u)),f.x),mix(shape(c,a+vec2u(0u,1u)),shape(c,a+vec2u(1u,1u)),f.x),f.y);
            return vec4f(named(ink,word/256u),1.);
        }
    }
    if(state<=8.){return vec4f(0.);}
    let tall=cam.monitors[i+2u].w-2.;
    let p=vec2f(at.x-.5*(cam.monitors[i+1u].w-tall*4./3.),at.y-2.)*24./tall;
    if(any(p<vec2f(0))||p.x>=32.||p.y>=24.){return vec4f(0.);}
    return page(6u+u32(state)/8u-1u,p);
}
@group(0) @binding(10) var<storage,read> fogs:array<vec4f>;
fn sharpen(p:vec2f,i:vec2u,rgb:vec3f)->vec3f{
    let c=sharper(p,i,rgb);
    if(all(c==rgb)){return rgb;}
    // Smoke in front of a screen.
    let f=fogs[2u*(i.x/2u+i.y/2u*((u32(cam.frame.x)+1u)/2u))];
    if(f.a>.99){return c;}
    return mix(rgb,c,f.a);
}
// What a broken tube makes of its picture. `at` is in cells.
fn fried(c0:vec3f,at:vec2f,size:vec2f,harm:vec3f,soft:f32)->vec3f{
    let bad=harm.x;let time=leaks.info.y;let live=bad<.995;
    let off=at-harm.yz*size;let far=length(off);let way=atan2(off.y,off.x);
    var c=c0;
    if(live){
        // The colors land in the wrong place around the break, in rings.
        let ring=.5+.5*sin(far*(1.1-.5*bad)+2.*sin(way*2.+bad*9.));
        let wrong=dot(c,vec3f(.4,.5,.1))*mix(vec3f(1.5,.25,1.3),vec3f(.25,1.5,.7),ring)+mix(vec3f(.26,.02,.24),vec3f(.02,.2,.13),ring)*(.35+bad);
        c=mix(c,wrong,exp(-far/(2.+12.*bad))*min(1.,.45+bad));
        // Rows that get nothing, and snow.
        let row=floor(at.y*3.);
        c*=1.-.85*step(roll(row*3.1+floor(time*2.)),bad*bad*.35);
        let speck=roll(dot(floor(at*7.),vec2f(1.,57.3))+floor(time*30.)*.37);
        let band=.3+.7*step(roll(floor(at.y*.5)+floor(time*7.)*5.),bad*.6);
        c+=vec3f(.9,.8,.62)*speck*speck*speck*bad*.5*band;
        // The beam sticks at the height of the break.
        c+=vec3f(1.,.75,.35)*exp(-abs(off.y)*5.)*bad*(.75+.4*roll(floor(time*19.)));
        // All of it dims for a moment.
        c*=1.-bad*.65*step(roll(floor(time*13.)+.5),bad*.22);
        let burn=.8+4.*bad+.7*sin(way*3.+bad*20.)*bad;
        c*=smoothstep(burn*.55,burn+.6,far);
    }
    // Cracks run out from it.
    for(var k=0;k<9;k++){
        let n=f32(k)+floor(harm.y*63.)*3.+floor(harm.z*63.)*11.;
        if(f32(k)>=3.+7.*bad){break;}
        let a=(f32(k)+.8*roll(n))*6.2831853/min(9.,3.+7.*bad);
        let ray=vec2f(cos(a),sin(a));
        let along=dot(off,ray);let reach=2.+(4.+26.*bad)*(.35+.65*roll(n+31.));
        if(along<0.||along>reach){continue;}
        let bend=(abs(fract(along*.21+roll(n+5.))-.5)-.25)*min(along,3.)*.5;
        let gap=abs(dot(off,vec2f(-ray.y,ray.x))-bend);
        let wide=max(.05*(1.-along/reach)+.02,soft*.5);
        c=mix(c,c*.3+vec3f(.23,.24,.25),(1.-smoothstep(wide,wide+max(soft,.05),gap))*min(1.,.1/wide));
    }
    return max(c,vec3f(0.));
}
fn sharper(p:vec2f,i:vec2u,rgb:vec3f)->vec3f{
    let k=i.x+i.y*u32(cam.frame.x);
    if((pixels[k]&(1u<<24u))==0u){return rgb;}
    let note=aux[k];
    if(note.x>=0.){return rgb;}
    let id=u32(-note.x);
    let d=sight(p);
    if(id>=200u){
        // The badge or the tag of somebody.
        let j=(id-200u)/2u;let tag=id%2u==1u;
        let info=handles.people[j].info;let eyes=handles.people[j].eyes;
        let q=handles.people[j].parts[4u];let back=vec4f(-q.xyz,q.w);
        let e=onto(spun(back,cam.eye.xyz-eyes.xyz),plate(tag,info.z>.5,info.w));
        let ray=along_plate(spun(back,d));
        let t=-e.z/ray.z;
        let wide=2.*cam.forward.w/screen.y*t/max(.3,abs(ray.z));
        let ink=printed((e+ray*t).xy,tag,sort_of(u32(info.y)%16u),handles.people[j].name,eyes.w,wide);
        return mix(rgb,grade(i,note.yzw),ink);
    }
    if(id>=100u){
        let w=handles.list[id-100u];
        let out=cross(w.right.xyz,w.up.xyz);
        let to=cam.eye.xyz-w.at.xyz;
        let face=dot(d,out);
        let t=(select(.3,key_top(w),w.at.w>5.5)-dot(to,out))/face;
        let r=to+d*t;
        // A pixel there, seen from the side.
        let wide=2.*cam.forward.w/screen.y*t/max(.3,abs(face));
        let ink=inked(vec2f(dot(r,w.right.xyz),dot(r,w.up.xyz)),w,wide);
        return mix(rgb,grade(i,note.yzw),ink);
    }
    let off=fract(-note.x)/.22-2.;
    var g:Pane;
    // From 40 on nothing is written, and only the damage is left to draw.
    let bare=id>=40u;var harm=vec3f(0);
    if(id<20u||id>=50u){
        let j=3u*(id-select(1u,50u,bare));
        harm=harm_of(cam.panels[j].w);
        g=Pane(cam.panels[j].xyz,cam.panels[j+1u].xyz,cam.panels[j+2u].xyz,pane_size(cam.panels[j+2u].w),off);
    }else{
        let j=5u*(id-select(20u,40u,bare));
        harm=harm_of(cam.monitors[j].w);
        g=Pane(cam.monitors[j].xyz,cam.monitors[j+1u].xyz,cam.monitors[j+2u].xyz,vec2f(cam.monitors[j+1u].w,cam.monitors[j+2u].w),off);
    }
    let q=on_glass(g,d);
    // Several looks for each pixel, where one covers more than a dot of the page.
    let across=bow(on_glass(g,sight(p+vec2f(1.,0.))))-bow(q);
    let down=bow(on_glass(g,sight(p+vec2f(0.,1.))))-bow(q);
    let dots=max(length(across*g.size),length(down*g.size))*20.;
    var c=rgb;
    if(!bare){c=typed(id,g,q,across,down,dots,harm,note,f32(pixels[k]>>25u)/127.,i,rgb);}
    let flat_=bow(q);
    if(harm.x<=0.||max(abs(flat_.x),abs(flat_.y))>1.){return c;}
    return fried(c,(flat_+1.)*.5*g.size,g.size,harm,dots/40.);
}
// The page of a screen, as it comes through its glass.
fn typed(id:u32,g:Pane,q:vec2f,across:vec2f,down:vec2f,dots:f32,harm:vec3f,note:vec4f,glow:f32,i:vec2u,rgb:vec3f)->vec3f{
    let n=clamp(i32(ceil(dots*.7)),1,4);
    var sum=vec3f(0);var much=0.;
    for(var a=0;a<n;a++){for(var b=0;b<n;b++){
        let c=bow(q)+across*((f32(a)+.5)/f32(n)-.5)+down*((f32(b)+.5)/f32(n)-.5);
        if(max(abs(c.x),abs(c.y))>1.){sum+=RIM;much+=1.;continue;}
        let at=askew(clamp((c+1.)*.5*g.size,vec2f(.001),g.size-.001),g.size,harm,leaks.info.y);
        let one=shown(id,clamp(at,vec2f(.001),g.size-.001));
        // Off the end of a name, where the picture of a camera goes on.
        if(id==27u){sum+=one.rgb*one.a;much+=one.a;continue;}
        if(one.a==0.){return rgb;}
        sum+=one.rgb;much+=1.;
    }}
    if(much<=.002){return rgb;}
    let light=sum/much*shadowed(q)+note.yzw+glow*glow*.1*vec3f(1.5,.85,.2);
    return mix(rgb,grade(i,light),min(1.,much/f32(n*n)));
}
fn overlay(p:vec2f,rgb:vec3f)->vec3f{return rgb;}
