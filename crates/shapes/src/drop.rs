//! A ball that turns into a drop.

pub type Point = (f32, f32);

/// The outline: where it starts, and four curves with two control points and an end each. It fills a box `d` wide
/// around x = 0 that reaches from y = 0 down to `d`. With `k` = 0 it is a ball, with 1 a drop with its tip at
/// the top or at the bottom. The curves are the same ones throughout, so any two outlines that lean the same way
/// blend into each other.
pub fn outline(d: f32, k: f32, tip_up: bool) -> (Point, [[Point; 3]; 4]) {
    /// How far control points are from the ends of a quarter of a circle.
    const Q: f32 = 0.552_285;
    let k = k.clamp(0.0, 1.0);
    let mix = |ball: (f32, f32), drop: (f32, f32)| {
        let (x, y) = (ball.0 + (drop.0 - ball.0) * k, ball.1 + (drop.1 - ball.1) * k);
        (x * d, if tip_up { y * d } else { (1.0 - y) * d })
    };
    // The round part of the drop sits at the other end of the box.
    let (r, m) = (0.34, 0.66);
    let tip = mix((0.0, 0.0), (0.0, 0.0));
    let side = |s: f32| {
        let neck = mix((s * 0.5 * Q, 0.0), (s * 0.035, 0.26));
        let shoulder = mix((s * 0.5, 0.5 - 0.5 * Q), (s * r, m - 0.27));
        let waist = mix((s * 0.5, 0.5), (s * r, m));
        let hip = mix((s * 0.5, 0.5 + 0.5 * Q), (s * r, m + r * Q));
        let heel = mix((s * 0.5 * Q, 1.0), (s * r * Q, 1.0));
        (neck, shoulder, waist, hip, heel)
    };
    let (a, b, end) = (side(1.0), side(-1.0), mix((0.0, 1.0), (0.0, 1.0)));
    (tip, [[a.0, a.1, a.2], [a.3, a.4, end], [b.4, b.3, b.2], [b.1, b.0, tip]])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn along(d: f32, k: f32, up: bool) -> Vec<(f32, f32)> {
        let (mut p, curves) = outline(d, k, up);
        let mut out = vec![];
        for [a, b, c] in curves {
            for i in 0..50 {
                let t = i as f32 / 50.0;
                let u = 1.0 - t;
                let at = |p: f32, a: f32, b: f32, c: f32| u * u * u * p + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * c;
                out.push((at(p.0, a.0, b.0, c.0), at(p.1, a.1, b.1, c.1)));
            }
            p = c;
        }
        out
    }
    #[test]
    fn starts_as_a_ball() {
        assert!(along(48.0, 0.0, true).iter().chain(&along(48.0, 0.0, false)).all(|(x, y)| (x.hypot(y - 24.0) - 24.0).abs() < 0.05));
    }
    #[test]
    fn the_drop_stays_in_its_box_and_has_its_tip_behind() {
        for up in [true, false] {
            let v = along(48.0, 1.0, up);
            assert!(v.iter().all(|(x, y)| x.abs() <= 24.0 && (-0.01..=48.01).contains(y)));
            let wide = |from: f32, to: f32| v.iter().filter(|p| (from..to).contains(&p.1)).map(|p| p.0.abs()).fold(0.0, f32::max);
            let (tip, belly) = if up { (wide(0.0, 8.0), wide(24.0, 48.0)) } else { (wide(40.0, 48.0), wide(0.0, 24.0)) };
            assert!(tip < 5.0 && belly > 15.0, "tip {tip}, belly {belly}");
        }
    }
}
