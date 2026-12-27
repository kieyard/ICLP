// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
//! Renders layouts off-screen on a real GPU (or a software Vulkan driver
//! such as Mesa's lavapipe) and checks the pixels.
//!
//! Without any GPU adapter these tests print a note and pass, unless the
//! environment variable `ICLP_REQUIRE_GPU` is set, as it is in CI on Linux,
//! where a missing adapter is a failure.

use iclp_db::{Document, Library, Shape};
use iclp_geom::Rect;
use iclp_render::{Palette, Renderer, Scene, ViewParams};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

const SIZE: u32 = 200;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn open_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()));
    let adapter = match adapter {
        Ok(a) => a,
        Err(e) => {
            if std::env::var_os("ICLP_REQUIRE_GPU").is_some() {
                panic!("no GPU adapter, but ICLP_REQUIRE_GPU is set: {e}");
            }
            eprintln!("note: no GPU adapter ({e}); skipping the rendering check");
            return None;
        }
    };
    eprintln!("rendering with {:?}", adapter.get_info().name);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    Some((device, queue))
}

/// The device for all tests, one test at a time. The app has only one as well,
/// and opening several at once has crashed inside a software driver.
fn gpu() -> Option<MutexGuard<'static, (wgpu::Device, wgpu::Queue)>> {
    static GPU: LazyLock<Option<Mutex<(wgpu::Device, wgpu::Queue)>>> =
        LazyLock::new(|| open_gpu().map(Mutex::new));
    // A test that has failed doesn't stop the others.
    let gpu = GPU.as_ref()?;
    Some(gpu.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Renders `scene` into a white SIZE×SIZE image and returns RGBA bytes.
fn render(device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: ViewParams) -> Vec<u8> {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = Renderer::new(device, FORMAT, 1);
    renderer.set_scene(device, queue, scene);
    renderer.set_view(queue, &view);

    let row = (SIZE * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(row * SIZE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("test pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.draw(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    readback.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = readback.get_mapped_range(..).unwrap();
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        let start = (y * row) as usize;
        out.extend_from_slice(&data[start..start + (SIZE * 4) as usize]);
    }
    out
}

fn pixel(img: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SIZE + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2]]
}

fn tech() -> iclp_tech::Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

/// A 100 × 100 px canvas view centred on the origin at 1 px per DBU.
fn view_1to1() -> ViewParams {
    ViewParams {
        center: [0.0, 0.0],
        points_per_dbu: 1.0,
        size_px: [SIZE as f32, SIZE as f32],
        pixels_per_point: 1.0,
    }
}

fn single(layer: &str, r: Rect) -> Library {
    let mut doc = Document::new(Library::new("t", 1000));
    let l = doc.layer(layer);
    let mut ed = doc.edit("t");
    let c = ed.create_cell("top").unwrap();
    ed.add_shape(c, l, Shape::Rect(r)).unwrap();
    ed.commit();
    doc.into_library()
}

fn scene_of(lib: &Library) -> Scene {
    let top = lib.top_cells()[0];
    Scene::build(lib, top, &Palette::from_technology(&tech()), &|_| true, &[])
}

#[test]
fn a_solid_poly_rectangle_lands_where_expected() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    // poly is solid #E03030 at 60% over white; a 100×60 DBU box centred.
    let lib = single("poly", Rect::new(-50, -30, 50, 30));
    let scene = scene_of(&lib);
    // The scene origin is the cell centre, so the view centre (0, 0) works.
    let img = render(device, queue, &scene, view_1to1());

    let inside = pixel(&img, 100, 100);
    let expected = [
        (0.6 * 224.0 + 0.4 * 255.0) as u8,
        (0.6 * 48.0 + 0.4 * 255.0) as u8,
        (0.6 * 48.0 + 0.4 * 255.0) as u8,
    ];
    for (got, want) in inside.iter().zip(expected) {
        assert!(
            got.abs_diff(want) <= 3,
            "inside {inside:?}, expected {expected:?}"
        );
    }
    // Outside the box: untouched white.
    assert_eq!(pixel(&img, 100, 20), [255, 255, 255]);
    assert_eq!(pixel(&img, 20, 100), [255, 255, 255]);
    // The outline is full strength: x from 50 to 150, y from 70 to 130.
    assert_eq!(pixel(&img, 50, 100), [224, 48, 48]);
    assert_eq!(pixel(&img, 100, 70), [224, 48, 48]);
    // Up in the layout is up on screen: the box is symmetric, so check with
    // an off-centre box below instead.
    let low = single("poly", Rect::new(-10, -90, 10, -60));
    let img = render(
        device,
        queue,
        &scene_of(&low),
        ViewParams {
            center: [0.0, 75.0],
            ..view_1to1()
        },
    );
    // Centre of the box is 150 DBU below the view centre: screen y = 100 + 150.
    // That is off-canvas, so nothing should be drawn in the upper half.
    assert!((0..100).all(|y| pixel(&img, 100, y) == [255, 255, 255]));
}

#[test]
fn y_points_up() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    // Two boxes: poly at the top (y > 0), metal1 at the bottom.
    let mut doc = Document::new(Library::new("t", 1000));
    let poly = doc.layer("poly");
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("t");
    let c = ed.create_cell("top").unwrap();
    ed.add_shape(c, poly, Shape::Rect(Rect::new(-20, 40, 20, 80)))
        .unwrap();
    ed.add_shape(c, m1, Shape::Rect(Rect::new(-20, -80, 20, -40)))
        .unwrap();
    ed.commit();
    let lib = doc.into_library();
    let img = render(device, queue, &scene_of(&lib), view_1to1());
    // Outline pixels: poly red near the top of the image, metal1 blue near the bottom.
    assert_eq!(pixel(&img, 80, 40), [224, 48, 48]);
    assert_eq!(pixel(&img, 80, 160), [65, 105, 225]);
}

#[test]
fn patterns_leave_gaps_and_outline_only_layers_stay_hollow() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    // ndiff is hatched: inside the shape some pixels are strong line pixels
    // and others only a faint wash.
    let lib = single("ndiff", Rect::new(-80, -80, 80, 80));
    let img = render(device, queue, &scene_of(&lib), view_1to1());
    let interior: Vec<[u8; 3]> = (40..160)
        .flat_map(|y| (40..160).map(move |x| (x, y)))
        .map(|(x, y)| pixel(&img, x, y))
        .collect();
    let dark = interior.iter().filter(|p| p[1] < 170).count();
    let light = interior.iter().filter(|p| p[1] > 200).count();
    assert!(dark > 500 && light > 5000, "dark {dark}, light {light}");

    // A layer the technology does not know is drawn as a grey outline only.
    let lib = single("mystery", Rect::new(-80, -80, 80, 80));
    let img = render(device, queue, &scene_of(&lib), view_1to1());
    assert_eq!(pixel(&img, 100, 100), [255, 255, 255]);
    assert_eq!(pixel(&img, 20, 100), [128, 128, 128]);
}

#[test]
fn tiny_shapes_stay_visible_when_zoomed_out() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    // A 2 DBU contact viewed at 0.01 px/DBU would be 0.02 px wide.
    let lib = single("contact", Rect::new(-1, -1, 1, 1));
    let img = render(
        device,
        queue,
        &scene_of(&lib),
        ViewParams {
            points_per_dbu: 0.01,
            ..view_1to1()
        },
    );
    let drawn = (95..105)
        .flat_map(|y| (95..105).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&img, x, y) != [255, 255, 255])
        .count();
    assert!(drawn >= 1, "the tiny contact vanished");
}

#[test]
fn the_imported_not_gate_renders() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../iclp-io/tests/fixtures/legacy/NOT_GATE.txt");
    let lib = iclp_io::legacy::load(&path, &tech()).unwrap().library;
    let scene = scene_of(&lib);
    assert_eq!(scene.len(), 14);
    let extent = scene.extent().unwrap();
    // Fit the 1.6 × 2.2 µm gate into the canvas.
    let scale = 180.0 / extent.height() as f64;
    let img = render(
        device,
        queue,
        &scene,
        ViewParams {
            center: [
                (extent.x0 + extent.x1) as f64 / 2.0,
                (extent.y0 + extent.y1) as f64 / 2.0,
            ],
            points_per_dbu: scale,
            size_px: [SIZE as f32, SIZE as f32],
            pixels_per_point: 1.0,
        },
    );
    let colored = img.chunks(4).filter(|p| p[..3] != [255, 255, 255]).count();
    let total = (SIZE * SIZE) as usize;
    assert!(
        colored > total / 10,
        "only {colored} of {total} pixels drawn"
    );
    // The poly gate's vertical strip passes through (1300, -1000).
    let to_px = |x: f64, y: f64| {
        let cx = (extent.x0 + extent.x1) as f64 / 2.0;
        let cy = (extent.y0 + extent.y1) as f64 / 2.0;
        (
            (100.0 + (x - cx) * scale) as u32,
            (100.0 - (y - cy) * scale) as u32,
        )
    };
    let (gx, gy) = to_px(1300.0, -1000.0);
    let gate = pixel(&img, gx, gy);
    assert!(
        gate[0] > gate[1] + 60 && gate[0] > gate[2] + 60,
        "gate pixel {gate:?} is not red"
    );
}

#[test]
fn scenes_sort_into_technology_drawing_order() {
    // No GPU needed: metal1 drawn before poly in the database still ends up
    // after poly in the scene, because iclp-edu lists poly first.
    let mut doc = Document::new(Library::new("t", 1000));
    let m1 = doc.layer("metal1");
    let poly = doc.layer("poly");
    let mut ed = doc.edit("t");
    let c = ed.create_cell("top").unwrap();
    ed.add_shape(c, m1, Shape::Rect(Rect::new(0, 0, 10, 10)))
        .unwrap();
    ed.add_shape(c, poly, Shape::Rect(Rect::new(0, 0, 10, 10)))
        .unwrap();
    ed.commit();
    let lib = doc.into_library();
    let scene = scene_of(&lib);
    let colors: Vec<u32> = scene
        .instances()
        .iter()
        .map(|i| i.color & 0xff_ffff)
        .collect();
    assert_eq!(colors, [0x30_30E0, 0xE1_6941]);
    // Hidden layers are left out.
    let only_poly = Scene::build(
        &lib,
        c,
        &Palette::from_technology(&tech()),
        &|l| l == poly,
        &[],
    );
    assert_eq!(only_poly.len(), 1);
}

#[test]
fn polygons_and_wires_become_rectangles() {
    use iclp_geom::{Path, PathEnd, Point, Polygon};
    let mut doc = Document::new(Library::new("t", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("t");
    let c = ed.create_cell("top").unwrap();
    let ell = Polygon::new(vec![
        Point::new(0, 0),
        Point::new(60, 0),
        Point::new(60, 20),
        Point::new(20, 20),
        Point::new(20, 60),
        Point::new(0, 60),
    ])
    .unwrap();
    ed.add_shape(c, m1, Shape::Polygon(ell)).unwrap();
    let wire = Path::new(
        vec![Point::new(100, 0), Point::new(100, 50)],
        10,
        PathEnd::Flush,
    )
    .unwrap();
    ed.add_shape(c, m1, Shape::Path(wire)).unwrap();
    let diagonal = Polygon::new(vec![
        Point::new(200, 0),
        Point::new(250, 0),
        Point::new(200, 50),
    ])
    .unwrap();
    ed.add_shape(c, m1, Shape::Polygon(diagonal)).unwrap();
    ed.commit();
    let lib = doc.into_library();
    let scene = scene_of(&lib);
    // The L becomes two rectangles, the wire one, the triangle its box.
    assert_eq!(scene.len(), 4);
    assert_eq!(scene.approximated(), 1);
}

/// A million rectangles: 1000 placements of a cell holding 1000. Prints how
/// long flattening and drawing take. Run with
/// `cargo test --release -p iclp-render -- --ignored --nocapture`.
#[test]
#[ignore = "performance measurement, not a check"]
fn a_million_rectangles() {
    use iclp_db::Instance;
    use iclp_geom::Transform;
    use std::time::Instant;

    let mut doc = Document::new(Library::new("big", 1000));
    let layers = ["ndiff", "poly", "contact", "metal1"].map(|l| doc.layer(l));
    let mut ed = doc.edit("build");
    let leaf = ed.create_cell("leaf").unwrap();
    for i in 0..1000i64 {
        let (x, y) = ((i % 40) * 500, (i / 40) * 500);
        let layer = layers[(i % 4) as usize];
        ed.add_shape(leaf, layer, Shape::Rect(Rect::new(x, y, x + 300, y + 300)))
            .unwrap();
    }
    let top = ed.create_cell("top").unwrap();
    for j in 0..1000i64 {
        let t = Transform::translate((j % 32) * 21_000, (j / 32) * 13_000);
        ed.add_instance(top, Instance::new(leaf, t)).unwrap();
    }
    ed.commit();
    let lib = doc.into_library();

    let start = Instant::now();
    let scene = Scene::build(
        &lib,
        top,
        &Palette::from_technology(&tech()),
        &|_| true,
        &[],
    );
    let built = start.elapsed();
    assert_eq!(scene.len(), 1_000_000);
    eprintln!("Scene::build of 1M rectangles: {built:?}");

    let Some(gpu) = gpu() else { return };
    let (device, queue) = &*gpu;
    let extent = scene.extent().unwrap();
    let view = ViewParams {
        center: [
            (extent.x0 + extent.x1) as f64 / 2.0,
            (extent.y0 + extent.y1) as f64 / 2.0,
        ],
        points_per_dbu: f64::from(SIZE) / extent.width().max(extent.height()) as f64,
        size_px: [SIZE as f32; 2],
        pixels_per_point: 1.0,
    };
    let start = Instant::now();
    let _ = render(device, queue, &scene, view);
    eprintln!(
        "upload + draw + read back, whole design in view: {:?}",
        start.elapsed()
    );
}

#[test]
fn derived_layers_are_drawn_on_top() {
    let mut doc = Document::new(Library::new("t", 1000));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("draw");
    let c = ed.create_cell("c").unwrap();
    ed.add_shape(c, poly, Shape::Rect(Rect::new(0, 0, 100, 100)))
        .unwrap();
    ed.commit();
    let tech = tech();
    let style = *tech.layer_style(tech.any_layer("gate").unwrap());
    let region = iclp_geom::Region::from_rect(Rect::new(25, 25, 75, 75));
    let palette = Palette::from_technology(&tech);
    let scene = Scene::build(doc.library(), c, &palette, &|_| true, &[(style, region)]);
    assert_eq!(scene.len(), 2);
    assert_eq!(scene.instances()[1].rect, [-25.0, -25.0, 25.0, 25.0]);
}
