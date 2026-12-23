//! The arithmetic of the dock: icon sizes under the pointer, and where the
//! dock is on the screen. No widgets, so it can be tested.

use lux_shell::wayfire::View;

/// Around the icons, on all sides of the dock.
const PADDING: i32 = 8;
/// Room around the icon in an item, on each side.
pub const ITEM_PADDING: i32 = 4;
/// The dock's padding at its two ends: with an item's, `PADDING`.
pub const BAR_PADDING: i32 = PADDING - ITEM_PADDING;
/// A separator with its margins.
pub const SEPARATOR: i32 = 11;
/// Gap between the dock and the bottom of the screen.
pub const MARGIN: i32 = 10;
/// From the bottom of the dock to its icons: the dot, in the middle.
pub const BELOW_ICON: i32 = PADDING;
pub const DOT: i32 = 4;
/// Above and below the dot.
pub const DOT_MARGIN: i32 = (BELOW_ICON - DOT) / 2;
/// Largest icon under the pointer, relative to its normal size.
pub const MAX_SCALE: f64 = 1.75;
/// How far from the pointer icons grow, in items.
const REACH: f64 = 2.6;

/// What the dock holds, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Item,
    Separator,
}

/// So many apps, the first of them pinned, and maybe the trash.
pub fn slots(pinned: usize, apps: usize, trash: bool) -> Vec<Slot> {
    let mut slots = vec![Slot::Item; apps];
    if pinned > 0 && apps > pinned {
        slots.insert(pinned, Slot::Separator);
    }
    if trash {
        if apps > 0 {
            slots.push(Slot::Separator);
        }
        slots.push(Slot::Item);
    }
    slots
}

/// Height of the dock's background.
pub fn bar_height(icon_size: i32) -> i32 {
    icon_size + 2 * PADDING
}

/// Height an icon gains at most.
pub fn growth(icon_size: i32) -> i32 {
    (f64::from(icon_size) * (MAX_SCALE - 1.0)).ceil() as i32
}

/// The normal width of the dock.
pub fn bar_width(slots: &[Slot], icon_size: i32) -> i32 {
    2 * BAR_PADDING
        + slots
            .iter()
            .map(|slot| width(*slot, icon_size))
            .sum::<i32>()
}

fn width(slot: Slot, icon_size: i32) -> i32 {
    match slot {
        Slot::Item => icon_size + 2 * ITEM_PADDING,
        Slot::Separator => SEPARATOR,
    }
}

/// Where the items' centers are with no icon enlarged, for a dock in the
/// middle of a screen this wide. Sizes are worked out from these, not from
/// where enlarged icons happen to be, or they would chase the pointer.
pub fn centers(slots: &[Slot], icon_size: i32, screen_width: i32) -> Vec<f64> {
    let mut x =
        f64::from(screen_width - bar_width(slots, icon_size)) / 2.0 + f64::from(BAR_PADDING);
    let mut centers = Vec::new();
    for slot in slots {
        let width = f64::from(width(*slot, icon_size));
        if *slot == Slot::Item {
            centers.push(x + width / 2.0);
        }
        x += width;
    }
    centers
}

/// How large an icon is, `distance` px from the pointer. `level` goes from 0
/// (no magnification) to 1.
pub fn scale(distance: f64, icon_size: i32, level: f64) -> f64 {
    let reach = REACH * f64::from(icon_size + 2 * ITEM_PADDING);
    let near = (distance.abs() / reach).min(1.0);
    let wave = (near * std::f64::consts::FRAC_PI_2).cos().powi(2);
    1.0 + (MAX_SCALE - 1.0) * level * wave
}

/// Where the dock starts and how wide it is with its icons at these `sizes`.
/// It grows around the pointer: what's under it stays under it, so the dock
/// widens to the right from its left end, and evenly from its middle.
pub fn placement(
    slots: &[Slot],
    sizes: &[i32],
    icon_size: i32,
    screen_width: i32,
    pointer: f64,
) -> (i32, i32) {
    let normal = bar_width(slots, icon_size);
    let start = f64::from(screen_width - normal) / 2.0;
    let mut sizes = sizes.iter();
    // How much wider the dock got, in all and left of the pointer.
    let (mut grown, mut before) = (0.0, 0.0);
    let mut x = start + f64::from(BAR_PADDING);
    for slot in slots {
        let width = f64::from(width(*slot, icon_size));
        if *slot == Slot::Item {
            let growth = f64::from(sizes.next().map_or(0, |size| size - icon_size));
            grown += growth;
            before += growth * ((pointer - x) / width).clamp(0.0, 1.0);
        }
        x += width;
    }
    (
        (start - before).round() as i32,
        normal + grown.round() as i32,
    )
}

/// Where among `centers` something dropped at `x` goes.
pub fn insert_index(centers: &[f64], x: f64) -> usize {
    centers.iter().filter(|center| **center < x).count()
}

/// Whether a window on `output` reaches the dock's place on a screen this
/// large.
pub fn overlapped(views: &[View], output: &str, screen: (i32, i32), bar: (i32, i32)) -> bool {
    let (width, height) = (i64::from(bar.0), i64::from(bar.1));
    let x = (i64::from(screen.0) - width) / 2;
    let y = i64::from(screen.1) - i64::from(MARGIN) - height;
    views.iter().any(|view| {
        view.output == output
            && view.x < x + width
            && view.x + view.width > x
            && view.y < i64::from(screen.1)
            && view.y + view.height > y
    })
}

#[cfg(test)]
mod tests {
    use super::Slot::{Item, Separator};
    use super::*;

    #[test]
    fn separators_go_between_groups() {
        assert_eq!(slots(1, 1, false), [Item]);
        assert_eq!(slots(1, 2, false), [Item, Separator, Item]);
        assert_eq!(slots(1, 1, true), [Item, Separator, Item]);
        assert_eq!(slots(0, 1, true), [Item, Separator, Item]);
        let all = [Item, Separator, Item, Separator, Item];
        assert_eq!(slots(1, 2, true), all);
        assert_eq!(slots(0, 0, true), [Item]);
    }

    #[test]
    fn centers_are_symmetric() {
        let centers = centers(&[Item, Separator, Item], 48, 1000);
        assert_eq!(centers.len(), 2);
        assert_eq!(centers[0] + centers[1], 1000.0);
        assert_eq!(
            centers[1] - centers[0],
            f64::from(48 + 2 * ITEM_PADDING + SEPARATOR)
        );
    }

    #[test]
    fn icons_grow_near_the_pointer() {
        assert_eq!(scale(0.0, 48, 1.0), MAX_SCALE);
        assert_eq!(scale(0.0, 48, 0.0), 1.0);
        assert!((scale(1000.0, 48, 1.0) - 1.0).abs() < 1e-9);
        assert!(scale(30.0, 48, 1.0) > scale(-60.0, 48, 1.0));
    }

    #[test]
    fn grows_around_the_pointer() {
        let slots = [Item, Item, Item];
        let normal = bar_width(&slots, 48);
        let place = |sizes: [i32; 3], pointer| placement(&slots, &sizes, 48, 1000, pointer);
        let start = (1000 - normal) / 2;
        assert_eq!(place([48; 3], 500.0), (start, normal));
        // At the left end it only grows to the right, and the reverse.
        assert_eq!(place([68, 58, 48], 0.0), (start, normal + 30));
        assert_eq!(place([48, 58, 68], 999.0), (start - 30, normal + 30));
        // Evenly in the middle.
        assert_eq!(place([58, 68, 58], 500.0), (start - 20, normal + 40));
    }

    #[test]
    fn drops_go_between_icons() {
        let centers = [10.0, 20.0, 30.0];
        assert_eq!(insert_index(&centers, 5.0), 0);
        assert_eq!(insert_index(&centers, 25.0), 2);
        assert_eq!(insert_index(&centers, 99.0), 3);
        assert_eq!(insert_index(&[], 1.0), 0);
    }

    #[test]
    fn overlap_needs_the_same_place_and_screen() {
        let view = |x, y, width, height| View {
            output: "A".into(),
            x,
            y,
            width,
            height,
        };
        let hit = |view: View| overlapped(&[view], "A", (1280, 720), (400, 68));
        assert!(hit(view(0, 26, 1280, 694)));
        assert!(!hit(view(300, 100, 700, 500)));
        assert!(hit(view(300, 100, 700, 560)));
        assert!(!hit(view(0, 100, 400, 620)));
        // On the workspace to the right, and on the one below.
        assert!(!hit(view(1280, 26, 1280, 694)));
        assert!(!hit(view(0, 746, 1280, 694)));
        assert!(!overlapped(
            &[view(0, 0, 1280, 720)],
            "B",
            (1280, 720),
            (400, 68)
        ));
    }
}
