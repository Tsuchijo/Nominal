//! For tests which are not about power, heat, fuel or oxygen. Ships here never
//! run short, so that module stats can be balanced without breaking them.
use nominal::{modules::Stat, ship::Pod, sim::Sim};
fn supply(pods: &mut [Pod]) {
    for p in pods {
        let power = p.stats.get(Stat::Power);
        p.stats.set(Stat::Power, power * 100.);
        p.stats.set(Stat::Heat, 0.);
        p.stats.set(Stat::Burn, 0.);
    }
}
/// Plenty of power and fuel and no heat, for both ships.
pub fn supplied(mut s: Sim) -> Sim {
    supply(&mut s.ship.pods);
    if let Some(o) = &mut s.other {
        supply(&mut o.ship.pods);
    }
    s
}
