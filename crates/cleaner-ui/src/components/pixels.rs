use gpui::{
    Bounds, Corners, Hsla, IntoElement, Pixels, Styled, Window, canvas, fill, point, px, quad,
    size, transparent_black,
};

const CELL: f32 = 4.0;
const EDGE: f32 = 0.34;
const DUST: f32 = 7.0;
const SPREAD: f32 = 0.55;

const BAYER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

fn threshold(x: usize, y: usize) -> f32 {
    (BAYER[y % 8][x % 8] as f32 + 0.5) / 64.0
}

fn coverage(progress: f32, along: f32) -> f32 {
    ((progress * (1.0 + EDGE) - along) / EDGE).clamp(0.0, 1.0)
}

fn lit(progress: f32, along: f32, x: usize, y: usize) -> bool {
    progress > 0.0 && coverage(progress, along) >= threshold(x, y)
}

fn inside(x: f32, y: f32, w: f32, h: f32, radius: f32) -> bool {
    let dx = (radius - x).max(x - (w - radius)).max(0.0);
    let dy = (radius - y).max(y - (h - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

fn cell_inside(x: usize, y: usize, w: f32, h: f32, radius: f32) -> bool {
    let (left, top) = (x as f32 * CELL, y as f32 * CELL);
    let (right, bottom) = ((left + CELL).min(w), (top + CELL).min(h));
    [(left, top), (right, top), (left, bottom), (right, bottom)]
        .into_iter()
        .all(|(x, y)| inside(x, y, w, h, radius))
}

pub fn dither_fill(
    progress: f32,
    radius: f32,
    color: Hsla,
    spark: Hsla,
    dithered: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if progress <= 0.0 {
                return;
            }
            if dithered && progress < 1.0 {
                paint_dither(bounds, progress, radius, color, spark, window);
            } else {
                let filled = Bounds::new(
                    bounds.origin,
                    size(bounds.size.width * progress.min(1.0), bounds.size.height),
                );
                window.paint_quad(quad(
                    filled,
                    px(radius),
                    color,
                    px(0.0),
                    transparent_black(),
                    Default::default(),
                ));
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

fn paint_dither(
    bounds: Bounds<Pixels>,
    progress: f32,
    radius: f32,
    color: Hsla,
    spark: Hsla,
    window: &mut Window,
) {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let cols = (w / CELL).ceil() as usize;
    let rows = (h / CELL).ceil() as usize;
    let solid = (0..cols)
        .take_while(|&x| coverage(progress, x as f32 / cols as f32) >= 1.0)
        .count();
    let solid = if solid as f32 * CELL >= radius {
        solid
    } else {
        0
    };
    if solid > 0 {
        window.paint_quad(quad(
            Bounds::new(
                bounds.origin,
                size(px((solid as f32 * CELL).min(w)), bounds.size.height),
            ),
            Corners {
                top_left: px(radius),
                bottom_left: px(radius),
                ..Default::default()
            },
            color,
            px(0.0),
            transparent_black(),
            Default::default(),
        ));
    }
    let mut block = |x: usize, y: usize, count: usize, color: Hsla| {
        let left = x as f32 * CELL;
        let top = y as f32 * CELL;
        let wide = (count as f32 * CELL).min(w - left);
        let tall = CELL.min(h - top);
        window.paint_quad(fill(
            Bounds::new(
                bounds.origin + point(px(left), px(top)),
                size(px(wide), px(tall)),
            ),
            color,
        ));
    };
    for y in 0..rows {
        let mut run = 0;
        for x in solid..=cols {
            let along = x as f32 / cols as f32;
            let on = x < cols && lit(progress, along, x, y) && cell_inside(x, y, w, h, radius);
            let reach = coverage(progress, along);
            let fresh = on && reach < 1.0 && reach < threshold(x, y) + 0.1;
            if on && !fresh {
                run += 1;
                continue;
            }
            if run > 0 {
                block(x - run, y, run, color);
                run = 0;
            }
            if fresh {
                block(x, y, 1, spark);
            }
        }
    }
}

fn noise(x: usize, y: usize, salt: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add((y as u32).wrapping_mul(0x85EB_CA77))
        .wrapping_add(salt.wrapping_mul(0xC2B2_AE3D));
    n ^= n >> 15;
    n = n.wrapping_mul(0x2C1B_3C6D);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297A_2D39);
    n ^= n >> 15;
    (n >> 8) as f32 / (1u32 << 24) as f32
}

pub fn fading(progress: f32) -> f32 {
    let t = (progress * 2.0).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

pub fn dust(progress: f32, salt: u32, colors: [Hsla; 3]) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if !(0.0..1.0).contains(&progress)
                || progress == 0.0
                || !window.content_mask().bounds.intersects(&bounds)
            {
                return;
            }
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let cols = (w / DUST).floor() as usize;
            let rows = (h / DUST).floor() as usize;
            for y in 0..rows {
                for x in 0..cols {
                    let along = x as f32 / cols.max(1) as f32;
                    let density = if along < 0.4 {
                        0.5
                    } else if along > 0.85 {
                        0.42
                    } else {
                        0.16
                    };
                    if noise(x, y, salt) > density {
                        continue;
                    }
                    let start = along * SPREAD * 0.7 + noise(x, y, salt + 1) * SPREAD * 0.3;
                    let life = (progress - start) / (1.0 - SPREAD);
                    if !(0.0..1.0).contains(&life) {
                        continue;
                    }
                    let side = (DUST - 1.0) * (1.0 - life * 0.75);
                    let drift = life * life;
                    let left = x as f32 * DUST + drift * (14.0 + 46.0 * noise(x, y, salt + 2));
                    let top = y as f32 * DUST + drift * (noise(x, y, salt + 3) - 0.7) * 44.0;
                    let pick = (noise(x, y, salt + 4) * 3.0) as usize;
                    let strength = (life * 8.0).min(1.0) * (1.0 - life);
                    window.paint_quad(fill(
                        Bounds::new(
                            bounds.origin + point(px(left), px(top)),
                            size(px(side), px(side)),
                        ),
                        colors[pick.min(2)].opacity(strength),
                    ));
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(progress: f32) -> usize {
        (0..11)
            .flat_map(|y| (0..50).map(move |x| (x, y)))
            .filter(|&(x, y)| lit(progress, x as f32 / 50.0, x, y))
            .count()
    }

    #[test]
    fn the_fill_starts_empty_only_grows_and_ends_full() {
        assert_eq!(count(0.0), 0);
        assert_eq!(count(1.0), 550);
        let steps: Vec<usize> = (0..=20).map(|i| count(i as f32 / 20.0)).collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
        assert!(steps[10] > 150 && steps[10] < 450);
    }

    #[test]
    fn corners_stay_round() {
        assert!(!inside(1.0, 1.0, 100.0, 44.0, 10.0));
        assert!(inside(10.0, 1.0, 100.0, 44.0, 10.0));
        assert!(inside(50.0, 22.0, 100.0, 44.0, 10.0));
        assert!(!cell_inside(0, 0, 100.0, 44.0, 10.0));
        assert!(cell_inside(0, 5, 100.0, 44.0, 10.0));
    }

    #[test]
    fn noise_is_spread_out() {
        let all: Vec<f32> = (0..1000).map(|i| noise(i % 50, i / 50, 3)).collect();
        let mean = all.iter().sum::<f32>() / 1000.0;
        assert!((0.45..0.55).contains(&mean));
        assert!(all.iter().all(|n| (0.0..1.0).contains(n)));
    }
}
