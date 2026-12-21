// SPDX-License-Identifier: AGPL-3.0-only
use crate::screen::Rect;

const MERGE_GAP: i32 = 12;
const MIN_SIDE: i32 = 16;
const MAX_REGIONS: usize = 4;
const SCENE_FRACTION: f64 = 0.6;

fn area(rect: &Rect) -> i64 {
    i64::from(rect.width.max(0)) * i64::from(rect.height.max(0))
}

fn clamp(rect: Rect, bounds: Rect) -> Option<Rect> {
    let left = rect.x.max(bounds.x);
    let top = rect.y.max(bounds.y);
    let right = (rect.x + rect.width).min(bounds.x + bounds.width);
    let bottom = (rect.y + rect.height).min(bounds.y + bounds.height);
    (right > left && bottom > top).then_some(Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

fn union(a: Rect, b: Rect) -> Rect {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x - MERGE_GAP < b.x + b.width
        && b.x - MERGE_GAP < a.x + a.width
        && a.y - MERGE_GAP < b.y + b.height
        && b.y - MERGE_GAP < a.y + a.height
}

fn merge_touching(list: &mut Vec<Rect>) {
    loop {
        let mut merged = false;
        'outer: for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                if touches(list[i], list[j]) {
                    let joined = union(list[i], list[j]);
                    list.remove(j);
                    list[i] = joined;
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            break;
        }
    }
}

fn cap_regions(list: &mut Vec<Rect>) {
    while list.len() > MAX_REGIONS {
        let mut best = (0, 1);
        let mut smallest = i64::MAX;
        for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                let joined = union(list[i], list[j]);
                let cost = area(&joined) - area(&list[i]) - area(&list[j]);
                if cost < smallest {
                    smallest = cost;
                    best = (i, j);
                }
            }
        }
        let (i, j) = best;
        let joined = union(list[i], list[j]);
        list.remove(j);
        list[i] = joined;
    }
}

pub(super) fn coalesce(raw: &[Rect], bounds: Rect) -> Vec<Rect> {
    if bounds.width <= 0 || bounds.height <= 0 {
        return Vec::new();
    }
    let mut list: Vec<Rect> = raw
        .iter()
        .filter_map(|rect| clamp(*rect, bounds))
        .filter(|rect| rect.width >= MIN_SIDE && rect.height >= MIN_SIDE)
        .collect();
    if list.is_empty() {
        return list;
    }
    merge_touching(&mut list);
    let covered: i64 = list.iter().map(area).sum();
    let whole = f64::from(bounds.width) * f64::from(bounds.height);
    if whole > 0.0 && covered as f64 >= whole * SCENE_FRACTION {
        return vec![bounds];
    }
    cap_regions(&mut list);
    list.sort_by_key(|rect| (rect.y, rect.x));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn small_and_outside_rects_are_dropped() {
        let bounds = rect(0, 0, 1000, 800);
        assert!(coalesce(&[rect(10, 10, 4, 40)], bounds).is_empty());
        assert!(coalesce(&[rect(1200, 10, 100, 100)], bounds).is_empty());
        assert!(coalesce(&[], bounds).is_empty());
    }

    #[test]
    fn close_rects_merge_into_one_region() {
        let bounds = rect(0, 0, 1000, 800);
        let merged = coalesce(&[rect(100, 100, 40, 40), rect(150, 105, 40, 40)], bounds);
        assert_eq!(merged, vec![rect(100, 100, 90, 45)]);
        let apart = coalesce(&[rect(100, 100, 40, 40), rect(400, 100, 40, 40)], bounds);
        assert_eq!(apart.len(), 2);
    }

    #[test]
    fn changes_over_sixty_percent_become_a_full_scene() {
        let bounds = rect(0, 0, 1000, 800);
        let merged = coalesce(&[rect(0, 0, 1000, 300), rect(0, 400, 1000, 300)], bounds);
        assert_eq!(merged, vec![bounds]);
    }

    #[test]
    fn many_regions_are_capped_at_four() {
        let bounds = rect(0, 0, 2000, 2000);
        let raw: Vec<Rect> = (0..9)
            .map(|index| rect(80 + index * 180, 80 + index * 180, 30, 30))
            .collect();
        let merged = coalesce(&raw, bounds);
        assert!(merged.len() <= MAX_REGIONS, "{merged:?}");
        assert!(!merged.is_empty());
    }

    #[test]
    fn dirty_rects_are_clamped_to_the_screen() {
        let bounds = rect(0, 0, 500, 500);
        let merged = coalesce(&[rect(-20, -20, 80, 80)], bounds);
        assert_eq!(merged, vec![rect(0, 0, 60, 60)]);
    }
}
