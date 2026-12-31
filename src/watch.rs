//! How long the slow parts of the rules take, for the log. Nothing in the game
//! may depend on it: two computers playing together never measure the same.
use std::{
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Instant,
};
#[derive(Clone, Copy)]
pub enum Part {
    /// Measuring holes and following pipes.
    Leaks,
    /// Looking for what has come loose from a hull, or from a piece.
    Breaks,
    /// Finding the way for enemies.
    Routes,
    /// Loose pieces bumping into things.
    Pieces,
    /// Tearing modules apart that have had enough.
    Ruin,
    /// Working out the rooms of a ship that has just turned up.
    Rooms,
}
pub const NAMES: [&str; 6] = ["leaks", "breaks", "routes", "pieces", "ruin", "rooms"];
/// Milliseconds for each of them.
pub type Spent = [f32; NAMES.len()];
static SPENT: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];
/// Counts until it is dropped.
pub struct Timer(Part, Instant);
pub fn time(part: Part) -> Timer {
    Timer(part, Instant::now())
}
impl Drop for Timer {
    fn drop(&mut self) {
        SPENT[self.0 as usize].fetch_add(self.1.elapsed().as_nanos() as u64, Relaxed);
    }
}
/// Milliseconds spent on each part since the last time this was asked.
pub fn take() -> Spent {
    std::array::from_fn(|i| SPENT[i].swap(0, Relaxed) as f32 * 1e-6)
}
