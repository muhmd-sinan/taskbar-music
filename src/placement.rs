//! Picks a spot on the taskbar that no button (weather, Start, apps, tray) uses.

/// `taken` are the (left, right) spans of the taskbar's buttons. Returns the
/// widget's (left, width): the leftmost gap that fits `want`, otherwise the
/// widest gap of at least `min`. All values are in physical pixels.
pub fn place(bar: (i32, i32), taken: &[(i32, i32)], want: i32, min: i32) -> Option<(i32, i32)> {
    let mut taken = taken.to_vec();
    taken.sort_unstable();
    taken.push((bar.1, bar.1)); // closes the last gap

    let mut start = bar.0;
    let mut widest: Option<(i32, i32)> = None;
    for (left, right) in taken {
        let width = left.min(bar.1) - start;
        if width >= want {
            return Some((start, want));
        }
        if width >= min && widest.map_or(true, |(_, w)| width > w) {
            widest = Some((start, width));
        }
        start = start.max(right);
    }
    widest
}

#[cfg(test)]
mod tests {
    use super::place;

    const BAR: (i32, i32) = (0, 1920);

    #[test]
    fn empty_bar_uses_left_edge() {
        assert_eq!(place(BAR, &[], 375, 275), Some((0, 375)));
    }

    #[test]
    fn goes_right_of_the_weather_button() {
        let taken = [(630, 1290), (0, 200), (1564, 1920)];
        assert_eq!(place(BAR, &taken, 375, 275), Some((200, 375)));
    }

    #[test]
    fn left_aligned_taskbar_uses_space_before_the_tray() {
        let taken = [(0, 700), (1564, 1920)];
        assert_eq!(place(BAR, &taken, 375, 275), Some((700, 375)));
    }

    #[test]
    fn shrinks_into_the_widest_gap() {
        let taken = [(280, 1200), (1500, 1920)];
        assert_eq!(place(BAR, &taken, 375, 275), Some((1200, 300)));
    }

    #[test]
    fn overlapping_buttons_do_not_create_gaps() {
        let taken = [(0, 1000), (100, 200), (900, 1920)];
        assert_eq!(place(BAR, &taken, 375, 275), None);
    }
}
