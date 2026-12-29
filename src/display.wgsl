struct View {rows:array<vec4f,17>,frame:vec4f}
@group(0) @binding(0) var<uniform> cam:View;
@group(0) @binding(1) var<storage,read> pixels:array<u32>;
// The letters of the visor, drawn here so that they are as sharp as the window is,
// however few pixels the view has.
LETTERS
struct Output { @builtin(position) p:vec4f, @location(0) uv:vec2f }
@vertex fn vs(@builtin(vertex_index) i:u32)->Output{
 let q=vec2f(f32((i<<1u)&2u),f32(i&2u));
 return Output(vec4f(q*2.-1.,0.,1.),vec2f(q.x,1.-q.y));
}
@fragment fn fs(in:Output)->@location(0) vec4f{
 let p=vec2u(clamp(in.uv*cam.frame.xy,vec2f(0),cam.frame.xy-1.));
 var rgb=unpack4x8unorm(pixels[p.y*u32(cam.frame.x)+p.x]).rgb;
 let size=round(1./abs(vec2f(dpdx(in.uv.x),dpdy(in.uv.y))));
 rgb=overlay(clamp(in.uv*size,vec2f(0),size-.5),size,rgb);
 if(SRGB_TARGET){rgb=select(rgb/12.92,pow((rgb+.055)/1.055,vec3f(2.4)),rgb>vec3f(.04045));}
 return vec4f(rgb,1.);
}
