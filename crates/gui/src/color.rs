//! Score color: continuous HSL gradient (SPEC §6.3).

use egui::Color32;

/// (score, hue°, saturation, lightness) gradient stops.
const STOPS: [(f32, f32, f32, f32); 3] = [
    (0.0, 217.0, 0.91, 0.60),
    (100.0, 142.0, 0.71, 0.45),
    (120.0, 0.0, 0.84, 0.60),
];

/// Blue at 0, green at 100, red from 120; linear in HSL between stops.
pub fn score_color(score: u64) -> Color32 {
    let x = (score.min(120)) as f32;
    let (a, b) = if x <= STOPS[1].0 {
        (STOPS[0], STOPS[1])
    } else {
        (STOPS[1], STOPS[2])
    };
    let t = (x - a.0) / (b.0 - a.0);
    let lerp = |p: f32, q: f32| p + (q - p) * t;
    hsl_to_color32(lerp(a.1, b.1), lerp(a.2, b.2), lerp(a.3, b.3))
}

/// HSL (hue in degrees, saturation and lightness in 0..=1) to an opaque color.
pub fn hsl_to_color32(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(to8(r), to8(g), to8(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_pure_red() {
        assert_eq!(hsl_to_color32(0.0, 1.0, 0.5), Color32::from_rgb(255, 0, 0));
    }

    #[test]
    fn stops() {
        assert_eq!(score_color(0), hsl_to_color32(217.0, 0.91, 0.60));
        assert_eq!(score_color(100), hsl_to_color32(142.0, 0.71, 0.45));
        assert_eq!(score_color(120), hsl_to_color32(0.0, 0.84, 0.60));
    }

    #[test]
    fn interpolates_between_stops() {
        assert_eq!(score_color(50), hsl_to_color32(179.5, 0.81, 0.525));
        assert_eq!(score_color(110), hsl_to_color32(71.0, 0.775, 0.525));
    }

    #[test]
    fn clamps_above_120() {
        assert_eq!(score_color(150), score_color(120));
        assert_eq!(score_color(10_000), score_color(120));
    }
}
