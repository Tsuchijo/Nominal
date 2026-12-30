// The glass of a helmet, the same as in visor.rs. cam.up.w is how much it bends.
// From a place in the view, 1 at the lower edge, to the one that is seen there.
fn helmet(uv:vec2f)->vec2f{
    let out=max(length(uv/vec2f(1.7777778,1.))-.45,0.)/.55;
    return uv*(1.+cam.up.w*out*out);
}
