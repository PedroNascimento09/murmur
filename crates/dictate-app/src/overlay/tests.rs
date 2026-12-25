// SPDX-License-Identifier: AGPL-3.0-only
use super::{layout_for, note_score, Area, Bounds, Item, Layout, Note, Rect, Scene, Shape, Sketch};
fn layout(scene: &Scene, bounds: Bounds, scale: f64) -> Layout {
    layout_for(scene, bounds, scale, bounds)
}
fn scene(items: Vec<Item>) -> Scene {
    Scene {
        window: None,
        seconds: Some(8),
        items,
        obstacles: Vec::new(),
        sketch: None,
        note: None,
        tip: false,
    }
}
fn item(x: i32, y: i32, width: i32, height: i32, label: &str) -> Item {
    Item {
        x,
        y,
        width,
        height,
        label: Some(label.to_string()),
        shape: None,
    }
}
fn note_rect(result: &Layout) -> (f64, f64, f64, f64) {
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for shape in &result.shapes {
        if let Shape::Text {
            x, y, text, font, ..
        } = shape
        {
            x0 = x0.min(*x);
            y0 = y0.min(*y - font / 2.0);
            x1 = x1.max(*x + text.chars().count() as f64 * *font * 0.55);
            y1 = y1.max(*y + font / 2.0);
        }
    }
    (x0, y0, x1 - x0, y1 - y0)
}
fn rect_of(shape: &Shape) -> (f64, f64, f64, f64) {
    match shape {
        Shape::Box { x, y, w, h }
        | Shape::Circle { x, y, w, h }
        | Shape::Label { x, y, w, h, .. } => (*x, *y, *w, *h),
        Shape::Arrow { .. } | Shape::Text { .. } | Shape::Ink { .. } => (0.0, 0.0, 0.0, 0.0),
    }
}
#[test]
fn a_sketch_becomes_an_ink_path_inside_the_overlay() {
    let bounds = Bounds {
        x: 100,
        y: 50,
        width: 800,
        height: 600,
    };
    let mut scene = scene(Vec::new());
    scene.sketch = Some(Sketch {
        lines: vec![vec![[100.0, 50.0], [900.0, 650.0]], vec![[150.0, 60.0]]],
    });
    let result = layout(&scene, bounds, 1.0);
    let paths: Vec<&String> = result
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Ink { d } => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0], "M 0.0 0.0 L 800.0 600.0 ");
}
fn overlaps(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    let width = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let height = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    width > 0.01 && height > 0.01
}
fn inside(shape: (f64, f64, f64, f64), bounds: Bounds) -> bool {
    shape.0 >= -0.01
        && shape.1 >= -0.01
        && shape.0 + shape.2 <= f64::from(bounds.width) + 0.01
        && shape.1 + shape.3 <= f64::from(bounds.height) + 0.01
}
#[test]
fn a_label_never_covers_its_target_or_leaves_the_screen() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let result = layout(
        &scene(vec![item(900, 500, 120, 40, "Save the file now")]),
        bounds,
        1.0,
    );
    let box_shape = &result.shapes[0];
    let label = result
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Label {
                x, y, w, h, text, ..
            } => Some(((*x, *y, *w, *h), text.clone())),
            _ => None,
        })
        .expect("label");
    assert_eq!(label.1, "Save the file now");
    assert!(inside(label.0, bounds));
    assert!(!overlaps(label.0, rect_of(box_shape)));
    let arrow = result
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Arrow { x1, y1, x2, y2 } => Some((*x1, *y1, *x2, *y2)),
            _ => None,
        })
        .expect("arrow");
    assert!(arrow.0 >= 0.0 && arrow.0 <= 1920.0 && arrow.1 >= 0.0 && arrow.1 <= 1080.0);
    assert!(arrow.2 >= 0.0 && arrow.2 <= 1920.0 && arrow.3 >= 0.0 && arrow.3 <= 1080.0);
    let target = rect_of(box_shape);
    let inside_target = arrow.2 > target.0 + 1.0
        && arrow.2 < target.0 + target.2 - 1.0
        && arrow.3 > target.1 + 1.0
        && arrow.3 < target.1 + target.3 - 1.0;
    assert!(!inside_target, "arrow tip must stay outside the target");
}
#[test]
fn corner_targets_get_a_label_inside_the_screen() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 1366,
        height: 768,
    };
    for (x, y) in [(0, 0), (1240, 0), (0, 728), (1240, 728)] {
        let result = layout(
            &scene(vec![item(x, y, 120, 36, "Click here to continue")]),
            bounds,
            1.0,
        );
        let target = rect_of(&result.shapes[0]);
        let label = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("label");
        assert!(
            inside(label, bounds),
            "label outside for ({x},{y}): {label:?}"
        );
        assert!(
            !overlaps(label, target),
            "label covers target for ({x},{y})"
        );
    }
}
#[test]
fn multi_annotations_keep_their_labels_apart_and_on_negative_monitors() {
    let bounds = Bounds {
        x: -1920,
        y: 0,
        width: 3840,
        height: 1080,
    };
    let result = layout(
        &scene(vec![
            item(-1200, 400, 140, 40, "First control"),
            item(-900, 400, 140, 40, "Second control"),
            item(200, 400, 140, 40, "Third control"),
        ]),
        bounds,
        1.0,
    );
    let labels: Vec<(f64, f64, f64, f64)> = result
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .collect();
    assert_eq!(labels.len(), 3);
    let boxes: Vec<(f64, f64, f64, f64)> = result
        .shapes
        .iter()
        .filter(|shape| matches!(shape, Shape::Box { .. }))
        .map(rect_of)
        .collect();
    for (index, label) in labels.iter().enumerate() {
        assert!(inside(*label, bounds));
        for other in labels.iter().skip(index + 1) {
            assert!(!overlaps(*label, *other));
        }
        for target in &boxes {
            assert!(!overlaps(*label, *target));
        }
    }
}
#[test]
fn scaled_labels_stay_inside_negative_monitors() {
    let bounds = Bounds {
        x: -1920,
        y: -200,
        width: 3840,
        height: 1400,
    };
    let result = layout(
        &scene(vec![
            item(-1800, -150, 160, 48, "First control"),
            item(1500, 1100, 160, 48, "Second control"),
        ]),
        bounds,
        1.5,
    );
    let labels: Vec<(f64, f64, f64, f64)> = result
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .collect();
    assert_eq!(labels.len(), 2);
    for label in &labels {
        assert!(inside(*label, bounds));
    }
    assert!(!overlaps(labels[0], labels[1]));
    assert!(result.shapes.iter().any(|shape| matches!(        shape,        Shape::Label { font, .. } if (*font - 21.0).abs() < 0.01    )));
}
#[test]
fn labels_are_short_plain_and_safe() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    let result = layout(
        &scene(vec![item(
            300,
            250,
            100,
            30,
            "one two\nthree four five six seven eight",
        )]),
        bounds,
        1.0,
    );
    let text = result
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Label { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("label");
    assert_eq!(text, "one two three four five six");
    assert_eq!(result.view.width, 800.0);
}
#[test]
fn a_note_goes_to_a_free_side_of_the_active_monitor() {
    let frame = Bounds {
        x: -1920,
        y: 0,
        width: 3840,
        height: 1080,
    };
    let monitor = Bounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let note = Note {
        title: "Pancakes".to_string(),
        lines: vec![
            "200 g flour".to_string(),
            "2 eggs".to_string(),
            "300 ml milk".to_string(),
        ],
        persist: true,
    };
    let mut scene = scene(Vec::new());
    scene.note = Some(note);
    scene.obstacles = vec![
        Rect {
            x: 0,
            y: 0,
            width: 520,
            height: 1080,
        },
        Rect {
            x: 1400,
            y: 0,
            width: 520,
            height: 1080,
        },
    ];
    let result = layout_for(&scene, frame, 1.0, monitor);
    let panel = note_rect(&result);
    assert!(panel.2 > 0.0 && panel.3 > 0.0);
    assert!(inside(panel, frame));
    let global = (
        panel.0 + f64::from(frame.x),
        panel.1 + f64::from(frame.y),
        panel.2,
        panel.3,
    );
    assert!(global.0 >= f64::from(monitor.x) - 0.01);
    assert!(global.0 + global.2 <= f64::from(monitor.x + monitor.width) + 0.01);
    assert!(global.1 >= f64::from(monitor.y) - 0.01);
    assert!(global.1 + global.3 <= f64::from(monitor.y + monitor.height) + 0.01);
    for obstacle in &scene.obstacles {
        let obstacle = (
            f64::from(obstacle.x),
            f64::from(obstacle.y),
            f64::from(obstacle.width),
            f64::from(obstacle.height),
        );
        assert!(!overlaps(global, obstacle), "the note covers a control");
    }
    let texts: Vec<&str> = result
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { text, bold, .. } => Some((text.as_str(), *bold)),
            _ => None,
        })
        .map(|(text, _)| text)
        .collect();
    assert!(texts.contains(&"Pancakes"));
    assert!(texts.iter().any(|text| text.contains("200 g flour")));
    let bold = result.shapes.iter().any(|shape| {        matches!(            shape,            Shape::Text { text, bold: true, .. } if text == "Pancakes"        )    });
    assert!(bold);
}
#[test]
fn a_long_note_stays_inside_the_monitor() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 1366,
        height: 768,
    };
    let note = Note {
        title: "A very long title for a small screen note that keeps wrapping".to_string(),
        lines: (0..12)
            .map(|index| format!("Step {index}: {}", "word ".repeat(80)))
            .collect(),
        persist: false,
    };
    let mut scene = scene(Vec::new());
    scene.note = Some(note);
    let result = layout_for(&scene, bounds, 1.0, bounds);
    let panel = note_rect(&result);
    assert!(inside(panel, bounds));
    for shape in &result.shapes {
        if let Shape::Text { x, y, .. } = shape {
            assert!(*x >= panel.0 && *x <= panel.0 + panel.2);
            assert!(*y >= panel.1 && *y <= panel.1 + panel.3);
        }
    }
}
#[test]
fn a_circle_item_draws_a_ring_around_the_control() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    let mut target = item(200, 150, 120, 40, "Save");
    target.shape = Some("circle".to_string());
    let result = layout(&scene(vec![target]), bounds, 1.0);
    let circle = result
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Circle { x, y, w, h } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .expect("circle shape");
    assert!(circle.0 < 200.0 && circle.1 < 150.0);
    assert!(circle.0 + circle.2 > 320.0 && circle.1 + circle.3 > 190.0);
    assert!(!result
        .shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Box { .. })));
    assert!(result
        .shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Label { text, .. } if text == "Save")));
}
#[test]
fn an_empty_note_is_ignored() {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    let mut scene = scene(Vec::new());
    scene.note = Some(Note {
        title: "  ".to_string(),
        lines: vec![String::new(), "\n".to_string()],
        persist: true,
    });
    let result = layout(&scene, bounds, 1.0);
    assert!(result.shapes.is_empty());
}
#[test]
fn note_and_circle_stay_clear_on_a_negative_monitor_at_150_percent() {
    let frame = Bounds {
        x: -2560,
        y: -360,
        width: 5120,
        height: 1440,
    };
    let monitor = Bounds {
        x: -1920,
        y: -200,
        width: 1920,
        height: 1080,
    };
    let mut circle = item(-820, 220, 140, 46, "OK");
    circle.shape = Some("circle".to_string());
    let mut scene = scene(vec![circle]);
    scene.note = Some(Note {
        title: "Check".to_string(),
        lines: vec!["Filled name".to_string(), "Press OK".to_string()],
        persist: false,
    });
    scene.obstacles = vec![
        Rect {
            x: -1920,
            y: 0,
            width: 620,
            height: 1080,
        },
        Rect {
            x: -420,
            y: 0,
            width: 420,
            height: 1080,
        },
    ];
    let result = layout_for(&scene, frame, 1.5, monitor);
    let panel = note_rect(&result);
    let panel_global = (
        panel.0 + f64::from(frame.x),
        panel.1 + f64::from(frame.y),
        panel.2,
        panel.3,
    );
    assert!(panel_global.0 >= f64::from(monitor.x) - 0.01);
    assert!(panel_global.0 + panel_global.2 <= f64::from(monitor.x + monitor.width) + 0.01);
    assert!(panel_global.1 >= f64::from(monitor.y) - 0.01);
    assert!(panel_global.1 + panel_global.3 <= f64::from(monitor.y + monitor.height) + 0.01);
    for obstacle in &scene.obstacles {
        let obstacle = (
            f64::from(obstacle.x),
            f64::from(obstacle.y),
            f64::from(obstacle.width),
            f64::from(obstacle.height),
        );
        assert!(
            !overlaps(panel_global, obstacle),
            "the note covers a control"
        );
    }
    let ring = result
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Circle { x, y, w, h } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .expect("circle ring");
    let ring_global = (
        ring.0 + f64::from(frame.x),
        ring.1 + f64::from(frame.y),
        ring.2,
        ring.3,
    );
    assert!((ring.2 - 158.0).abs() < 0.01, "ring width {}", ring.2);
    assert!((ring.3 - 64.0).abs() < 0.01, "ring height {}", ring.3);
    assert!(ring_global.0 <= -820.0 && ring_global.1 <= 220.0);
    assert!(ring_global.0 + ring_global.2 >= -680.0);
    assert!(ring_global.1 + ring_global.3 >= 266.0);
    assert!(
        !overlaps(panel_global, ring_global),
        "the note covers the circle"
    );
    assert!(result
        .shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Label { text, .. } if text == "OK")));
}
#[test]
fn note_scoring_prefers_free_space_over_targets_controls_and_edges() {
    let monitor = Area {
        x: -1920.0,
        y: -200.0,
        w: 1920.0,
        h: 1080.0,
    };
    let obstacles = [Area {
        x: -1920.0,
        y: -200.0,
        w: 500.0,
        h: 1080.0,
    }];
    let targets = [Area {
        x: -900.0,
        y: 200.0,
        w: 160.0,
        h: 50.0,
    }];
    let over_target = Area {
        x: -900.0,
        y: 200.0,
        w: 240.0,
        h: 100.0,
    };
    let over_control = Area {
        x: -1900.0,
        y: 0.0,
        w: 240.0,
        h: 100.0,
    };
    let clear = Area {
        x: -520.0,
        y: 520.0,
        w: 240.0,
        h: 100.0,
    };
    let target = note_score(over_target, monitor, &obstacles, &targets, 1.5);
    let control = note_score(over_control, monitor, &obstacles, &targets, 1.5);
    let free = note_score(clear, monitor, &obstacles, &targets, 1.5);
    assert!(
        free < control && control < target,
        "free {free} control {control} target {target}"
    );
    let near_edge = Area {
        x: -1900.0,
        y: 500.0,
        w: 100.0,
        h: 60.0,
    };
    let far_from_edge = Area {
        x: -1000.0,
        y: 480.0,
        w: 100.0,
        h: 60.0,
    };
    assert!(
        note_score(far_from_edge, monitor, &[], &[], 1.5)
            < note_score(near_edge, monitor, &[], &[], 1.5)
    );
}
