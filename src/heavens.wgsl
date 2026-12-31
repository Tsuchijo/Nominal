// Draws space.wgsl all over a picture, and a ship made of light. See heavens.rs.
struct Look{eye:vec4f,right:vec4f,up:vec4f,ahead:vec4f, // half the height of the view is in ahead.w
    size:vec4f,rows:array<vec4f,78>,
    ship_x:vec4f,ship_y:vec4f,ship_z:vec4f,ship_at:vec4f,tint:vec4f}
@group(0) @binding(0) var<uniform> look:Look;
fn space_row(i:u32)->vec4f{return look.rows[i];}
fn finished(c:vec3f)->vec4f{
    var x=clamp(c,vec3f(0.),vec3f(1.));
    if(SRGB_TARGET){x=select(x/12.92,pow((x+.055)/1.055,vec3f(2.4)),x>vec3f(.04045));}
    return vec4f(x,1.);
}
struct Sky{@builtin(position) at:vec4f,@location(0) q:vec2f}
@vertex fn sky_vs(@builtin(vertex_index) i:u32)->Sky{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u))*2.-1.;
    return Sky(vec4f(p,0.,1.),p);
}
@fragment fn sky_fs(v:Sky)->@location(0) vec4f{
    let k=look.ahead.w;let q=v.q*vec2f(look.size.x/look.size.y,1.)*k;
    let d=normalize(look.ahead.xyz+look.right.xyz*q.x+look.up.xyz*q.y);
    let grain=(sp_h(vec3i(vec2i(v.at.xy),5))-.5)/170.;
    return finished(space(look.eye.xyz,d,2.*k/look.size.y)+grain);
}
struct Ghost{@builtin(position) at:vec4f,@location(0) p:vec3f,@location(1) @interpolate(flat) n:vec3f,@location(2) @interpolate(flat) ink:vec4f}
@vertex fn ghost_vs(@builtin(vertex_index) i:u32,@location(0) face:vec4f,@location(1) size:vec4f,@location(2) ink:vec4f)->Ghost{
    // One side of a box: its corner in cells and which way it faces, and how large it is.
    let s=vec2f(f32(i&1u),f32(i>>1u));let way=u32(face.w);let k=way/2u;let g=f32(way%2u);
    var p=vec3f(g,s.x,s.y);var n=vec3f(g*2.-1.,0.,0.);
    if(k==1u){p=vec3f(s.x,g,s.y);n=n.yxz;}
    if(k==2u){p=vec3f(s.x,s.y,g);n=n.yzx;}
    let axes=mat3x3f(look.ship_x.xyz,look.ship_y.xyz,look.ship_z.xyz);
    let w=look.ship_at.xyz+axes*(face.xyz+p*size.xyz);
    let r=w-look.eye.xyz;let z=dot(r,look.ahead.xyz);let h=look.ahead.w;
    let at=vec4f(dot(r,look.right.xyz)/h*look.size.y/look.size.x,dot(r,look.up.xyz)/h,z*.5,z);
    return Ghost(at,w,normalize(axes*n),ink);
}
// All of it adds up. What has a color of its own is even, and the rest shows its edges.
@fragment fn ghost_fs(v:Ghost)->@location(0) vec4f{
    if(v.ink.a>0.){return vec4f(v.ink.rgb*v.ink.a,0.);}
    let e=normalize(look.eye.xyz-v.p);let g=1.-abs(dot(v.n,e));
    return vec4f(look.tint.rgb*(.013+.085*g*g),0.);
}
