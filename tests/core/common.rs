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
/// The next jump goes to one of these, right next to the station. Nobody stops them on the
/// way: which scenario comes up where changes with every one that is added.
pub fn lead(s: &mut Sim, kind: nominal::journey::Kind) {
    s.job.as_mut().unwrap().story.quiet = true;
    if kind == nominal::journey::Kind::Freight || kind == nominal::journey::Kind::Bounty {
        let all = &s.job.as_ref().unwrap().offers;
        let freight = kind == nominal::journey::Kind::Freight;
        let fits = |p: &nominal::station::Post| matches!(p, nominal::station::Post::Job(c) if (c.freight > 0) == freight);
        let k = all.iter().position(fits).expect("a contract");
        s.choose(k);
    }
    let run = &mut s.job.as_mut().unwrap().run;
    let k = run.stops.iter().position(|t| t.kind == kind && !t.seen).expect("a stop");
    (run.stops[k].pos, run.stops[k].known) = (run.stops[run.at].pos + 2., true);
    s.chart(k);
}
