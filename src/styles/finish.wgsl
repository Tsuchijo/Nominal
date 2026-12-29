// Grading of the cassette look.
@group(0) @binding(3) var<storage,read> aux:array<vec4f>;
fn raw(p:vec2i)->vec4f{
    let q=clamp(p,vec2i(0),vec2i(cam.frame.xy)-1);
    return aux[u32(q.x)+u32(q.y)*u32(cam.frame.x)];
}
// Evened out, so that a bright side of an edge does not win.
fn tame(c:vec3f)->vec3f{return c/(1.+max(c.r,max(c.g,c.b)));}
fn between(p:vec2f)->vec3f{
    let q=clamp(p-.5,vec2f(0),cam.frame.xy-2.);let i=vec2u(q);let f=fract(q);
    let w=u32(cam.frame.x);let k=i.x+i.y*w;let e=cam.sun.w;
    return mix(mix(tame(history[k].rgb*e),tame(history[k+1u].rgb*e),f.x),mix(tame(history[k+w].rgb*e),tame(history[k+w+1u].rgb*e),f.x),f.y);
}
fn bright(c:vec3f)->f32{return sqrt(dot(c,vec3f(.3,.6,.1)));}
// Takes the teeth off edges while the view moves. Once it is still, many looks at
// slightly different places do that better.
fn smoother(p:vec2u,x:vec3f)->vec3f{
    let much=1./(1.+.4*cam.frame.z);
    if(much<.06||any(p<vec2u(2))||any(p>=vec2u(cam.frame.xy)-3)){return x;}
    // Not on glass, where the letters are.
    let i=vec2i(p);
    if(max(raw(i).x,max(max(raw(i+vec2i(1,0)).x,raw(i-vec2i(1,0)).x),max(raw(i+vec2i(0,1)).x,raw(i-vec2i(0,1)).x)))<=0.){return x;}
    let c=vec2f(p)+.5;let mid=tame(x);
    let nw=bright(between(c+vec2f(-1.,-1.)));let ne=bright(between(c+vec2f(1.,-1.)));
    let sw=bright(between(c+vec2f(-1.,1.)));let se=bright(between(c+vec2f(1.,1.)));
    let m=bright(mid);
    let lo=min(m,min(min(nw,ne),min(sw,se)));let hi=max(m,max(max(nw,ne),max(sw,se)));
    if(hi-lo<max(.035,hi*.1)){return x;}
    var way=vec2f((sw+se)-(nw+ne),(nw+sw)-(ne+se));
    way=clamp(way/(min(abs(way.x),abs(way.y))+max((nw+ne+sw+se)*.03,.008)),vec2f(-8.),vec2f(8.));
    let a=.5*(between(c-way*.1667)+between(c+way*.1667));
    let b=.5*a+.25*(between(c-way*.5)+between(c+way*.5));
    let lb=bright(b);
    let t=mix(mid,select(b,a,lb<lo||lb>hi),much);
    return t/max(1.-max(t.r,max(t.g,t.b)),.002);
}
fn finish(p:vec2u,x:vec3f)->vec3f{return grade(p,smoother(p,x));}
