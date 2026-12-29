// Shapes of the interface, one for each instance. See quads.rs.
@group(0) @binding(0) var<uniform> size:vec4f; // of the picture, in pixels
@group(0) @binding(1) var letters:texture_2d<f32>;
@group(0) @binding(2) var even:sampler;
@group(0) @binding(3) var charts:texture_2d_array<f32>;
struct Shape{@location(0) area:vec4f,@location(1) a:vec4f,@location(2) b:vec4f,@location(3) color:vec4f}
struct Out{@builtin(position) at:vec4f,@location(0) p:vec2f,@location(1) @interpolate(flat) area:vec4f,
    @location(2) @interpolate(flat) a:vec4f,@location(3) @interpolate(flat) b:vec4f,@location(4) @interpolate(flat) color:vec4f}
@vertex fn vs(@builtin(vertex_index) i:u32,s:Shape)->Out{
    let q=vec2f(f32(i&1u),f32(i>>1u));
    let p=mix(s.area.xy,s.area.zw,q);
    return Out(vec4f(p/size.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),p,s.area,s.a,s.b,s.color);
}
// How far p is outside of a box with round corners.
fn away(p:vec2f,b:vec4f,round:f32)->f32{
    let r=min(round,min(b.z,b.w)*.5);
    let q=abs(p-b.xy-b.zw*.5)-b.zw*.5+r;
    return length(max(q,vec2f(0)))+min(max(q.x,q.y),0.)-r;
}
// A picture of 4 bits a dot: how bright, and whether it is in the second color.
fn chart(p:vec2f,layer:i32,cold:vec3f,hot:vec3f)->vec4f{
    let i=vec2i(floor(p-.5));let f=fract(p-.5);
    var sum=vec4f(0);
    for(var k=0;k<4;k++){
        let o=vec2i(k&1,k>>1u);
        let v=u32(round(textureLoad(charts,clamp(i+o,vec2i(0),vec2i(767,575)),layer,0).r*255.));
        let w=mix(1.-f,f,vec2f(o));let l=f32(v&7u)/7.;
        sum+=vec4f(select(cold,hot,v>7u),1.)*l*l*w.x*w.y;
    }
    return vec4f(sum.rgb/max(sum.a,1e-4),sum.a);
}
@fragment fn fs(v:Out)->@location(0) vec4f{
    let kind=u32(v.b.w);
    // Asked for by all, as the rules want.
    let ink=textureSampleLevel(letters,even,v.a.xy+(v.p-v.area.xy)*v.a.z,0.).r;
    var color=v.color;var d=0.;
    switch kind{
        case 1u:{
            let e=v.a.zw-v.a.xy;
            let t=clamp(dot(v.p-v.a.xy,e)/max(dot(e,e),1e-6),0.,1.);
            d=length(v.p-v.a.xy-t*e)-v.b.x*.5;
        }
        case 2u:{
            // Part of a ring. Turns go clockwise from the top.
            let q=v.p-v.a.xy;
            var t=fract(atan2(q.x,-q.y)/6.2831853);
            if(t<v.b.x-1e-3){t+=1.;}
            d=abs(length(q)-v.a.z)-v.a.w*.5;
            if(t<v.b.x||t>v.b.y){d=1.;}
        }
        case 3u:{color.a*=ink;d=-1.;}
        case 4u:{
            // Thin lines across, a share of each step.
            d=select(1.,-1.,fract((v.p.y-v.area.y)/v.a.x)<v.a.y);
        }
        case 5u:{
            let c=chart((v.p-v.area.xy)/(v.area.zw-v.area.xy)*vec2f(768.,576.),i32(v.b.x),v.color.rgb,v.a.rgb);
            color=c;d=-1.;
        }
        default:{
            d=away(v.p,v.a,v.b.x);
            if(v.b.y>0.){d=max(d,-d-v.b.y);}
        }
    }
    color.a*=clamp(.5-d,0.,1.);
    if(SRGB_TARGET){color=vec4f(select(color.rgb/12.92,pow((color.rgb+.055)/1.055,vec3f(2.4)),color.rgb>vec3f(.04045)),color.a);}
    return color;
}
