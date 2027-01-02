//! Headless interaction tests: drive the same pointer handlers the window uses.

use phun3d_core::math::{Matrix4, Vec3, Vector4};
use phun3d_core::shape::ShapeKind;
use phun3d_core::world::{World, WorldSettings};
use phun3d_render::OrbitCamera;
use winit::event::MouseButton;

use super::interaction::{GizmoMode, GIZMO_LEN};
use super::{App, Tool};

fn test_app() -> App {
    let mut app = App::new();
    app.physical_size = (1440, 900);

    let mut world = World::new(WorldSettings::default());
    world.spawn_static(
        ShapeKind::Plane {
            normal: Vec3::y(),
        },
        Vec3::zeros(),
        [0.4; 4],
    );
    let sphere = world.spawn(
        ShapeKind::Sphere { radius: 0.5 },
        Vec3::new(0.0, 1.0, 0.0),
    );
    app.world = world;
    app.selected = Some(sphere);

    app.camera = OrbitCamera {
        target: Vec3::new(0.0, 1.0, 0.0),
        yaw: 0.0,
        pitch: 0.3,
        distance: 6.0,
        ..OrbitCamera::default()
    };
    app
}

/// Project a world point to the pointer's normalised device coordinates.
fn project(cam: &OrbitCamera, p: Vec3) -> (f32, f32) {
    let vp = cam.view_proj_array(1440.0 / 900.0);
    let m = Matrix4::from_column_slice(&vp);
    let v = m * Vector4::new(p.x as f32, p.y as f32, p.z as f32, 1.0);
    (v.x / v.w, v.y / v.w)
}

fn aim(app: &mut App, p: Vec3) {
    let (x, y) = project(&app.camera, p);
    app.pointer.nx = x;
    app.pointer.ny = y;
}

#[test]
fn viewport_center_is_not_consumed_by_egui() {
    // Regression: an empty CentralPanel used to cover the whole 3D viewport,
    // making egui report every world click as consumed.
    let mut app = App::new();
    app.ui.show_templates = false;
    let ctx = egui::Context::default();

    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(1440.0, 900.0),
    ));
    raw.predicted_dt = 1.0 / 60.0;
    // Inside the central viewport: right of the 86px tool dock, left of the
    // 310px inspector, below the top bar and above the bottom docks.
    raw.events
        .push(egui::Event::PointerMoved(egui::pos2(700.0, 420.0)));

    let mut over_area = true;
    let mut wants = true;
    let _ = ctx.run(raw, |ctx| {
        app.ui(ctx);
        // Query while the pass layout / unused_rect is live.
        over_area = ctx.is_pointer_over_area();
        wants = ctx.wants_pointer_input();
    });

    assert!(!over_area, "3D viewport centre must not be an egui area");
    assert!(!wants);
}

#[test]
fn click_spawns_a_box_on_the_ground() {
    let mut app = test_app();
    // Keep only the ground plane.
    app.world.bodies.retain(|b| !b.dynamic);
    app.selected = None;
    app.ui.tool = Tool::Box;

    let before = app.world.bodies.len();
    aim(&mut app, Vec3::new(0.0, 0.0, 0.0));
    // First click accepts a default rectangle…
    app.on_mouse_press(MouseButton::Left);
    app.on_mouse_release(MouseButton::Left);
    // …second click confirms the depth and spawns the box.
    app.on_mouse_press(MouseButton::Left);

    assert_eq!(app.world.bodies.len(), before + 1);
    assert!(app.selected.is_some());
}

#[test]
fn box_two_click_drag_then_depth_creates_box() {
    use super::interaction::BoxPhase;
    let mut app = test_app();
    app.ui.tool = Tool::Box;
    let before = app.world.bodies.len();

    // --- S1: press and drag out the length × height rectangle ---
    aim(&mut app, Vec3::new(0.0, 0.0, 0.0));
    app.on_mouse_press(MouseButton::Left);
    assert!(app.shape_drag.is_some(), "box stage should start");

    let target = {
        let sd = app.shape_drag.as_ref().unwrap();
        sd.start + sd.right * 2.0 + sd.up * 1.4
    };
    aim(&mut app, target);
    app.on_cursor_moved();
    {
        let sd = app.shape_drag.as_ref().unwrap();
        assert!(sd.length > 1.5, "length should grow: {}", sd.length);
        assert!(sd.height > 1.0, "height should grow: {}", sd.height);
    }

    // Release accepts the rectangle and moves to S2 (no body yet).
    app.on_mouse_release(MouseButton::Left);
    {
        let sd = app.shape_drag.as_ref().expect("S2 state persists");
        assert_eq!(sd.phase, BoxPhase::Depth);
    }
    assert_eq!(app.world.bodies.len(), before);

    // --- S2: move to point the depth, then the second click confirms ---
    let depth_target = {
        let sd = app.shape_drag.as_ref().unwrap();
        sd.rect_center + sd.normal * 1.2
    };
    aim(&mut app, depth_target);
    app.on_cursor_moved();
    assert!(
        app.shape_drag.as_ref().unwrap().depth_signed.abs() > 0.5,
        "depth should update"
    );

    app.on_mouse_press(MouseButton::Left);
    assert!(app.shape_drag.is_none(), "second click finishes the box");
    assert_eq!(app.world.bodies.len(), before + 1);

    let new_body = app.world.bodies.last().unwrap();
    match &new_body.shape {
        ShapeKind::Box { hx, hy, hz } => {
            assert!(*hx > 0.8 && *hy > 0.5, "rectangle dims: {hx} {hy}");
            assert!(*hz > 0.3, "extruded depth: {hz}");
        }
        other => panic!("expected box, got {other:?}"),
    }
}

#[test]
fn box_two_clicks_without_drag_use_defaults() {
    let mut app = test_app();
    app.ui.tool = Tool::Box;
    let before = app.world.bodies.len();
    aim(&mut app, Vec3::new(0.0, 0.0, 0.0));

    // First click (press + immediate release) accepts a default rectangle.
    app.on_mouse_press(MouseButton::Left);
    app.on_mouse_release(MouseButton::Left);
    assert!(app.shape_drag.is_some(), "enters S2");
    assert_eq!(app.world.bodies.len(), before);

    // Second click whose PRESS was swallowed by egui: its release is still
    // handled and must confirm the box (regression for "second click does nothing").
    app.on_mouse_release(MouseButton::Left);
    assert!(app.shape_drag.is_none());
    assert_eq!(app.world.bodies.len(), before + 1);
}

#[test]
fn select_drag_creates_and_releases_grab_tether() {
    let mut app = test_app();
    let id = app.selected.unwrap();
    app.ui.tool = Tool::Select;

    aim(&mut app, Vec3::new(0.0, 1.0, 0.0));
    app.on_mouse_press(MouseButton::Left);
    assert!(app.world.grab.is_some(), "pressing a body starts a grab");
    assert_eq!(app.world.grab.as_ref().unwrap().body, id);

    // Drag the tether target sideways.
    aim(&mut app, Vec3::new(1.6, 1.0, 0.0));
    app.on_cursor_moved();
    for _ in 0..24 {
        app.world.step(phun3d_core::FIXED_DT);
    }
    assert!(app.world.grab.is_some(), "grab persists while held");

    app.on_mouse_release(MouseButton::Left);
    assert!(app.world.grab.is_none(), "release clears the grab");
}

#[test]
fn move_gizmo_translates_body_along_axis() {
    let mut app = test_app();
    let id = app.selected.unwrap();
    app.ui.tool = Tool::Move;

    let center = Vec3::new(0.0, 1.0, 0.0);
    aim(&mut app, center + Vec3::x() * GIZMO_LEN);
    app.on_mouse_press(MouseButton::Left);

    let drag = app.gizmo_drag.as_ref().expect("gizmo drag starts");
    assert_eq!(drag.mode, GizmoMode::Move);
    assert!(drag.axis.x > 0.9);

    // Drag the X handle further out.
    aim(&mut app, center + Vec3::x() * 2.6);
    app.on_cursor_moved();

    let x = app.world.body(id).unwrap().position.x;
    assert!(x > 0.3, "body should move along X via gizmo, got {x}");

    app.on_mouse_release(MouseButton::Left);
    assert!(app.gizmo_drag.is_none());
}

#[test]
fn overlays_build_for_selected_moving_body_and_gizmo() {
    let mut app = test_app();
    app.ui.ov_velocity = true;
    app.ui.ov_force = true;
    app.ui.ov_momentum = true;
    app.ui.ov_components = true;
    app.ui.ov_angles = true;
    app.ui.ov_trails = true;

    // Let the sphere fall so velocity/force/arcs are all exercised.
    for _ in 0..30 {
        app.world.step(phun3d_core::FIXED_DT);
    }
    app.update_trails();

    let lines = app.build_overlays();
    assert!(!lines.is_empty(), "grid + vectors should produce lines");

    // Exercise the gizmo drawing path for each transform tool.
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale] {
        app.ui.tool = tool;
        let gizmo_lines = app.build_overlays();
        assert!(!gizmo_lines.is_empty());
    }
}

#[test]
fn slice_action_replaces_body_with_two_pieces() {
    let mut app = test_app();
    // Replace the sphere with a sliceable box.
    app.world.bodies.clear();
    let id = app.world.spawn(
        ShapeKind::Box {
            hx: 1.0,
            hy: 1.0,
            hz: 1.0,
        },
        Vec3::zeros(),
    );
    app.selected = Some(id);

    app.slice_selected(phun3d_core::SliceAxis::X);

    assert_eq!(app.world.bodies.len(), 2, "box becomes two halves");
    assert!(app.selected.is_some());
}

#[test]
fn shake_action_adds_motion() {
    let mut app = test_app();
    let id = app.selected.unwrap();
    app.shake_world();
    assert!(app.world.body(id).unwrap().linvel.norm() > 1.0);
}

#[test]
fn rotate_gizmo_changes_orientation() {
    let mut app = test_app();
    let id = app.selected.unwrap();
    app.ui.tool = Tool::Rotate;

    let center = Vec3::new(0.0, 1.0, 0.0);
    // Ring handle for the Y axis lies in the XZ plane at radius GIZMO_RING.
    let handle = center + Vec3::x() * super::interaction::GIZMO_RING;
    aim(&mut app, handle);
    app.on_mouse_press(MouseButton::Left);
    assert!(app.gizmo_drag.is_some(), "rotate ring should be picked");

    let before = app.world.body(id).unwrap().rotation;
    // Move to a different point on the same ring.
    let moved = center + Vec3::z() * super::interaction::GIZMO_RING;
    aim(&mut app, moved);
    app.on_cursor_moved();

    let after = app.world.body(id).unwrap().rotation;
    assert!(
        before.rotation_to(&after).angle() > 0.05,
        "rotation should change"
    );
    app.on_mouse_release(MouseButton::Left);
}
