//! Cabin air. Knows pods, open hatches and hole sizes, but nothing about voxels,
//! the suit or the ship's motion. The caller measures holes and applies the push.
//! Lengths are in 5 cm cells, pressure in atmospheres.
use glam::Vec3;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Breach {
    Small,
    Medium,
    Large,
    /// Most of a wall is missing.
    Wall,
}
/// How one size of breach behaves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Leak {
    /// Smallest open area, in cells, that counts as this size.
    pub area: u32,
    /// Seconds to empty one full pod. Zero is instant.
    pub seconds: f32,
    /// Pull beside the hole in a full pod, in cells/s². The suit manages 150.
    pub pull: f32,
}
/// Everything to adjust for gameplay balance.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// Pure oxygen, so this is also the oxygen partial pressure.
    pub full: f32,
    pub small: Leak,
    pub medium: Leak,
    pub large: Leak,
    pub wall: Leak,
    /// Seconds for most of a pressure difference to even out through a hatch.
    pub mixing: f32,
    /// Distance at which the pull and the gust fall to half.
    pub reach: f32,
    /// Speed given to the suit when a full pod empties instantly, in cells/s.
    pub gust: f32,
    /// How hard escaping air pushes the ship. One is realistic, zero is off.
    pub thrust: f32,
    /// Seconds for life support to fill one empty pod. Several share its output.
    pub refill: f32,
    /// Seconds for an airlock to pump out all its air, and to let it back in.
    pub pump: f32,
    /// Seconds to vent a full room into space from the sensor station.
    pub dump: f32,
    pub vent: f32,
    /// How quickly a lock empties through its open outer door: the share of what is
    /// in it, for each second.
    pub rush: f32,
    /// Speed that this gives to somebody in it, or in front of it, in cells/s.
    pub blast: f32,
    /// How much harder air pulls through the inner door of a lock.
    pub slam: f32,
}
/// Kilograms of oxygen in a cubic metre at one atmosphere and 20 C.
const DENSITY: f32 = 1.33;
/// Push per kilogram for oxygen at 20 C leaving through a hole into vacuum, m/s.
const EXHAUST: f32 = 510.;
impl Default for Settings {
    fn default() -> Self {
        let leak = |area, seconds, pull| Leak {
            area,
            seconds,
            pull,
        };
        Self {
            full: 0.2,
            small: leak(1, 180., 15.),
            medium: leak(17, 45., 45.),
            large: leak(81, 15., 200.),
            // An open doorway is up to 1509 cells and should count as large.
            wall: leak(1600, 0., 300.),
            mixing: 0.5,
            reach: 30.,
            gust: 75.,
            thrust: 0.5,
            refill: 20.,
            pump: 1.5,
            dump: 8.,
            vent: 1.5,
            rush: 12.,
            blast: 280.,
            slam: 2.5,
        }
    }
}
impl Settings {
    pub fn leak(&self, size: Breach) -> Leak {
        match size {
            Breach::Small => self.small,
            Breach::Medium => self.medium,
            Breach::Large => self.large,
            Breach::Wall => self.wall,
        }
    }
    /// Size of the combined holes in one pod. None when it is airtight.
    pub fn classify(&self, area: u32) -> Option<Breach> {
        if area == 0 {
            return None;
        }
        [Breach::Wall, Breach::Large, Breach::Medium]
            .into_iter()
            .find(|&b| area >= self.leak(b).area)
            .or(Some(Breach::Small))
    }
    /// Acceleration toward a hole. `to` runs from the suit to the hole.
    pub fn pull(&self, area: u32, pressure: f32, to: Vec3) -> Vec3 {
        self.classify(area)
            .map_or(Vec3::ZERO, |b| self.toward(self.leak(b).pull, pressure, to))
    }
    /// One-time change in velocity when a pod empties instantly. `pressure` is
    /// what the pod held just before, as reported by Air::step.
    pub fn gust(&self, pressure: f32, to: Vec3) -> Vec3 {
        self.toward(self.gust, pressure, to)
    }
    /// Momentum the ship gains from air that got out, in tonne metres per second.
    /// `air` is in cubic metres at one atmosphere, as in Air::vented.
    pub fn recoil(&self, air: f32) -> f32 {
        air * DENSITY * EXHAUST * self.thrust / 1000.
    }
    /// Tonnes of oxygen in so many cubic metres at one atmosphere.
    pub fn weight(&self, air: f32) -> f32 {
        air * DENSITY / 1000.
    }
    fn toward(&self, strength: f32, pressure: f32, to: Vec3) -> Vec3 {
        let fade = 1. + (to.length() / self.reach.max(1.)).powi(2);
        to.normalize_or_zero() * strength * (pressure / self.full).clamp(0., 1.) / fade
    }
}
/// A pod that lost all its air at once, and the pressure it held.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Burst {
    pub pod: usize,
    pub pressure: f32,
}
pub struct Air {
    pub settings: Settings,
    /// None for parts that never hold air, like a truss.
    pods: Vec<Option<f32>>,
    /// Cubic metres of air each pod holds. This only matters for the push on the
    /// ship. Leak times are the same for every pod.
    pub volumes: Vec<f32>,
    /// Air that left the ship through each pod in the last step, in cubic metres
    /// at one atmosphere. It may have come from pods sharing air with it.
    pub vented: Vec<f32>,
}
impl Air {
    /// One entry per pod, true where it holds air. Pods start full.
    pub fn new(settings: Settings, holds: &[bool]) -> Self {
        Self {
            pods: holds.iter().map(|&h| h.then_some(settings.full)).collect(),
            settings,
            volumes: vec![1.; holds.len()],
            vented: vec![0.; holds.len()],
        }
    }
    /// Zero in vacuum, in parts without air and for unknown pods.
    pub fn pressure(&self, pod: usize) -> f32 {
        self.pods.get(pod).copied().flatten().unwrap_or(0.)
    }
    /// Whether this pod can hold air at all.
    pub fn holds(&self, pod: usize) -> bool {
        self.pods.get(pod).copied().flatten().is_some()
    }
    /// Change the pressure of one pod, between nothing and full. Returns the
    /// change that was made.
    pub fn add(&mut self, pod: usize, change: f32) -> f32 {
        let full = self.settings.full;
        let Some(Some(p)) = self.pods.get_mut(pod) else {
            return 0.;
        };
        let old = *p;
        *p = (old + change).clamp(0., full.max(old));
        *p - old
    }
    /// Share one plant's output between the pods in `rooms` that are short of air.
    /// Those marked in `gone` take their share and lose it. Returns the air used,
    /// in cubic metres at one atmosphere.
    pub fn fill(&mut self, dt: f32, rooms: &[usize], gone: &[bool]) -> f32 {
        let full = self.settings.full;
        let short: Vec<(usize, bool)> = rooms
            .iter()
            .zip(gone)
            .map(|(&i, &g)| (i, g))
            .filter(|&(i, _)| self.holds(i) && self.pressure(i) < full)
            .collect();
        let share = full * dt / self.settings.refill.max(dt) / short.len().max(1) as f32;
        let mut used = 0.;
        for (i, gone) in short {
            let p = self.pressure(i);
            let add = share.min(full - p);
            if !gone {
                self.pods[i] = Some(p + add);
            }
            used += add * self.volumes[i];
        }
        used
    }
    /// Advance by `dt` seconds. `holes` is the open area of each pod in cells and
    /// `open` lists pairs of pods with an opening between them, and its area.
    pub fn step(&mut self, dt: f32, holes: &[u32], open: &[(usize, usize, u32)]) -> Vec<Burst> {
        let s = self.settings;
        let n = self.pods.len();
        self.vented.fill(0.);
        let mut leaks: Vec<Option<Breach>> = (0..n)
            .map(|i| s.classify(holes.get(i).copied().unwrap_or(0)))
            .collect();
        let gone: Vec<bool> = leaks
            .iter()
            .map(|b| b.is_some_and(|b| s.leak(b).seconds <= 0.))
            .collect();
        let mut bursts = Vec::new();
        for (pod, p) in self.pods.iter_mut().enumerate() {
            if let Some(p) = p.as_mut().filter(|_| gone[pod]) {
                if *p > 0. {
                    bursts.push(Burst { pod, pressure: *p });
                    self.vented[pod] = *p * self.volumes[pod];
                }
                *p = 0.;
            }
        }
        // An emptied pod is a hole to its neighbors, and no longer part of
        // the air they share.
        let mut group: Vec<usize> = (0..n).collect();
        for &(a, b, area) in open {
            // Through a doorway, at most a large hole.
            let gap = s.classify(area).min(Some(Breach::Large));
            if gap.is_none() || a >= n || b >= n || self.pods[a].is_none() || self.pods[b].is_none()
            {
                continue;
            }
            match (gone[a], gone[b]) {
                (true, true) => {}
                (true, false) => leaks[b] = leaks[b].max(gap),
                (false, true) => leaks[a] = leaks[a].max(gap),
                (false, false) => {
                    let (from, to) = (group[a], group[b]);
                    group
                        .iter_mut()
                        .filter(|g| **g == from)
                        .for_each(|g| *g = to);
                }
            }
        }
        let mix = if s.mixing > 0. {
            1. - crate::maths::exp(-dt / s.mixing)
        } else {
            1.
        };
        for g in 0..n {
            let members: Vec<usize> = (0..n)
                .filter(|&i| group[i] == g && !gone[i] && self.pods[i].is_some())
                .collect();
            let total: f32 = members.iter().map(|&i| self.pressure(i)).sum();
            if total <= 0. {
                continue;
            }
            let exits: Vec<(usize, f32)> = members
                .iter()
                .filter_map(|&i| Some((i, leaks[i]?)))
                .map(|(i, b)| {
                    let seconds = s.leak(b).seconds;
                    let lost = if seconds > 0. {
                        s.full * dt / seconds
                    } else {
                        total
                    };
                    (i, lost)
                })
                .collect();
            let lost: f32 = exits.iter().map(|e| e.1).sum();
            let keep = (1. - lost / total).max(0.);
            let mean = total / members.len() as f32;
            let mut out = 0.;
            for i in members {
                let p = self.pressure(i);
                let p = p + (mean - p) * mix;
                self.pods[i] = Some(p * keep);
                out += p * (1. - keep) * self.volumes[i];
            }
            for (i, share) in exits {
                self.vented[i] += out * share / lost;
            }
        }
        bursts
    }
}
