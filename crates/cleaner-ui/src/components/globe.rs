use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use std::time::Instant;

use gpui::{
    Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, Styled, Window, canvas,
    div, hsla, img, point, px,
};

const VIEW_WIDTH: f32 = 900.0;
const VIEW_HEIGHT: f32 = 760.0;
const CENTER_X: f32 = 458.0;
const CENTER_Y: f32 = 402.0;
const RADIUS: f32 = 262.0;
const SPIN_SPEED: f32 = 0.12;
const SATELLITE_SPEED: f32 = 0.45;

#[derive(Clone, Copy)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

impl V3 {
    fn rot_x(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self {
            x: self.x,
            y: self.y * c - self.z * s,
            z: self.y * s + self.z * c,
        }
    }

    fn rot_y(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self {
            x: self.x * c + self.z * s,
            y: self.y,
            z: -self.x * s + self.z * c,
        }
    }

    fn rot_z(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self {
            x: self.x * c - self.y * s,
            y: self.x * s + self.y * c,
            z: self.z,
        }
    }
}

struct Ring {
    radius: f32,
    incline: f32,
    roll: f32,
    drop: f32,
    width: f32,
    back_alpha: f32,
    front_alpha: f32,
}

const RINGS: [Ring; 3] = [
    Ring {
        radius: 1.57,
        incline: 0.29,
        roll: 0.30,
        drop: -18.0,
        width: 2.6,
        back_alpha: 0.4,
        front_alpha: 0.9,
    },
    Ring {
        radius: 1.34,
        incline: 0.51,
        roll: 0.42,
        drop: 100.0,
        width: 2.2,
        back_alpha: 0.5,
        front_alpha: 0.6,
    },
    Ring {
        radius: 1.13,
        incline: 0.21,
        roll: 0.07,
        drop: -222.0,
        width: 2.0,
        back_alpha: 0.35,
        front_alpha: 0.5,
    },
];

fn clock() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

struct Frame {
    t: f32,
    tilt: f32,
    roll: f32,
    origin: Point<Pixels>,
    scale: f32,
}

impl Frame {
    fn new(bounds: Bounds<Pixels>, window: &Window) -> Self {
        let scale = f32::from(bounds.size.width) / VIEW_WIDTH;
        let mouse = window.mouse_position();
        let center = bounds.center();
        let reach = f32::from(bounds.size.width) * 1.5;
        let dx = (f32::from(mouse.x - center.x) / reach).clamp(-1.0, 1.0);
        let dy = (f32::from(mouse.y - center.y) / reach).clamp(-1.0, 1.0);
        Self {
            t: clock(),
            tilt: 0.38 + dy * 0.22,
            roll: -0.32 - dx * 0.18,
            origin: bounds.origin,
            scale,
        }
    }

    fn screen(&self, v: V3, radius: f32, drop: f32) -> Point<Pixels> {
        point(
            self.origin.x + px((CENTER_X + v.x * radius) * self.scale),
            self.origin.y + px((CENTER_Y - v.y * radius - drop) * self.scale),
        )
    }

    fn view(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            self.origin.x + px(x * self.scale),
            self.origin.y + px(y * self.scale),
        )
    }

    fn globe_point(&self, lat: f32, lon: f32) -> V3 {
        V3 {
            x: lat.cos() * lon.sin(),
            y: lat.sin(),
            z: lat.cos() * lon.cos(),
        }
        .rot_y(self.t * SPIN_SPEED)
        .rot_x(self.tilt)
        .rot_z(self.roll)
    }

    fn ring_point(&self, ring: &Ring, s: f32) -> V3 {
        let wobble = (self.t * 0.25).sin() * 0.04;
        V3 {
            x: ring.radius * s.cos(),
            y: 0.0,
            z: ring.radius * s.sin(),
        }
        .rot_x(ring.incline + (self.tilt - 0.38) * 0.5)
        .rot_z(ring.roll + wobble + (self.roll + 0.32) * 0.5)
    }
}

fn white(alpha: f32) -> Hsla {
    hsla(0.0, 0.0, 1.0, alpha)
}

fn stroke_runs(window: &mut Window, lines: &[Vec<(Point<Pixels>, bool)>], width: f32, color: Hsla) {
    let mut path = PathBuilder::stroke(px(width));
    let mut any = false;
    for line in lines {
        let mut drawing = false;
        for &(p, keep) in line {
            match (keep, drawing) {
                (true, false) => {
                    path.move_to(p);
                    drawing = true;
                }
                (true, true) => {
                    path.line_to(p);
                    any = true;
                }
                (false, _) => drawing = false,
            }
        }
    }
    if any && let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn fill_polygon(window: &mut Window, points: &[Point<Pixels>], color: Hsla) {
    if points.len() < 3 {
        return;
    }
    let mut path = PathBuilder::fill();
    path.move_to(points[0]);
    for p in &points[1..] {
        path.line_to(*p);
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn dot(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    let points: Vec<Point<Pixels>> = (0..24)
        .map(|i| {
            let a = i as f32 / 24.0 * TAU;
            point(
                center.x + px(radius * a.cos()),
                center.y + px(radius * a.sin()),
            )
        })
        .collect();
    fill_polygon(window, &points, color);
}

fn draw_rings(window: &mut Window, frame: &Frame, front: bool) {
    for ring in &RINGS {
        let points: Vec<(Point<Pixels>, bool)> = (0..=180)
            .map(|i| {
                let v = frame.ring_point(ring, i as f32 / 180.0 * TAU);
                (frame.screen(v, RADIUS, ring.drop), (v.z >= 0.0) == front)
            })
            .collect();
        let lines = [points];
        let (alpha, width) = if front {
            (ring.front_alpha, ring.width)
        } else {
            (ring.back_alpha, ring.width * 0.85)
        };
        if front {
            stroke_runs(
                window,
                &lines,
                width * 3.0 * frame.scale,
                white(alpha * 0.25),
            );
        }
        stroke_runs(window, &lines, width * frame.scale, white(alpha));
    }
    let ring = &RINGS[0];
    let v = frame.ring_point(ring, frame.t * SATELLITE_SPEED);
    if (v.z >= 0.0) == front {
        let at = frame.screen(v, RADIUS, ring.drop);
        dot(window, at, 18.0 * frame.scale, white(0.18));
        dot(window, at, 7.0 * frame.scale, white(0.95));
    }
}

fn draw_liquid(window: &mut Window, frame: &Frame, used: f32) {
    let radius = RADIUS * 0.96;
    let level = CENTER_Y + radius - 2.0 * radius * used.clamp(0.04, 0.96);
    let layers = [
        (0.0_f32, hsla(0.47, 0.75, 0.62, 0.16)),
        (1.7_f32, hsla(0.49, 0.8, 0.66, 0.24)),
    ];
    for (phase, color) in layers {
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        let mut x = CENTER_X - radius;
        while x <= CENTER_X + radius {
            let half = (radius * radius - (x - CENTER_X).powi(2)).max(0.0).sqrt();
            let wave = level
                + 7.0 * (x * 0.022 + frame.t * 1.3 + phase).sin()
                + 3.0 * (x * 0.061 - frame.t * 0.9 + phase).sin();
            let crest = wave.max(CENTER_Y - half);
            let floor = CENTER_Y + half;
            if crest < floor {
                top.push(frame.view(x, crest));
                bottom.push(frame.view(x, floor));
            }
            x += 6.0;
        }
        bottom.reverse();
        top.extend(bottom);
        fill_polygon(window, &top, color);
    }
}

fn draw_grid(window: &mut Window, frame: &Frame) {
    let radius = RADIUS * 0.985;
    let sample = |lat: f32, lon: f32| {
        let v = frame.globe_point(lat, lon);
        (frame.screen(v, radius, 0.0), v.z)
    };
    let mut lines: Vec<Vec<(Point<Pixels>, f32)>> = Vec::new();
    for m in 0..12 {
        let lon = m as f32 / 12.0 * TAU;
        lines.push(
            (0..=60)
                .map(|i| sample(-PI / 2.0 + i as f32 / 60.0 * PI, lon))
                .collect(),
        );
    }
    for lat_deg in [-60.0_f32, -30.0, 0.0, 30.0, 60.0] {
        let lat = lat_deg.to_radians();
        lines.push(
            (0..=90)
                .map(|i| sample(lat, i as f32 / 90.0 * TAU))
                .collect(),
        );
    }
    for front in [false, true] {
        let (alpha, width) = if front { (0.3, 1.3) } else { (0.09, 1.0) };
        let runs: Vec<Vec<(Point<Pixels>, bool)>> = lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|&(p, z)| (p, (z >= 0.0) == front))
                    .collect()
            })
            .collect();
        stroke_runs(window, &runs, width * frame.scale, white(alpha));
    }
}

pub fn globe(width: f32, used: f32, animate: bool) -> impl IntoElement {
    let layer = |path: &'static str| img(path).absolute().inset_0().size_full();
    div()
        .relative()
        .w(px(width))
        .h(px(width * VIEW_HEIGHT / VIEW_WIDTH))
        .child(layer("art/orb-back.svg"))
        .child(
            canvas(
                |_, _, _| {},
                |bounds, _, window, _| {
                    let frame = Frame::new(bounds, window);
                    draw_rings(window, &frame, false);
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(layer("art/orb-ball.svg"))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let frame = Frame::new(bounds, window);
                    draw_liquid(window, &frame, used);
                    draw_grid(window, &frame);
                    draw_rings(window, &frame, true);
                    if animate && window.is_window_active() {
                        window.request_animation_frame();
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(layer("art/orb-shine.svg"))
}
