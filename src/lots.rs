//! Who rents the units of a station. The file of a station has empty ones in it, such as
//! LOT_MEDIUM, wherever there is room for a shop. When the station is made, some of them
//! are traded for modules that name that unit as their `lot`, by the seed of the place, so
//! the same shops are there on every visit and on every computer.
//!
//! To add a shop, write a module like the unit it goes in, with `lot`, `odds` and a fixture
//! of its own. It needs the same size and ports. Nothing here has to know about it.
use crate::{modules::{all, Module}, parts::Design};
/// Whether two modules can stand in for each other in a design.
fn alike(a: Module, b: Module) -> bool {
    let doors = |m: Module| m.ports.iter().map(|p| (p.tile, p.dir, p.class)).collect::<Vec<_>>();
    a.tiles == b.tiles && doors(a) == doors(b) && b.clear.is_empty()
}
/// Whether something of that name rents a unit.
pub(crate) fn tenant(name: &str) -> bool {
    all().any(|m| m.lot.is_some() && m.name == name)
}
/// Let the units of a station. Every tenant is there once at most.
pub(crate) fn let_out(design: &mut Design, seed: u32) {
    let mut seed = seed;
    let mut roll = || {
        seed = seed.wrapping_add(0x9e37_79b9);
        let x = (seed ^ seed >> 16).wrapping_mul(0x7feb_352d);
        let x = (x ^ x >> 15).wrapping_mul(0x846c_a68b);
        (x ^ x >> 16) as f32 / u32::MAX as f32
    };
    let mut gone: Vec<Module> = design.parts.iter().map(|p| p.module).collect();
    for p in &mut design.parts {
        let unit = p.module;
        let wants = |m: &Module| m.lot.as_deref() == Some(unit.id) && alike(unit, *m) && !gone.contains(m);
        let wants: Vec<Module> = all().filter(wants).collect();
        // The unit itself has odds as well: those of staying empty.
        let mut at = roll() * (unit.odds + wants.iter().map(|m| m.odds).sum::<f32>());
        for m in wants {
            if at < m.odds {
                p.module = m;
                gone.push(m);
                break;
            }
            at -= m.odds;
        }
    }
}
