use font8x8::{UnicodeFonts, BASIC_FONTS};
use nominal::{
    ship::{Device, Role},
    sim::{Mode, Sim},
};
pub const WORDS: usize = 256 + 100 * 56 + 4 * 32 * 24;
pub struct Hud(Vec<u32>);
impl Hud {
    fn new() -> Self {
        let mut words = vec![0; WORDS];
        for i in 0..128 {
            if let Some(g) = BASIC_FONTS.get(i as u8 as char) {
                for j in 0..2 {
                    words[i * 2 + j] = u32::from_le_bytes(g[j * 4..j * 4 + 4].try_into().unwrap())
                }
            }
        }
        Self(words)
    }
    fn line(&mut self, x: usize, y: usize, color: u32, text: &str) {
        if y >= 56 || x >= 100 {
            return;
        }
        for (k, c) in text.bytes().take(100 - x).enumerate() {
            self.0[256 + y * 100 + x + k] = c as u32 + color * 256;
        }
    }
    fn center(&mut self, y: usize, c: u32, t: &str) {
        self.line(100usize.saturating_sub(t.len()) / 2, y, c, t)
    }
    fn screen(&mut self, id: usize, row: usize, style: u32, text: &str) {
        for (k, c) in text
            .bytes()
            .chain(std::iter::repeat(b' '))
            .take(32)
            .enumerate()
        {
            self.0[5856 + id * 768 + 32 * row + k] = c as u32 + style * 256;
        }
    }
}
pub fn draw(s: &Sim, overlay: bool) -> Vec<u32> {
    use nominal::sim::Tool;
    let mut h = Hud::new();
    let grid = &s.ship;
    let f = &s.flight;
    let power = format!(
        " BUS   {:02.0} / 10 MW    {}",
        grid.load,
        if grid.tripped {
            "TRIPPED"
        } else if !grid.supply {
            "OFFLINE"
        } else if grid.load > 10. {
            "RESERVE"
        } else {
            "NOMINAL"
        }
    );
    h.screen(0, 0, 3, " 01   HELM          /    NM 04");
    h.screen(
        0,
        2,
        1,
        &format!(
            " VEL  {:5.1} M/S   {:4.1} DEG/S",
            f.velocity.length(),
            f.omega.length().to_degrees()
        ),
    );
    h.screen(
        0,
        4,
        2,
        &format!(
            " DRIVE  {:8}    GATE  {}/4",
            if !grid.live(Device::Propulsion) {
                "OFF"
            } else if grid.live(Device::Boost) {
                "BOOST"
            } else {
                "ONLINE"
            },
            f.passed
        ),
    );
    h.screen(0, 6, 1, &power);
    h.screen(
        0,
        8,
        3,
        if s.mode == Mode::Console(Role::Bridge) {
            " X  BRAKE       F  RELEASE"
        } else {
            " ENGAGE FLIGHT CONTROL      >>"
        },
    );
    h.screen(1, 0, 3, " < CB   /   02   DISTRIBUTION");
    h.screen(
        1,
        2,
        if grid.tripped || grid.load > 10. {
            2
        } else {
            1
        },
        &power,
    );
    h.screen(2, 0, 3, " 03   MAIN DRIVE    /    LOCAL");
    h.screen(2, 2, 1, &power);
    let mut j = 0;
    for (i, c) in grid.circuits.iter().enumerate() {
        let status = if c.live {
            " ON"
        } else if c.requested {
            "ISO"
        } else {
            "OFF"
        };
        let label = format!("  [{}]  {:12}   {:2.0} MW", status, c.label, c.mw);
        let style = if c.live { 4 } else { 5 };
        h.screen(1, 4 + i * 2, style, &label);
        if matches!(c.device, Device::Boost | Device::Propulsion) {
            h.screen(2, 4 + j * 2, style, &label);
            j += 1;
        }
    }
    h.screen(
        1,
        21,
        1,
        &format!(
            " PACKS   {:3.0} MJ     MAIN  {}",
            grid.pods.iter().map(|p| p.charge).sum::<f32>(),
            if grid.tripped { "OPEN" } else { "SHUT" }
        ),
    );
    h.screen(1, 23, 3, " TOUCH ROW TO SWITCH CIRCUIT");
    for (i, p) in grid.pods.iter().enumerate() {
        h.screen(
            2,
            9 + i * 2,
            1,
            &format!(
                " {:8}  {:3.0} MJ   {}",
                p.spec.name,
                p.charge,
                if p.connected { "GRID" } else { "ISLAND" }
            ),
        );
    }
    h.screen(3, 0, 3, " 04   RAILGUN      /  STARBOARD");
    h.screen(
        3,
        2,
        1,
        &format!(" TARGETS  {}/5       SHOT  16 MW", s.gun.hits.count_ones()),
    );
    h.screen(3, 4, 2, &power);
    h.screen(
        3,
        6,
        1,
        if grid.live(Device::Rail) {
            " GIMBAL ONLINE"
        } else {
            " CHECK FEED AT POWER"
        },
    );
    h.screen(3, 8, 3, " <<    ENGAGE FIRE CONTROL");
    if !overlay {
        return h.0;
    }
    if s.help || s.paused {
        h.center(25, 3, " NOMINAL    /    FLIGHT 04 ");
        h.center(29, 1, " CLICK TO TAKE CONTROL ");
        h.center(
            32,
            4,
            " WASD   SPACE / C   Q / E    |    1 HANDS   2 LASER   3 FOAM   4 SAW ",
        );
        h.center(
            35,
            1,
            " CLICK SCREENS OR GRIPS    F RELEASE    G HATCH    L LIGHT ",
        );
        return h.0;
    }

    h.0[256] = 1;
    match s.mode {
        Mode::Suit => {
            let tool = match s.tool {
                Tool::Hands => "1 HANDS",
                Tool::Laser => "2 LASER",
                Tool::Foam => "3 FOAM",
                Tool::Saw => "4 COLLAR SAW",
            };
            let zone = if s.pos.x >= 134. && s.pos.x < 184. && s.bay().is_some() {
                "T LINK"
            } else {
                s.bay().map_or("EVA", |i| grid.pods[i].spec.name)
            };
            h.line(2, 53, 3, &format!(" {zone}  /  {tool} "));
            if s.tool != Tool::Hands {
                if s.tool != Tool::Saw {
                    h.line(78, 53, 2, &format!(" DIA {:.2} M ", s.radius * 0.1));
                } else {
                    h.center(51, 2, " AIM AT COLLAR ");
                }
            } else if let Some((m, _)) = s.point() {
                let label = match m {
                    15 | 19 => " TAKE HELM ",
                    16 | 17 => " TOUCH CIRCUIT ",
                    18 | 21 => " TAKE GUN ",
                    20 => {
                        if grid.tripped {
                            " RESET MAIN "
                        } else {
                            " OPEN MAIN "
                        }
                    }
                    _ => "",
                };
                h.center(51, 3, label);
            }
            if s.near_hatch().is_some() {
                h.center(49, 4, " G   HATCH ")
            }
        }
        Mode::Console(Role::Weapons) => {
            h.center(
                53,
                3,
                &format!(
                    " RAIL    {} / 5    {:04.1} S    BUS {:02.0} MW    F RELEASE ",
                    s.gun.hits.count_ones(),
                    s.gun.cooldown,
                    grid.load
                ),
            );
            h.center(
                31,
                2,
                if !grid.live(Device::Rail) {
                    " OFFLINE "
                } else if s.gun.pulse > 0. {
                    " DISCHARGE "
                } else if s.gun.cooldown > 0. {
                    " CYCLING "
                } else {
                    " READY "
                },
            );
        }
        _ => {
            h.center(
                53,
                3,
                &format!(
                    " HELM    {:4.1} M/S    {:4.1} DEG/S    X BRAKE    F RELEASE ",
                    f.velocity.length(),
                    f.omega.length().to_degrees()
                ),
            );
            if grid.live(Device::Guidance) {
                if let Some(g) = f.goal() {
                    let goal = f.attitude.inverse() * (g - f.pos);
                    h.center(
                        2,
                        1,
                        &format!(
                            " GATE {}   {:.0} M   AZ {:+.0}   EL {:+.0} ",
                            f.passed + 1,
                            goal.length(),
                            goal.x.atan2(-goal.z).to_degrees(),
                            goal.y.atan2(goal.x.hypot(goal.z)).to_degrees()
                        ),
                    );
                }
            }
        }
    }
    if s.remaining > 0. {
        h.center(46, 2, &format!(" {} ", s.message))
    }
    h.0
}
