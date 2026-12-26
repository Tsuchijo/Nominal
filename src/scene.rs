//! A pressure tube, end cap, service panels and external truss fittings.
//! Material IDs are shared with trace.wgsl.
use super::*;
pub fn build() -> Volume {
    let mut v = Volume::empty();
    for z in 22..298 {
        let s = (z - 22) % 32;
        let rib = s <= 2;
        for y in 10..119 {
            for x in 40..153 {
                let a = (x - 96i32).abs();
                let b = (y - 64i32).abs();
                let f = (a - 37).max(b - 30).max((a + b - 54) * 7 / 10);
                let mut m = 0;
                if f >= 0 && f <= 5 {
                    m = if f == 0 { 1 } else { 3 };
                }
                if f == 0 && (s == 4 || s == 29 || b == 12 || a == 15) {
                    m = 2;
                }
                if (6..=8).contains(&f) {
                    m = if s == 0 || a == 21 || b == 15 {
                        3
                    } else if (z / 32 + a / 13 + b / 11) % 4 == 1 {
                        2
                    } else {
                        1
                    };
                }
                if rib && (-3..=10).contains(&f) {
                    m = if s == 1 { 2 } else { 4 }
                }
                if b == 29 && y < 64 && a <= 23 {
                    m = if a == 17 || a == 18 {
                        5
                    } else if s % 8 == 0 || a == 12 {
                        4
                    } else {
                        2
                    };
                }
                if f <= 8 && (z <= 26 || z >= 294) {
                    m = if a.max(b) < 24 && a + b < 35 { 4 } else { 1 }
                }
                if m != 0 {
                    v.set(IVec3::new(x, y, z), m);
                }
            }
        }
    }
    for sign in [-1, 1] {
        for j in 0..8 {
            let z = 22 + j * 32;
            let mut block = |a: i32, b: i32, y: i32, h: i32, t: i32, l: i32, m: u8| {
                v.rect(
                    [96 + (a * sign).min(b * sign), y, z + t],
                    [96 + (a * sign).max(b * sign), h, z + l],
                    m,
                )
            };
            // Recessed luminous panels with dark bezels.
            block(7, 17, 90, 94, 3, 30, 4);
            block(8, 16, 89, 91, 5, 28, 6);
            block(19, 22, 89, 91, 3, 30, 2);
            block(35, 37, 47, 78, 4, 29, 2);
            block(34, 35, 50, 74, 5, 28, 1);
            block(33, 34, 67, 68, 5, 28, if j == 1 || j == 5 { 5 } else { 3 });
            block(33, 34, 50, 51, 6, 27, 3);
            block(33, 34, 42, 44, 0, 31, 4);
            block(32, 33, 43, 43, 4, 29, 7);
            if (j + sign) % 3 == 0 {
                block(32, 34, 53, 65, 8, 24, 4);
                block(31, 32, 55, 63, 9, 22, 3);
                for k in 0..4 {
                    block(
                        30,
                        31,
                        56,
                        57,
                        11 + k * 3,
                        11 + k * 3,
                        if k == 0 { 5 } else { 7 },
                    );
                }
                block(31, 32, 60, 62, 10, 20, 8);
            } else {
                for k in 0..5 {
                    block(33, 34, 55 + k * 2, 55 + k * 2, 10, 23, 4);
                }
            }
            // Recessed deck fasteners, service stencils, and warning tabs.
            for k in [5, 26] {
                block(13, 14, 35, 35, k, k + 1, 3);
                block(26, 27, 85, 85, k, k + 1, 4);
            }
            block(6, 6, 35, 35, 3, 28, 3);
            for k in 0..3 {
                block(8, 10, 35, 35, 10 + 3 * k, 10 + 3 * k, 1);
            }
            block(33, 33, 70, 72, 9, 16, 2);
            block(33, 33, 70, 72, 7, 8, 5);
            block(33, 33, 71, 71, 11, 15, 4);
            block(35, 36, 76, 78, 7, 26, 3);
            // External conduits and stacked radiator fins.
            block(44, 48, 54, 62, 0, 31, 4);
            block(48, 49, 55, 56, 0, 31, 9);
            block(48, 49, 60, 61, 0, 31, 2);
            block(43, 46, 68, 78, 4, 29, 2);
            if j == 2 || j == 6 {
                block(45, 47, 67, 79, 4, 29, 5);
            }
            for k in 0..6 {
                block(24, 29, 92, 99, 6 + 3 * k, 6 + 3 * k, 3);
            }
            block(6, 10, 102, 104, 0, 31, 4);
            block(7, 9, 105, 105, 0, 31, 9);
            block(11, 17, 102, 104, 6, 27, 2);
        }
    }
    for z in [19, 27, 293, 298] {
        for x in 72..121 {
            for y in 40..89 {
                let a = (x - 96i32).abs();
                let b = (y - 64i32).abs();
                let r = a.max(b).max((a + b) * 7 / 10);
                if r < 24 {
                    v.set(
                        IVec3::new(x, y, z),
                        match r {
                            21..=23 => 3,
                            18..=20 => 5,
                            16..=17 => 4,
                            _ => {
                                if a == 0 {
                                    4
                                } else {
                                    2
                                }
                            }
                        },
                    )
                }
            }
        }
        v.rect([85, 63, z - 1], [107, 71, z + 1], 4);
        v.rect([87, 64, z - 1], [105, 69, z + 1], 8);
        v.rect([91, 84, z - 1], [101, 85, z + 1], 7);
    }
    v
}
