//! Puts together the shaders of a look. trace.wgsl and resolve.wgsl stay as they
//! are, and the parts the cassette look has of its own are swapped in here, so both keep
//! working for the usual one.
use nominal::dress::{look, Look};
/// Letters on the screens at the helm, and the sizes of what paint.rs hands over.
pub const LETTER: usize = 24;
pub const PAGE_W: usize = 640;
pub const PAGE_H: usize = 480;
pub const PAGES: usize = 10;
pub const PAGE_WORDS: usize = PAGES * PAGE_W * PAGE_H + 96 * LETTER * LETTER;
pub fn styled() -> bool {
    look() != Look::Classic
}
/// With NOMINAL_STYLES set to a folder, files there go before the ones built in.
fn file(name: &str, built_in: &str) -> String {
    let dir = std::env::var_os("NOMINAL_STYLES").map(std::path::PathBuf::from);
    dir.and_then(|d| std::fs::read_to_string(d.join(name)).ok())
        .unwrap_or_else(|| built_in.to_owned())
}
fn swap(text: String, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the shader no longer has {from:?}");
    text.replace(from, to)
}
pub fn trace(shader: String, compact: bool) -> String {
    let mut s = shader;
    for f in ["albedo", "sky", "glass"] {
        s = swap(s, &format!("fn {f}("), &format!("fn {f}0("));
    }
    s = swap(s, "const SUN=", "const SUN0=");
    s = swap(s, "return SUN*nl*brdf;", "return SUN0*nl*brdf;");
    // The original colors ask for each other by the old names.
    s = swap(s, "let base=albedo(h);", "return shade(h,d,way,lamps);}\nfn unused_light(h:Hit,d:vec3f,way:vec3f,lamps:bool)->vec3f{let base=albedo(h);");
    s = swap(s, "return albedo(h)*1.1+vec3f(.05,.02,.01);", "return surf(h).a*1.1+vec3f(.03);");
    s = swap(s, "let style=word/256u;", "if(word>0u){return label(q,word);}\nlet style=word/256u;");
    // Switches have numbers that cells of a look have too, so theirs go up by 1000.
    s = swap(s, "var h=switches(o,d,trace(o,d,1e5));", "var h=handled(o,d,trace(o,d,1e5));");
    s = swap(s, "h.m>=90u&&h.m<100u", "h.m>=1090u&&h.m<1100u");
    s = swap(s, "if(m>=90u&&m<100u)", "if(m>=1090u&&m<1100u)");
    // Those on a board of their own are bat handles, with a name above each.
    s = swap(s, "if(w.at.w<.5){\n                    // A row", "if(w.size.w>.5){let f=toggle_face(p,w,on,away);m=f.x;lamp=vec2f(f32(f.y),f32(f.z))*.01-4.;r=.3;}\n                else if(w.at.w<.5){\n                    // A row");
    s = swap(s, "if(w.at.w<.5){\n            // A toggle", "if(w.size.w>.5){h=bat(h,o,d,basis,eye,ray,half,thrown);}\n        else if(w.at.w<.5){\n            // A toggle");
    s = swap(s, "var past=0.;", "var past=0.;\n    h=tube(h,d);");
    // The light of a camera's picture is worked out by now.
    s = swap(
        s,
        "    if(cam.num.w>0.){\n        // Television",
        "    let through_glass=behind_glass(sample_color,d);\n    sample_color=through_glass;\n    if(cam.num.w>0.){\n        // Television",
    );
    s = swap(s, "seed=hash(i+", "place=vec2f(id.xy);seed=hash(i+");
    s = swap(
        s,
        "history[i]=vec4f(linear,guide);",
        "history[i]=vec4f(linear,guide);\n    if(cam.frame.z<.5){aux[i]=vec4f(seen_m*16.,dot(seen_n,vec3f(1.,.3,.1)),dot(seen_n,vec3f(.1,1.,.4)),depth);}",
    );
    format!(
        "{s}\nconst FULL:bool={};\nfn albedo(h:Hit)->vec3f{{return surf(h).a;}}\n{}\n{}",
        !compact,
        file("common.wgsl", include_str!("styles/common.wgsl")),
        file("cassette.wgsl", include_str!("styles/cassette.wgsl")),
    )
}
/// The letters of the visor for display.wgsl: from the grid, or as paint.rs drew them.
pub fn letters() -> String {
    if styled() {
        return "@group(0) @binding(2) var<storage,read> over:array<u32>;
fn overlay(p:vec2f,size:vec2f,rgb:vec3f)->vec3f{
    let k=u32(p.x)+u32(p.y)*u32(size.x);
    if(k>=arrayLength(&over)){return rgb;}
    let o=unpack4x8unorm(over[k]);
    return rgb*(1.-o.a)+o.rgb;
}"
        .into();
    }
    let all = include_str!("resolve.wgsl");
    let (_, rest) = all.split_once("// LETTERS START").expect("letters");
    let (code, _) = rest.split_once("// LETTERS END").expect("letters");
    format!("@group(0) @binding(2) var<storage,read> hud:array<u32>;\n//{code}")
}
/// For a window, which gets its letters later on.
pub fn without_letters(shader: &str) -> String {
    let (start, rest) = shader.split_once("vec4f(overlay(").expect("letters");
    let (_, rest) = rest.split_once("cam.frame.xy,").expect("letters");
    format!("{start}vec4f(({rest}")
}
pub fn resolve(shader: String) -> String {
    let mut s = shader;
    let (start, rest) = s.split_once("    let mapped=").expect("tone mapping");
    let (_, end) = rest.split_once("mapped>vec3f(.0031308));").expect("tone mapping");
    s = format!("{start}    let srgb=finish(id.xy,x);{end}");
    s = s.replace("vec4f(overlay(", "vec4f(paint_over(");
    s = swap(s, "let radius=select(3,2,cam.frame.z>40.);", "let radius=select(1,0,cam.frame.z>24.);");
    // Marks in the color of the look.
    s = swap(s, "vec3f(.42,1.,.82)", "vec3f(1.,.68,.16)");
    s + "\n" + &file("finish.wgsl", include_str!("styles/finish.wgsl"))
}
