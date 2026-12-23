//! Where the dock and tray pill go. Pure arithmetic: every value is in physical pixels,
//! relative to the taskbar's top-left corner.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pill {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Measured {
    pub bar_width: i32,
    pub bar_height: i32,
    /// Start, search and task view together.
    pub buttons_width: i32,
    pub icons_width: i32,
    pub tray_left: i32,
    pub has_tray_pill: bool,
    pub dpi: i32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub dock_x: i32,
    /// Lifts the icons so the "app is open" lines at their bottom edge stay inside the pill.
    pub dock_y: i32,
    /// The dock, and the tray pill unless it is switched off.
    pub pills: Vec<Pill>,
    pub radius: i32,
}

pub fn arrange(m: Measured) -> Layout {
    let px = |v: i32| v * m.dpi / 96;
    let (pad, margin, gap) = (px(6), px(5), px(8));
    let lift = px(2);
    let (top, bottom) = (px(1), m.bar_height - lift);
    let content = m.buttons_width + m.icons_width;

    let tray = Pill {
        left: m.tray_left - pad,
        top,
        right: m.bar_width - margin,
        bottom,
    };
    // With many icons the dock moves left before it may touch the tray pill, then stops at the edge.
    let dock_limit = tray.left - gap - pad;
    let dock_x = ((m.bar_width - content) / 2)
        .min(dock_limit - content)
        .max(margin + pad);
    let dock = Pill {
        left: dock_x - pad,
        top,
        right: (dock_x + content).min(dock_limit) + pad,
        bottom,
    };
    let mut pills = vec![dock];
    if m.has_tray_pill {
        pills.push(tray);
    }
    Layout {
        dock_x,
        dock_y: -lift,
        pills,
        radius: px(12),
    }
}

/// How much of the pixel centered at (x, y) lies inside the rounded pill, from 0 to 1.
pub fn coverage(p: &Pill, radius: f32, x: f32, y: f32) -> f32 {
    let (center_x, center_y) = (
        (p.left + p.right) as f32 / 2.0,
        (p.top + p.bottom) as f32 / 2.0,
    );
    let dx = (x - center_x).abs() - ((p.right - p.left) as f32 / 2.0 - radius);
    let dy = (y - center_y).abs() - ((p.bottom - p.top) as f32 / 2.0 - radius);
    let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(icons: i32, scale_percent: i32) -> Measured {
        let s = |v: i32| v * scale_percent / 100;
        Measured {
            bar_width: 2560,
            bar_height: s(40),
            buttons_width: s(144),
            icons_width: icons * s(48),
            tray_left: 2560 - s(200),
            has_tray_pill: true,
            dpi: 96 * scale_percent / 100,
        }
    }

    #[test]
    fn dock_is_centered_when_there_is_room() {
        for scale in [100, 125, 150] {
            for icons in [0, 1, 12] {
                let m = measured(icons, scale);
                let l = arrange(m);
                let center = l.dock_x + (m.buttons_width + m.icons_width) / 2;
                assert!((center - m.bar_width / 2).abs() <= 1, "{icons} at {scale}%");
            }
        }
    }

    #[test]
    fn dock_never_overlaps_tray_or_leaves_the_bar() {
        for scale in [100, 125, 150] {
            for icons in 0..80 {
                let m = measured(icons, scale);
                let pills = arrange(m).pills;
                let [dock, tray] = pills[..] else {
                    panic!("two pills expected")
                };
                assert!(dock.left >= 0, "{icons} at {scale}%");
                assert!(dock.right < tray.left, "{icons} at {scale}%");
                assert!(dock.left < dock.right);
                assert!(tray.right < m.bar_width);
                assert!(dock.top >= 0 && dock.bottom < m.bar_height);
            }
        }
    }

    #[test]
    fn dock_stays_in_place_without_the_tray_pill() {
        for icons in [0, 1, 12, 60] {
            let with = arrange(measured(icons, 125));
            let without = arrange(Measured {
                has_tray_pill: false,
                ..measured(icons, 125)
            });
            assert_eq!(without.dock_x, with.dock_x);
            assert_eq!(without.pills, with.pills[..1]);
        }
    }

    #[test]
    fn open_app_lines_stay_inside_the_dock() {
        for scale in [100, 125, 150, 175] {
            let m = measured(12, scale);
            let l = arrange(m);
            assert!(l.dock_y < 0);
            assert!(m.bar_height + l.dock_y <= l.pills[0].bottom, "{scale}%");
        }
    }

    #[test]
    fn pill_is_solid_inside_empty_outside_and_soft_at_the_corner() {
        let p = Pill {
            left: 0,
            top: 0,
            right: 100,
            bottom: 40,
        };
        assert_eq!(coverage(&p, 12.0, 50.5, 20.5), 1.0);
        assert_eq!(coverage(&p, 12.0, 0.5, 0.5), 0.0);
        let soft = (0..144)
            .map(|i| coverage(&p, 12.0, (i % 12) as f32 + 0.5, (i / 12) as f32 + 0.5))
            .filter(|c| *c > 0.0 && *c < 1.0)
            .count();
        assert!(soft > 5);
    }
}
