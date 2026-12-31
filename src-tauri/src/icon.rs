//! Draws the tray icon: a rounded tile holding water, or two bars while paused.

use tauri::image::Image;
use wavy_core::{Mode, Snapshot};

pub const LEVELS: u32 = 5;
pub const FRAMES: usize = 16;
const SIZE: u32 = 32;
/// Each pixel averages this many samples per side, which smooths the edges.
const SAMPLES: u32 = 4;

const CREST: [u8; 3] = [0x78, 0xc8, 0xf4];
const WATER: [u8; 3] = [0x3d, 0xa5, 0xe0];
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
        let phase = (index % FRAMES) as f32 / FRAMES as f32;
        let offset = |step: u32| (step as f32 + 0.5) / SAMPLES as f32;
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                // Accumulate premultiplied samples, then return straight RGBA.
                let mut rgb = [0u32; 3];
                let mut covered = 0u32;
                for sample in 0..SAMPLES * SAMPLES {
                    let sx = x as f32 + offset(sample % SAMPLES);
                    let sy = y as f32 + offset(sample / SAMPLES);
                    if let Some(color) = self.color(sx, sy, phase) {
                        for (total, channel) in rgb.iter_mut().zip(color) {
                            *total += u32::from(channel);
                        }
                        covered += 1;
                    }
                }
                rgba.extend(rgb.map(|sum| (sum / covered.max(1)) as u8));
                rgba.push((covered * 255 / (SAMPLES * SAMPLES)) as u8);
            }
        }
        Image::new_owned(rgba, SIZE, SIZE)
    }

    fn color(self, x: f32, y: f32, phase: f32) -> Option<[u8; 3]> {
        if let Self::Due(level) = self {
            let distance = (x - 25.0).hypot(y - 7.0);
            return if distance < 6.0 {
                (distance < 3.5).then_some(WATER)
            } else {
                Self::Water(level).color(x, y, phase)
            };
        }
        if in_tile(x, y, 1.0) && !in_tile(x, y, 3.5) {
            // Both colours show on light and dark bars. White vanishes on a light one.
            return Some(match self {
                Self::Water(_) | Self::Due(_) => WATER,
                Self::Paused => PAUSED,
            });
        }
        match self {
            Self::Paused => ((10.0..22.0).contains(&y)
                && ((10.5..14.0).contains(&x) || (18.0..21.5).contains(&x)))
            .then_some(PAUSED),
            Self::Water(0) | Self::Due(0) => None,
            Self::Water(level) | Self::Due(level) => {
                if !in_tile(x, y, 5.5) {
                    return None;
                }
                let wave = (std::f32::consts::TAU * (x / 21.0 + phase)).sin();
                // At the goal only the colour moves, preserving the full macOS template.
                if level == LEVELS {
                    return Some(if (y - 8.0 - wave).abs() < 0.75 {
                        CREST
                    } else {
                        WATER
                    });
                }
                let base_y = 26.5 - 21.0 * level as f32 / LEVELS as f32;
                let depth = y - (base_y + 1.6 * wave);
                (depth >= 0.0).then_some(if depth < 1.5 { CREST } else { WATER })
            }
        }
    }
}

/// Whether a point is inside the rounded square that starts `inset` pixels from the edge.
fn in_tile(x: f32, y: f32, inset: f32) -> bool {
    let half = SIZE as f32 / 2.0 - inset;
    let radius = (8.0 - inset).max(1.0);
    let beyond = |at: f32| ((at - SIZE as f32 / 2.0).abs() - (half - radius)).max(0.0);
    beyond(x).hypot(beyond(y)) <= radius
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
        assert_ne!(due.image().rgba(), Icon::Water(0).image().rgba());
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
                icon.image()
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
    fn border_and_fill_colors() {
        for icon in (0..=LEVELS).map(Icon::Water).chain([Icon::Paused]) {
            let image = icon.image();
            let pixel = |x: usize, y: usize| {
                let at = (y * SIZE as usize + x) * 4;
                &image.rgba()[at..at + 4]
            };
            let border = match icon {
                Icon::Water(_) | Icon::Due(_) => [0x3d, 0xa5, 0xe0, 255],
                Icon::Paused => [0x8e, 0x8e, 0x93, 255],
            };
            assert_eq!(pixel(16, 2), border);
            match icon {
                Icon::Water(0) | Icon::Due(0) => assert_eq!(pixel(16, 25), [0; 4]),
                Icon::Water(_) | Icon::Due(_) => assert_eq!(pixel(16, 25), [0x3d, 0xa5, 0xe0, 255]),
                Icon::Paused => assert_eq!(pixel(12, 16), [0x8e, 0x8e, 0x93, 255]),
            }
        }
    }

    #[test]
    fn only_nonempty_water_animates() {
        assert!(!Icon::Paused.is_animated());
        assert!(!Icon::Water(0).is_animated());
        assert!(!Icon::Water(LEVELS + 1).is_animated());
        for level in 1..=LEVELS {
            let icon = Icon::Water(level);
            assert!(icon.is_animated());
            let frames: std::collections::HashSet<_> =
                (0..FRAMES).map(|i| icon.frame(i).rgba().to_vec()).collect();
            assert_eq!(frames.len(), FRAMES);
            assert_eq!(icon.frame(FRAMES).rgba(), icon.image().rgba());
            if level == LEVELS {
                let first = icon.image();
                for frame in frames {
                    assert!(
                        frame
                            .iter()
                            .skip(3)
                            .step_by(4)
                            .eq(first.rgba().iter().skip(3).step_by(4))
                    );
                }
            }
        }
    }
}
