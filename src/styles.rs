//! Puts together the shaders of the main look. trace.wgsl and resolve.wgsl stay as they
//! are, and the parts that look has of its own are swapped in here, so both keep
//! working for the classic one.
use nominal::dress::{look, Look};
/// Size of the letters for names of screens, as in shared.wgsl.
pub const LETTER: usize = 48;
/// How many consoles there are, and dots of each.
pub const PAGES: usize = 14;
pub const PAGE_W: usize = 1280;
pub const PAGE_H: usize = 960;
pub fn styled() -> bool {
    look() != Look::Classic
}
/// With NOMINAL_STYLES set to a folder, files there go before the ones built in.
pub fn file(name: &str, built_in: &str) -> String {
    let dir = std::env::var_os("NOMINAL_STYLES").map(std::path::PathBuf::from);
    dir.and_then(|d| std::fs::read_to_string(d.join(name)).ok())
        .unwrap_or_else(|| built_in.to_owned())
}
fn swap(text: String, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the shader no longer has {from:?}");
    text.replace(from, to)
}
fn shared() -> String {
    file("shared.wgsl", include_str!("styles/shared.wgsl"))
}
pub fn trace(shader: String, compact: bool) -> String {
    let mut s = shader;
    for f in ["albedo", "sky", "glass"] {
        s = swap(s, &format!("fn {f}("), &format!("fn {f}0("));
    }
    s = swap(s, "min(reflected(p,r),", "min(glimpse(p,r),");
    s = swap(s, "const SUN=", "const SUN0=");
    s = swap(s, "return SUN*nl*brdf;", "return SUN0*nl*brdf;");
    // The original colors ask for each other by the old names.
    s = swap(s, "let base=albedo(h);", "return shade(h,d,lamps);}\nfn unused_light(h:Hit,d:vec3f,lamps:bool)->vec3f{let base=albedo(h);");
    s = swap(s, "return albedo(h)*1.1+vec3f(.05,.02,.01);", "return surf(h).a*1.1+vec3f(.03);");
    s = swap(s, "let style=word/256u;", "if(word>0u){return settled(out,label(q,word));}\nlet style=word/256u;");
    // Switches have numbers that cells of a look have too, so theirs go up by 1000.
    s = swap(s, "h=renumber(w);", "h=w;h.m+=1000u;");
    s = swap(s, "h.m>=89u&&h.m<100u", "h.m>=1089u&&h.m<1100u");
    s = swap(s, "if(m>=89u&&m<100u)", "if(m>=1089u&&m<1100u)");
    // Those on a board of their own are bat handles, with a name above each.
    s = swap(s, "if(w.at.w<.5){\n                    // A row", "if(w.size.w>.5){lamp=vec2f(-half.x+.45,bat_at(half));r=.3;}\n                else if(w.at.w<.5){\n                    // A row");
    s = swap(s, "if(w.at.w<.5){\n            // A toggle", "if(w.size.w>.5){h=bat(h,o,d,basis,eye,ray,half,thrown);}\n        else if(w.at.w<.5){\n            // A toggle");
    s = swap(s, "h=tube_of(h,d);", "h=tube(h,d);");
    // The light of a camera's picture is worked out by now.
    s = swap(s, "c=behind_pane(c,i);", "c=behind_glass(c,ray_d);");
    // What the last pass on the picture and the window need to know.
    s = swap(
        s,
        "    note(i);",
        "    if(cam.frame.z<.5){aux[i]=select(vec4f(seen_m*16.,dot(seen_n,vec3f(1.,.3,.1)),dot(seen_n,vec3f(.1,1.,.4)),depth),vec4f(-mark,extra),mark>0.);}",
    );
    s = swap(s, "take_cast(b);", "thrown=cast_from(b.xyw);");
    s = swap(s, "{remarked(i);}", "{if(cam.frame.z<.5){aux[i]=select(vec4f(0.,0.,0.,depth),vec4f(-mark,extra),mark>0.);}}");
    // Names for the rows of a style.
    let rows = nominal::style::PAINTS.iter().chain(&["wear"]).enumerate();
    let names: String = rows
        .map(|(k, p)| format!("const {}={k}u;", if *p == "lamp" { "LAMP_COLOR".into() } else { p.to_uppercase() }))
        .collect();
    let s = format!("{s}\n{names}const STYLE_ROWS={}u;", nominal::style::ROWS);
    format!(
        "{s}\nconst FULL:bool={};\nfn albedo(h:Hit)->vec3f{{return surf(h).a;}}\n{}\n{}\n{}",
        !compact,
        shared(),
        file("common.wgsl", include_str!("styles/common.wgsl")),
        file("main.wgsl", include_str!("styles/main.wgsl")),
    )
}
pub fn resolve(shader: String) -> String {
    let mut s = shader;
    let (start, rest) = s.split_once("    let mapped=").expect("tone mapping");
    let (_, end) = rest.split_once("mapped>vec3f(.0031308));").expect("tone mapping");
    s = format!("{start}    let srgb=finish(id.xy,x);{end}");
    s = swap(s, "    let x=world_*", "    world_=smoother(vec2u(from_),world_);\n    let x=world_*");
    s = swap(s, "let radius=select(3,2,cam.frame.z>40.);", "let radius=select(1,0,cam.frame.z>24.);");
    s + "\n" + &shared() + &file("finish.wgsl", include_str!("styles/finish.wgsl"))
}
pub fn display(shader: String) -> String {
    let (start, rest) = shader.split_once("// Fixed 100 x 56 glyph grid.").expect("the overlay");
    let (_, end) = rest.split_once("struct Output").expect("the overlay");
    // Marks in the color of the look.
    let s = swap(format!("{start}struct Output{end}"), "vec3f(.42,1.,.82)", "vec3f(1.,.68,.16)");
    s + "\n" + &shared() + &file("sharp.wgsl", include_str!("styles/sharp.wgsl"))
}
