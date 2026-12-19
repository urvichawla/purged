use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::{
    Bounds, Hsla, IntoElement, LineCap, PathBuilder, PathStyle, Pixels, Point, StrokeOptions,
    Styled, Window, canvas, hsla, point, px,
};

pub struct RingStyle {
    pub track: Hsla,
    pub rim: Hsla,
    pub well: Hsla,
    pub from: Hsla,
    pub to: Hsla,
}

impl RingStyle {
    fn blend(&self, t: f32) -> Hsla {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let mut to_h = self.to.h;
        if to_h - self.from.h > 0.5 {
            to_h -= 1.0;
        } else if self.from.h - to_h > 0.5 {
            to_h += 1.0;
        }
        hsla(
            mix(self.from.h, to_h).rem_euclid(1.0),
            mix(self.from.s, self.to.s),
            mix(self.from.l, self.to.l),
            1.0,
        )
    }
}

fn stroke(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    width: f32,
    from: f32,
    sweep: f32,
    color: Hsla,
) {
    stroke_with(
        window,
        center,
        radius,
        width,
        from,
        sweep,
        color,
        LineCap::Round,
    );
}

#[allow(clippy::too_many_arguments)]
fn stroke_with(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    width: f32,
    from: f32,
    sweep: f32,
    color: Hsla,
    cap: LineCap,
) {
    if sweep <= 0.0 || width <= 0.0 {
        return;
    }
    let steps = ((sweep / TAU) * 180.0).ceil().max(2.0) as usize;
    let at = |a: f32| {
        point(
            center.x + px(radius * a.cos()),
            center.y + px(radius * a.sin()),
        )
    };
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: cap,
        ..Default::default()
    }));
    path.move_to(at(from));
    for i in 1..=steps {
        path.line_to(at(from + sweep * i as f32 / steps as f32));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn disc(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    let mut path = PathBuilder::fill();
    let steps = 96;
    for i in 0..steps {
        let a = i as f32 / steps as f32 * TAU;
        let p = point(
            center.x + px(radius * a.cos()),
            center.y + px(radius * a.sin()),
        );
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint(window: &mut Window, bounds: Bounds<Pixels>, width: f32, filled: f32, style: &RingStyle) {
    let center = bounds.center();
    let outer = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0;
    let track_width = width + 6.0;
    let radius = outer - track_width / 2.0 - 4.0;
    let start = -FRAC_PI_2;

    disc(window, center, radius - track_width / 2.0, style.well);
    stroke(window, center, radius, track_width, start, TAU, style.track);
    stroke(
        window,
        center,
        radius + track_width / 2.0,
        1.2,
        start,
        TAU,
        style.rim,
    );
    stroke(
        window,
        center,
        radius - track_width / 2.0,
        1.0,
        start,
        TAU,
        style.rim.opacity(0.5),
    );

    let sweep = filled.clamp(0.0, 1.0) * TAU;
    if sweep <= 0.0 {
        return;
    }
    for (extra, alpha) in [(16.0, 0.07), (9.0, 0.12), (4.0, 0.2)] {
        stroke(
            window,
            center,
            radius,
            width + extra,
            start,
            sweep,
            style.blend(0.5).opacity(alpha),
        );
    }
    let full = filled >= 0.995;
    let pieces = ((sweep / TAU) * 90.0).ceil().max(1.0) as usize;
    let step = sweep / pieces as f32;
    for i in 0..pieces {
        let t = (i as f32 + 0.5) / pieces as f32;
        let overlap = if i + 1 < pieces { step * 0.25 } else { 0.0 };
        stroke_with(
            window,
            center,
            radius,
            width,
            start + step * i as f32,
            step + overlap,
            style.blend(t),
            LineCap::Butt,
        );
    }
    if !full {
        let cap = |a: f32| {
            point(
                center.x + px(radius * a.cos()),
                center.y + px(radius * a.sin()),
            )
        };
        disc(window, cap(start), width / 2.0, style.blend(0.0));
        disc(window, cap(start + sweep), width / 2.0, style.blend(1.0));
    }
    stroke(
        window,
        center,
        radius - width * 0.18,
        width * 0.22,
        start + step * 0.5,
        (sweep - step).max(0.0),
        hsla(0.0, 0.0, 1.0, 0.22),
    );
}

pub fn ring(size: f32, width: f32, filled: f32, style: RingStyle) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint(window, bounds, width, filled, &style),
    )
    .size(px(size))
    .flex_none()
}

fn paint_donut(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    width: f32,
    segments: &[(f32, Hsla)],
    track: Hsla,
) {
    let center = bounds.center();
    let outer = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0;
    let radius = outer - width / 2.0 - 10.0;
    stroke_with(
        window,
        center,
        radius,
        width,
        0.0,
        TAU,
        track,
        LineCap::Butt,
    );
    let shown: Vec<(f32, Hsla)> = segments
        .iter()
        .filter(|(share, _)| *share > 0.0)
        .map(|(share, color)| (share.clamp(0.0, 1.0) * TAU, *color))
        .collect();
    let total: f32 = shown.iter().map(|(sweep, _)| sweep).sum();
    let scale = if total > TAU { TAU / total } else { 1.0 };
    let gap = if shown.len() > 1 { 0.035 } else { 0.0 };
    let mut at = -FRAC_PI_2;
    for &(sweep, color) in &shown {
        let sweep = sweep * scale;
        for (extra, alpha) in [(14.0, 0.05), (7.0, 0.1)] {
            stroke_with(
                window,
                center,
                radius,
                width + extra,
                at,
                sweep + 0.01,
                color.opacity(alpha),
                LineCap::Butt,
            );
        }
        at += sweep;
    }
    let mut at = -FRAC_PI_2;
    for (sweep, color) in shown {
        let sweep = sweep * scale;
        let drawn = (sweep - gap).max(0.004);
        stroke_with(
            window,
            center,
            radius,
            width,
            at,
            drawn,
            color,
            LineCap::Butt,
        );
        stroke_with(
            window,
            center,
            radius + width * 0.28,
            width * 0.2,
            at,
            drawn,
            hsla(0.0, 0.0, 1.0, 0.2),
            LineCap::Butt,
        );
        at += sweep;
    }
}

pub fn donut(size: f32, width: f32, segments: Vec<(f32, Hsla)>, track: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_donut(window, bounds, width, &segments, track),
    )
    .size(px(size))
    .flex_none()
}
