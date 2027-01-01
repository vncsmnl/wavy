//! Draws the tray icon: a body of water that fills up, a dot that acts out each kind of
//! reminder, and pause bars.

use std::sync::LazyLock;

use tauri::image::Image;
use wavy_core::{BreakKind, Mode, Snapshot};

pub const LEVELS: u32 = 5;
const FRAMES: usize = 16;
/// Signs move slowly enough to follow.
pub const SIGN_FRAMES: usize = 32;
const SIZE: usize = 32;
/// See-through pixels around the drawing. macOS stretches the image to the 22 points of the menu bar,
/// where its own icons are about 16 points tall.
const MARGIN: usize = if cfg!(target_os = "macos") { 4 } else { 0 };
/// Each pixel averages this many samples per side, which smooths the edges.
const SAMPLES: usize = 4;

/// Pixels per unit of the logo drawing.
const SCALE: f32 = 0.1475;

/// The logo gradient: the first blue at both sides, the lighter one in the middle.
const BODY: [[u8; 3]; 2] = [[0x14, 0xa4, 0xf2], [0x4a, 0xce, 0xfd]];
/// The water that rises inside the body.
const WATER: [[u8; 3]; 2] = [[0x00, 0x5f, 0xdc], [0x0a, 0x82, 0xfc]];
/// The body without water, where the system shows only opacity.
const EMPTY_ALPHA: u32 = 140;
/// The dot of the logo, in pixels.
const DOT: (f32, f32) = (22.5, 6.7);
const DOT_RADIUS: f32 = 4.13;
/// Where the drop hangs from, in pixels.
const PIVOT: (f32, f32) = (22.3, 1.7);
/// macOS recolors tray icons, so there the water has to differ in opacity.
const OPACITY_ONLY: bool = cfg!(target_os = "macos");
const PAUSED: [u8; 3] = [0x8e, 0x8e, 0x93];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// From 0 (empty) to `LEVELS` (goal met).
    Water(u32),
    /// The same water, with the dot of the logo.
    Reminder(u32, Sign),
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Water,
    Eyes,
    Stretch,
    Move,
}

impl From<BreakKind> for Sign {
    fn from(kind: BreakKind) -> Self {
        match kind {
            BreakKind::Eyes => Self::Eyes,
            BreakKind::Posture => Self::Stretch,
            BreakKind::Move => Self::Move,
        }
    }
}

impl Icon {
    pub fn of(snapshot: &Snapshot) -> Self {
        if snapshot.paused.is_some() {
            return Self::Paused;
        }
        // A passive diary shows no progress, even when an old goal is on file.
        let level = match (snapshot.mode, snapshot.goal_ml) {
            (Mode::Active, Some(goal)) if goal > 0 => snapshot.pure_ml.min(goal) * LEVELS / goal,
            _ => 0,
        };
        // The same order as the widget: a water notification waiting for an answer comes first.
        if snapshot.open_notice_id.is_some() {
            Self::Reminder(level, Sign::Water)
        } else if let Some(open) = &snapshot.open_break {
            Self::Reminder(level, open.kind.into())
        } else if snapshot.water_due_now {
            Self::Reminder(level, Sign::Water)
        } else {
            Self::Water(level)
        }
    }

    /// The same icon with another sign.
    pub fn with_sign(self, sign: Sign) -> Self {
        match self {
            Self::Water(level) | Self::Reminder(level, _) => Self::Reminder(level, sign),
            Self::Paused => Self::Paused,
        }
    }

    /// One loop with the sign moving. Empty when nothing moves.
    pub fn frames(self) -> Vec<Image<'static>> {
        let count = match self {
            Self::Water(1..=LEVELS) => FRAMES,
            Self::Reminder(..) => SIGN_FRAMES,
            Self::Water(_) | Self::Paused => 0,
        };
        (0..count).map(|i| self.shown(i, i)).collect()
    }

    /// One loop with the sign at rest, where only the water moves.
    pub fn resting_frames(self) -> Vec<Image<'static>> {
        match self {
            Self::Reminder(1..=LEVELS, _) => (0..FRAMES).map(|i| self.shown(i, 0)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn image(self) -> Image<'static> {
        self.shown(0, 0)
    }

    /// One frame the way this system needs it.
    fn shown(self, water_index: usize, sign_index: usize) -> Image<'static> {
        with_margin(&self.draw(water_index, sign_index, OPACITY_ONLY), MARGIN)
    }

    fn draw(self, water_index: usize, sign_index: usize, opacity_only: bool) -> Image<'static> {
        let (level, dot) = match self {
            Self::Water(level) => (level.min(LEVELS), None),
            Self::Reminder(level, sign) => (level.min(LEVELS), Some(Dot::new(sign, sign_index))),
            Self::Paused => (0, None),
        };
        let phase = (water_index % FRAMES) as f32 / FRAMES as f32;
        let empty_alpha = if opacity_only { EMPTY_ALPHA } else { 255 };
        let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
        for (i, pixel) in MASK.iter().enumerate() {
            let x = (i % SIZE) as f32 + 0.5;
            let shine = light(x, phase);
            let water_alpha = if opacity_only {
                (227.0 + 28.0 * shine).round() as u32
            } else {
                255
            };
            let (mut pale, mut deep, mut opacity) = (0_u32, 0_u32, 0_u32);
            for (sample, &from) in pixel.water.iter().enumerate() {
                if from <= LEVELS {
                    if from <= level {
                        (deep, opacity) = (deep + 1, opacity + water_alpha);
                    } else {
                        (pale, opacity) = (pale + 1, opacity + empty_alpha);
                    }
                    continue;
                }
                let x = sample_position(i % SIZE * SAMPLES + sample % SAMPLES);
                let y = sample_position(i / SIZE * SAMPLES + sample / SAMPLES);
                if dot.as_ref().is_some_and(|dot| dot.covers(x, y)) {
                    (pale, opacity) = (pale + 1, opacity + 255);
                }
            }
            // The light travels through the water. Everything else keeps still.
            let mut color = mix(
                mix(BODY[0], BODY[1], light(x, 0.0)),
                mix(WATER[0], WATER[1], shine),
                deep as f32 / (pale + deep).max(1) as f32,
            );
            if matches!(self, Self::Paused) {
                (color, opacity) = (PAUSED, u32::from(pixel.pause) * 255);
            }
            let alpha = (opacity / (SAMPLES * SAMPLES) as u32) as u8;
            rgba.extend(if alpha == 0 { [0; 3] } else { color });
            rgba.push(alpha);
        }
        Image::new_owned(rgba, SIZE as u32, SIZE as u32)
    }
}

fn with_margin(image: &Image<'_>, margin: usize) -> Image<'static> {
    let size = SIZE + 2 * margin;
    let mut rgba = vec![0; size * size * 4];
    for (y, row) in image.rgba().chunks(SIZE * 4).enumerate() {
        let start = ((y + margin) * size + margin) * 4;
        rgba[start..start + row.len()].copy_from_slice(row);
    }
    Image::new_owned(rgba, size as u32, size as u32)
}

/// The dot of the logo at one moment. It acts out the reminder in the space above the water.
struct Dot {
    x: f32,
    y: f32,
    /// Half of its width and height.
    size: (f32, f32),
    /// Pointed at the top, like a drop, and turned around `PIVOT` by this angle.
    drop: Option<f32>,
    /// Where a see-through pupil looks, from the middle of the dot.
    pupil: Option<f32>,
}

impl Dot {
    /// Frame 0 is also the still image.
    fn new(sign: Sign, index: usize) -> Self {
        let phase = (index % SIGN_FRAMES) as f32 / SIGN_FRAMES as f32;
        let turn = std::f32::consts::TAU * phase;
        let rest = Self {
            x: DOT.0,
            y: DOT.1,
            size: (DOT_RADIUS, DOT_RADIUS),
            drop: None,
            pupil: None,
        };
        match sign {
            // It hangs from its tip and swings like a pendant.
            Sign::Water => Self {
                x: PIVOT.0,
                y: PIVOT.1 + 6.5,
                size: (3.9, 3.9),
                drop: Some(0.5 * turn.sin()),
                ..rest
            },
            // It looks to both sides and blinks.
            Sign::Eyes => {
                let shut = (-((phase - 0.5) / 0.045).powi(2)).exp();
                Self {
                    size: (4.6, 4.4 - 3.4 * shut),
                    pupil: (shut < 0.4).then_some(1.9 * turn.sin()),
                    ..rest
                }
            }
            // It stretches up, then to the sides.
            Sign::Stretch => {
                let tall = turn.cos();
                Self {
                    size: (DOT_RADIUS - 1.6 * tall, DOT_RADIUS + 1.6 * tall),
                    ..rest
                }
            }
            // It rolls from side to side in the hollow of the wave.
            Sign::Move => {
                let x = DOT.0 - 0.6 + 4.2 * turn.sin();
                Self {
                    x,
        let (x, y) = match self.drop {
            Some(angle) => turned_back(x, y, angle),
            None => (x, y),
        };
                    y: 9.7 - 0.2 * (x - DOT.0 + 0.6).powi(2),
                    ..rest
                }
            }
        }
    }

    fn covers(&self, x: f32, y: f32) -> bool {
        let (dx, dy) = (x - self.x, y - self.y);
        let (width, height) = self.size;
        let round = distance_squared(dx / width, dy / height) <= 1.0;
        // The sides of the point touch the circle.
        let point = self.drop.is_some()
            && (-1.75 * width..-0.57 * width).contains(&dy)
/// Undoes a turn around `PIVOT`.
fn turned_back(x: f32, y: f32, angle: f32) -> (f32, f32) {
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (x - PIVOT.0, y - PIVOT.1);
    (PIVOT.0 + cos * dx + sin * dy, PIVOT.1 - sin * dx + cos * dy)
}

            && dx.abs() <= (dy + 1.75 * width) * 0.696;
        let pupil = self
            .pupil
            .is_some_and(|look| distance_squared(dx - look, dy) <= 1.75 * 1.75);
        (round || point) && !pupil
    }
}

struct Coverage {
    /// Per sample: the first level whose water covers it. Beyond `LEVELS` outside the body.
    water: [u32; SAMPLES * SAMPLES],
    pause: u8,
}

/// The body is shared by all frames.
static MASK: LazyLock<[Coverage; SIZE * SIZE]> = LazyLock::new(|| {
    // The upper edge of docs/assets/icon.svg, in its own units. A circle closes it below.
    let curves = [
        [(28.0, 132.0), (28.0, 102.0), (50.0, 83.0), (78.0, 83.0)],
        [(78.0, 83.0), (122.0, 83.0), (124.0, 142.0), (168.0, 142.0)],
        [
            (168.0, 142.0),
            (184.0, 142.0),
            (196.0, 133.0),
            (205.0, 118.0),
        ],
        [
            (205.0, 118.0),
            (212.0, 106.0),
            (226.0, 110.0),
            (227.7, 124.0),
        ],
    ];
    let edge: Vec<(f32, f32)> = curves
        .into_iter()
        .flat_map(|[a, b, c, d]| {
            (0..=48).map(move |step| {
                let t = step as f32 / 48.0;
                let u = 1.0 - t;
                let axis = |a, b, c, d| {
                    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                };
                (axis(a.0, b.0, c.0, d.0), axis(a.1, b.1, c.1, d.1))
            })
        })
        .collect();
    let surface = |x: f32| {
        edge.iter()
            .find(|point| point.0 >= x)
            .map_or(132.0, |point| point.1)
    };
    std::array::from_fn(|i| {
        let mut pixel = Coverage {
            water: [LEVELS + 1; SAMPLES * SAMPLES],
            pause: 0,
        };
        for column in 0..SAMPLES {
            let x = sample_position(i % SIZE * SAMPLES + column);
            let across = (x - 16.0) / SCALE + 128.0;
            let top = surface(across);
            for row in 0..SAMPLES {
                let y = sample_position(i / SIZE * SAMPLES + row);
                let down = (y - 16.0) / SCALE + 141.0;
                let body = down >= top
                    && (across - 128.0).abs() <= 100.0
                    && (down <= 132.0
                        || distance_squared(across - 128.0, down - 132.0) <= 100.0 * 100.0);
                if body {
                    // The same wave rises with each level and meets the edge at the goal.
                    let depth = ((down - top) / 20.0) as u32;
                    pixel.water[row * SAMPLES + column] = LEVELS - depth.min(LEVELS - 1);
                }
                pixel.pause += u8::from(
                    (7.0..25.0).contains(&y)
                        && ((8.0..14.0).contains(&x) || (18.0..24.0).contains(&x)),
                );
            }
        }
        pixel
    })
});

/// From 0 to 1, brightest in the middle at phase 0.
fn light(x: f32, phase: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::TAU * (x / SIZE as f32 - phase)).cos()
}

fn mix(from: [u8; 3], to: [u8; 3], share: f32) -> [u8; 3] {
    std::array::from_fn(|i| {
        let (from, to) = (f32::from(from[i]), f32::from(to[i]));
        (from + (to - from) * share).round() as u8
    })
}

fn sample_position(index: usize) -> f32 {
    (index as f32 + 0.5) / SAMPLES as f32
}

fn distance_squared(dx: f32, dy: f32) -> f32 {
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_snapshot;

    const SIGNS: [Sign; 4] = [Sign::Water, Sign::Eyes, Sign::Stretch, Sign::Move];

    fn with(pure_ml: u32, goal_ml: Option<u32>) -> Icon {
        Icon::of(&Snapshot {
            pure_ml,
            goal_ml,
            ..test_snapshot()
        })
    }

    #[test]
    fn full_only_when_the_goal_is_met_and_never_beyond() {
        assert_eq!(with(0, Some(2000)), Icon::Water(0));
        assert_eq!(with(1000, Some(2000)), Icon::Water(2));
        assert_eq!(with(1999, Some(2000)), Icon::Water(4));
        assert_eq!(with(2000, Some(2000)), Icon::Water(5));
        assert_eq!(with(9000, Some(2000)), Icon::Water(5));
        assert_eq!(with(500, None), Icon::Water(0));
    }

    #[test]
    fn each_reminder_has_its_own_sign_and_a_pause_hides_it() {
        let mut snapshot = Snapshot {
            water_due_now: true,
            ..test_snapshot()
        };
        assert_eq!(Icon::of(&snapshot), Icon::Reminder(0, Sign::Water));
        for (kind, sign) in [
            (BreakKind::Eyes, Sign::Eyes),
            (BreakKind::Posture, Sign::Stretch),
            (BreakKind::Move, Sign::Move),
        ] {
            snapshot.open_break = Some(wavy_core::OpenBreak {
                id: "break:1".into(),
                kind,
                message_id: String::new(),
                can_snooze: true,
            });
            assert_eq!(Icon::of(&snapshot), Icon::Reminder(0, sign));
        }
        snapshot.open_notice_id = Some("water".into());
        assert_eq!(Icon::of(&snapshot), Icon::Reminder(0, Sign::Water));
        snapshot.paused = Some(wavy_core::Paused { until_ms: None });
        assert_eq!(Icon::of(&snapshot), Icon::Paused);
    }

    #[test]
    fn a_sign_moves_over_water_that_keeps_its_level() {
        for sign in SIGNS {
            let icon = Icon::Reminder(3, sign);
            assert_eq!(icon.frames().len(), SIGN_FRAMES);
            assert_eq!(icon.resting_frames().len(), FRAMES);
            assert_eq!(icon.resting_frames()[0].rgba(), icon.frames()[0].rgba());
            assert!(Icon::Reminder(0, sign).resting_frames().is_empty());
            for opacity_only in [false, true] {
                let draw = |index| icon.draw(0, index, opacity_only);
                assert_eq!(draw(0).rgba(), draw(SIGN_FRAMES).rgba());
                assert!((1..SIGN_FRAMES).any(|i| draw(i).rgba() != draw(0).rgba()));
                let water = Icon::Water(3).draw(0, 0, opacity_only);
                let solid = Icon::Water(3).draw(0, 0, false);
                for index in 0..SIGN_FRAMES {
                    // The dot never covers the logo. Only at the edge do they share pixels.
                    let frame = draw(index);
                    let pixels = water.rgba().chunks(4).zip(frame.rgba().chunks(4));
    #[test]
    fn the_drop_swings_whole_between_the_edges_and_the_wave() {
        let count = (SIZE * SAMPLES) as i32;
        let position = |index: i32| (index as f32 + 0.5) / SAMPLES as f32;
        let is_body = |column: i32, row: i32| {
            let (column, row) = (column as usize, row as usize);
            let pixel = &MASK[row / SAMPLES * SIZE + column / SAMPLES];
            pixel.water[row % SAMPLES * SAMPLES + column % SAMPLES] <= LEVELS
        };
        let middle = |index| {
            let dot = Dot::new(Sign::Water, index);
            let (mut samples, mut sum) = (0, 0.0);
            // Beyond the image too, to notice a cut.
            for row in -count..2 * count {
                for column in -count..2 * count {
                    if !dot.covers(position(column), position(row)) {
                        continue;
                    }
                    let inside = 1..count - 1;
                    assert!(inside.contains(&column) && inside.contains(&row), "{index}");
                    for (x, y) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        assert!(!is_body(column + x, row + y), "{index}");
                    }
                    samples += 1;
                    sum += position(column);
                }
            }
            (samples, sum / samples as f32)
        };
        let (sizes, middles): (Vec<i32>, Vec<f32>) = (0..SIGN_FRAMES).map(middle).unzip();
        // Nothing is lost on the way, apart from rounding at the edge.
        assert!(sizes[0] > 800 && sizes.iter().all(|size| (size - sizes[0]).abs() < 20));
        assert!((middles[0] - PIVOT.0).abs() < 0.1);
        // No jump, also from the last frame to the first.
        let next = middles.iter().cycle().skip(1);
        let mut steps = middles.iter().zip(next);
        assert!(steps.all(|(from, to)| (from - to).abs() < 0.8));
        // To one side, through the middle, to the other.
        assert!((middles[8] - PIVOT.0) * (middles[24] - PIVOT.0) < -4.0);
        assert!((middles[16] - PIVOT.0).abs() < 0.1);
    }

                    let mut inside = pixels.zip(solid.rgba().chunks(4));
                    assert!(inside.all(|((water, frame), solid)| solid[3] < 255 || water == frame));
                }
            }
        }
    }

    #[test]
    fn a_passive_diary_shows_no_progress() {
        let passive = Snapshot {
            mode: Mode::Passive,
            pure_ml: 1500,
            goal_ml: Some(2000),
            ..test_snapshot()
        };
        assert_eq!(Icon::of(&passive), Icon::Water(0));
    }

    #[test]
    fn every_state_draws_a_different_shape() {
        // Opacity only, because that is all macOS shows.
        let shapes: std::collections::HashSet<Vec<u8>> = (0..=LEVELS)
            .map(Icon::Water)
            .chain([Icon::Paused])
            .chain(SIGNS.map(|sign| Icon::Reminder(0, sign)))
            .map(|icon| {
                icon.draw(0, 0, true)
                    .rgba()
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .copied()
                    .collect()
            })
            .collect();
        assert_eq!(shapes.len(), 11);
    }

    #[test]
    fn corners_are_transparent_and_empty_water_is_weaker() {
        for icon in (0..=LEVELS).map(Icon::Water).chain([Icon::Paused]) {
            let image = icon.draw(0, 0, OPACITY_ONLY);
            for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
                let at = (y * SIZE + x) * 4;
                assert_eq!(&image.rgba()[at..at + 4], &[0; 4]);
            }
        }
        let empty = Icon::Water(0).draw(0, 0, true);
        let full = Icon::Water(LEVELS).draw(0, 0, true);
        let center = (18 * SIZE + 16) * 4 + 3;
        assert_eq!(empty.rgba()[center], EMPTY_ALPHA as u8);
        assert!(full.rgba()[center] >= 200);
    }

    #[test]
    fn a_margin_surrounds_the_drawing_without_changing_it() {
        let drawing = Icon::Water(3).draw(0, 0, true);
        assert_eq!(with_margin(&drawing, 0).rgba(), drawing.rgba());
        let framed = with_margin(&drawing, 4);
        assert_eq!((framed.width(), framed.height()), (40, 40));
        for (i, pixel) in framed.rgba().chunks(4).enumerate() {
            let (x, y) = (i % 40, i / 40);
            if (4..36).contains(&x) && (4..36).contains(&y) {
                let at = ((y - 4) * SIZE + x - 4) * 4;
                assert_eq!(pixel, &drawing.rgba()[at..at + 4]);
            } else {
                assert_eq!(pixel, [0; 4]);
            }
        }
    }

    #[test]
    fn in_color_the_body_is_solid_and_the_water_rises_inside_it() {
        let at = (18 * SIZE + 16) * 4;
        let pixel = |level| Icon::Water(level).draw(0, 0, false).rgba()[at..at + 4].to_vec();
        assert_eq!(pixel(0)[..], [0x4a, 0xce, 0xfd, 255]);
        assert_eq!(pixel(LEVELS)[..], [0x0a, 0x82, 0xfc, 255]);
        let images: std::collections::HashSet<Vec<u8>> = (0..=LEVELS)
            .map(|level| Icon::Water(level).draw(0, 0, false).rgba().to_vec())
            .collect();
        assert_eq!(images.len(), LEVELS as usize + 1);
        let frames: std::collections::HashSet<Vec<u8>> = (0..FRAMES)
            .map(|i| Icon::Water(1).draw(i, 0, false).rgba().to_vec())
            .collect();
        assert_eq!(frames.len(), FRAMES);
    }

    #[test]
    fn only_nonempty_water_animates_and_the_loop_takes_even_steps() {
        for icon in [Icon::Paused, Icon::Water(0), Icon::Water(LEVELS + 1)] {
            assert!(icon.frames().is_empty());
        }
        for icon in (1..=LEVELS).map(Icon::Water) {
            assert_eq!(icon.frames().len(), FRAMES);
            let frames: Vec<_> = (0..=FRAMES).map(|i| icon.draw(i, 0, true)).collect();
            assert_eq!(frames[FRAMES].rgba(), frames[0].rgba());
            for (i, frame) in frames[..FRAMES].iter().enumerate() {
                assert!(frames[..i].iter().all(|other| other.rgba() != frame.rgba()));
            }
            let change = |pair: &[Image<'_>]| {
                pair[0]
                    .rgba()
                    .iter()
                    .zip(pair[1].rgba())
                    .skip(3)
                    .step_by(4)
                    .map(|(&a, &b)| a.abs_diff(b))
                    .max()
                    .unwrap()
            };
            // A wrap is one phase step, with no jump in the silhouette.
            assert!(
                frames
                    .windows(2)
                    .all(|pair| (1..=10).contains(&change(pair)))
            );
        }
    }
}
