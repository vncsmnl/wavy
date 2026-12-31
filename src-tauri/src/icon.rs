//! Draws the tray icon: a body of water that fills up, the reminder dot, and pause bars.

use std::sync::LazyLock;

use tauri::image::Image;
use wavy_core::{Mode, Snapshot};

pub const LEVELS: u32 = 5;
pub const FRAMES: usize = 16;
const SIZE: usize = 32;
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
/// macOS recolors tray icons, so there the water has to differ in opacity.
const OPACITY_ONLY: bool = cfg!(target_os = "macos");
const PAUSED: [u8; 3] = [0x8e, 0x8e, 0x93];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// From 0 (empty) to `LEVELS` (goal met).
    Water(u32),
    Due(u32),
    Paused,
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
        if snapshot.water_due_now || snapshot.open_break.is_some() {
            Self::Due(level)
        } else {
            Self::Water(level)
        }
    }

    pub fn is_animated(self) -> bool {
        matches!(self, Self::Water(1..=LEVELS) | Self::Due(1..=LEVELS))
    }

    pub fn image(self) -> Image<'static> {
        self.frame(0)
    }

    pub fn frame(self, index: usize) -> Image<'static> {
        self.draw(index, OPACITY_ONLY)
    }

    fn draw(self, index: usize, opacity_only: bool) -> Image<'static> {
        let level = match self {
            Self::Water(level) | Self::Due(level) => level.min(LEVELS),
            Self::Paused => 0,
        };
        let phase = (index % FRAMES) as f32 / FRAMES as f32;
        let wave_alpha: [u32; SIZE * SAMPLES] = std::array::from_fn(|column| {
            let x = sample_position(column);
            if opacity_only {
                (227.0 + 28.0 * light(x, phase)).round() as u32
            } else {
                255
            }
        });
        let empty_alpha = if opacity_only { EMPTY_ALPHA } else { 255 };
        let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
        for (i, pixel) in MASK.iter().enumerate() {
            let (rgb, opacity) = match self {
                Self::Paused => (PAUSED, u32::from(pixel.pause) * 255),
                Self::Water(_) | Self::Due(_) => {
                    let column = i % SIZE;
                    let body = pixel.water[0];
                    let water = if level == 0 {
                        [0; SAMPLES]
                    } else {
                        pixel.water[level as usize]
                    };
                    let dot = if matches!(self, Self::Due(_)) {
                        u32::from(pixel.dot)
                    } else {
                        0
                    };
                    let opacity = (0..SAMPLES)
                        .map(|i| {
                            let (body, water) = (u32::from(body[i]), u32::from(water[i]));
                            (body - water) * empty_alpha + water * wave_alpha[column * SAMPLES + i]
                        })
                        .sum::<u32>()
                        + dot * 255;
                    let total = |samples: [u8; SAMPLES]| samples.into_iter().sum::<u8>();
                    let share =
                        f32::from(total(water)) / (f32::from(total(body)) + dot as f32).max(1.0);
                    let x = column as f32 + 0.5;
                    // The light travels through the water. The body and the dot keep still.
                    let body = mix(BODY[0], BODY[1], light(x, 0.0));
                    let water = mix(WATER[0], WATER[1], light(x, phase));
                    (mix(body, water, share), opacity)
                }
            };
            let alpha = (opacity / (SAMPLES * SAMPLES) as u32) as u8;
            rgba.extend(if alpha == 0 { [0; 3] } else { rgb });
            rgba.push(alpha);
        }
        Image::new_owned(rgba, SIZE as u32, SIZE as u32)
    }
}

#[derive(Default)]
struct Coverage {
    /// Per column: the whole body at index 0, then the part under water at each level.
    water: [[u8; SAMPLES]; LEVELS as usize + 1],
    dot: u8,
    pause: u8,
}

/// The shape is shared by all frames. Only each column's opacity changes.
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
        let mut pixel = Coverage::default();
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
                for (level, coverage) in pixel.water.iter_mut().enumerate() {
                    // The same wave rises with each level and meets the edge at the goal.
                    let missing = if level == 0 {
                        0
                    } else {
                        LEVELS as usize - level
                    };
                    coverage[column] += u8::from(body && down >= top + 20.0 * missing as f32);
                }
                pixel.dot += u8::from(distance_squared(across - 172.0, down - 78.0) <= 28.0 * 28.0);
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
    fn due_state_has_a_distinct_shape_at_the_same_fill_level() {
        let snapshot = Snapshot {
            water_due_now: true,
            ..test_snapshot()
        };
        let due = Icon::of(&snapshot);
        assert_eq!(due, Icon::Due(0));
        for level in 0..=LEVELS {
            let due = Icon::Due(level).image();
            let wave = Icon::Water(level).image();
            let at = (6 * SIZE + 22) * 4 + 3;
            assert_eq!(due.rgba()[at], 255);
            assert_eq!(wave.rgba()[at], 0);
            assert_eq!(&due.rgba()[11 * SIZE * 4..], &wave.rgba()[11 * SIZE * 4..]);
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
            .map(|icon| {
                icon.draw(0, true)
                    .rgba()
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .copied()
                    .collect()
            })
            .collect();
        assert_eq!(shapes.len(), 7);
    }

    #[test]
    fn corners_are_transparent_and_empty_water_is_weaker() {
        for icon in (0..=LEVELS)
            .flat_map(|level| [Icon::Water(level), Icon::Due(level)])
            .chain([Icon::Paused])
        {
            let image = icon.image();
            for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
                let at = (y * SIZE + x) * 4;
                assert_eq!(&image.rgba()[at..at + 4], &[0; 4]);
            }
        }
        let empty = Icon::Water(0).draw(0, true);
        let full = Icon::Water(LEVELS).draw(0, true);
        let center = (18 * SIZE + 16) * 4 + 3;
        assert_eq!(empty.rgba()[center], EMPTY_ALPHA as u8);
        assert!(full.rgba()[center] >= 200);
    }

    #[test]
    fn in_color_the_body_is_solid_and_the_water_rises_inside_it() {
        let at = (18 * SIZE + 16) * 4;
        let pixel = |level| Icon::Water(level).draw(0, false).rgba()[at..at + 4].to_vec();
        assert_eq!(pixel(0)[..], [0x4a, 0xce, 0xfd, 255]);
        assert_eq!(pixel(LEVELS)[..], [0x0a, 0x82, 0xfc, 255]);
        let images: std::collections::HashSet<Vec<u8>> = (0..=LEVELS)
            .map(|level| Icon::Water(level).draw(0, false).rgba().to_vec())
            .collect();
        assert_eq!(images.len(), LEVELS as usize + 1);
        let frames: std::collections::HashSet<Vec<u8>> = (0..FRAMES)
            .map(|i| Icon::Water(1).draw(i, false).rgba().to_vec())
            .collect();
        assert_eq!(frames.len(), FRAMES);
    }

    #[test]
    fn only_nonempty_water_animates_and_the_loop_takes_even_steps() {
        for icon in [
            Icon::Paused,
            Icon::Water(0),
            Icon::Due(0),
            Icon::Water(LEVELS + 1),
        ] {
            assert!(!icon.is_animated());
        }
        for icon in (1..=LEVELS).flat_map(|level| [Icon::Water(level), Icon::Due(level)]) {
            assert!(icon.is_animated());
            let frames: Vec<_> = (0..=FRAMES).map(|i| icon.draw(i, true)).collect();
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
            // A wrap is one phase step, with no jump in the dot or water silhouette.
            assert!(
                frames
                    .windows(2)
                    .all(|pair| (1..=10).contains(&change(pair)))
            );
            let dot = (6 * SIZE + 22) * 4 + 3;
            assert!(
                frames
                    .iter()
                    .all(|frame| frame.rgba()[dot] == frames[0].rgba()[dot])
            );
        }
    }
}
