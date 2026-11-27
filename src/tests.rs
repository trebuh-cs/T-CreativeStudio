use std::time::Instant;

use crate::effects::{adjustments, filters, CurveChannel, EffectConfig};
use crate::engine::{
    BlendMode, ColorRgba, Compositor, Document, IntRect, ResampleMethod, Selection,
    SelectionCombineMode, Surface,
};
use crate::io::{self, LoadedDocument};
use crate::tools::{
    fill, gradient, raster, shapes, text, DashStyle, FloodMode, GradientKind, GradientMode,
    InteractiveCurve, InteractiveGradient, InteractiveShape, ShapeDrawMode, ShapeKind, TextAlign,
};

#[test]
fn test_color_conversions_roundtrip() {
    let samples = [
        ColorRgba::from_rgb(0, 0, 0),
        ColorRgba::from_rgb(255, 255, 255),
        ColorRgba::TPX_GREEN,
        ColorRgba::TPX_EMERALD,
        ColorRgba::TPX_MINT,
        ColorRgba::from_rgb(42, 137, 219),
        ColorRgba::from_rgb(200, 50, 120),
    ];
    for c in samples {
        let (h, s, v) = c.to_hsv();
        let back_hsv = ColorRgba::from_hsv(h, s, v, c.a);
        assert!(c.r.abs_diff(back_hsv.r) <= 1);
        assert!(c.g.abs_diff(back_hsv.g) <= 1);
        assert!(c.b.abs_diff(back_hsv.b) <= 1);

        let (hl, sl, l) = c.to_hsl();
        let back_hsl = ColorRgba::from_hsl(hl, sl, l, c.a);
        assert!(c.r.abs_diff(back_hsl.r) <= 1);
        assert!(c.g.abs_diff(back_hsl.g) <= 1);
        assert!(c.b.abs_diff(back_hsl.b) <= 1);

        let hex = c.to_hex();
        assert_eq!(ColorRgba::from_hex(&hex), Some(c));
    }
}

#[test]
fn test_all_14_blend_modes_and_dirty_rect_compositing() {
    let mut doc = Document::new_blank("BlendTest", 128, 128, ColorRgba::from_rgb(80, 120, 180));
    doc.add_layer();
    doc.active_layer_mut().surface.fill(ColorRgba::new(220, 140, 60, 180));

    for mode in BlendMode::ALL {
        doc.active_layer_mut().blend_mode = mode;
        doc.active_layer_mut().opacity = 200;
        doc.mark_dirty_all();
        doc.update_composite();
        let full = doc.composite.clone();

        // Dirty-rect partial update must match full composite bit-for-bit!
        let sub = IntRect::new(16, 20, 64, 48);
        let mut partial = full.clone();
        Compositor::composite_region(&doc.layers, &mut partial, sub, None);
        assert_eq!(full.data, partial.data, "Mismatch on blend mode {:?}", mode);
    }
}

#[test]
fn test_selection_modes_and_marching_ants() {
    let mut sel = Selection::new(100, 100);
    sel.select_rect(IntRect::new(10, 10, 40, 40), SelectionCombineMode::Replace);
    assert!(sel.contains(20, 20));
    assert!(!sel.contains(5, 5));
    assert_eq!(sel.bounds, Some(IntRect::new(10, 10, 40, 40)));
    assert!(!sel.outline_segments.is_empty());

    // Subtract inner hole
    sel.select_rect(IntRect::new(20, 20, 20, 20), SelectionCombineMode::Subtract);
    assert!(sel.contains(15, 15));
    assert!(!sel.contains(25, 25));

    // Add ellipse
    sel.select_ellipse(IntRect::new(50, 50, 30, 30), SelectionCombineMode::Add);
    assert!(sel.contains(65, 65));

    // Translate
    sel.translate(5, 5);
    assert!(sel.contains(70, 70));

    // Invert
    sel.invert();
    assert!(sel.contains(0, 0));
    assert!(!sel.contains(70, 70));

    // Polygon lasso
    sel.select_polygon(&[(10.0, 10.0), (50.0, 10.0), (30.0, 50.0)], SelectionCombineMode::Replace);
    assert!(sel.contains(30, 20));
    assert!(!sel.contains(5, 5));
}

#[test]
fn test_tools_brush_fill_gradient_shapes_curve_text() {
    let mut surf = Surface::filled(200, 200, ColorRgba::WHITE);
    let sel = Selection::new(200, 200);

    // Brush stroke
    let dirty = raster::stroke_brush_segment(
        &mut surf,
        &sel,
        [20.0, 20.0],
        [80.0, 20.0],
        ColorRgba::TPX_EMERALD,
        raster::BrushParams {
            radius: 6.0,
            hardness: 0.8,
            antialiasing: true,
            alpha_blending: true,
        },
        false,
    );
    assert!(!dirty.is_empty());
    assert_eq!(surf.get_pixel(50, 20), ColorRgba::TPX_EMERALD.to_array());

    // Pencil
    raster::stroke_pencil_segment(&mut surf, &sel, [5, 5], [15, 5], ColorRgba::BLACK, true);
    assert_eq!(surf.get_pixel(10, 5), ColorRgba::BLACK.to_array());

    // Paint bucket fill white background -> blue
    let fill_dirty = fill::paint_bucket_fill(
        &mut surf,
        &sel,
        150,
        150,
        ColorRgba::from_rgb(20, 60, 200),
        10.0,
        FloodMode::Contiguous,
        true,
    );
    assert!(!fill_dirty.is_empty());
    assert_eq!(surf.get_pixel(180, 180), [20, 60, 200, 255]);

    // Magic wand
    let mut wand_sel = Selection::new(200, 200);
    fill::magic_wand_select(
        &surf,
        &mut wand_sel,
        180,
        180,
        5.0,
        FloodMode::Contiguous,
        SelectionCombineMode::Replace,
    );
    assert!(wand_sel.contains(150, 150));
    assert!(!wand_sel.contains(50, 20));

    // All 5 gradient kinds
    for kind in GradientKind::ALL {
        let mut out = Surface::new(200, 200);
        gradient::render_gradient(
            &surf,
            &mut out,
            &sel,
            &InteractiveGradient {
                start: [10.0, 10.0],
                end: [180.0, 180.0],
                primary: ColorRgba::TPX_GREEN,
                secondary: ColorRgba::BLACK,
                kind,
                mode: GradientMode::Color,
                swapped: false,
            },
        );
        assert_eq!(out.get_pixel(10, 10)[3], 255);
    }

    // All 9 shape kinds + Cubic Bézier Curve
    for kind in ShapeKind::ALL {
        let mut s = Surface::new(120, 120);
        let s_sel = Selection::new(120, 120);
        shapes::render_shape(
            &mut s,
            &s_sel,
            &InteractiveShape {
                rect: [20.0, 20.0, 100.0, 100.0],
                kind,
                draw_mode: ShapeDrawMode::FilledWithOutline,
                stroke_color: ColorRgba::BLACK,
                fill_color: ColorRgba::TPX_MINT,
                stroke_width: 3.0,
                corner_radius: 10.0,
                antialiasing: true,
            },
        );
        assert!(s.data.iter().skip(3).step_by(4).any(|&a| a > 0), "Shape {:?} rendered empty", kind);
    }

    let mut cv_surf = Surface::new(120, 120);
    shapes::render_curve(
        &mut cv_surf,
        &Selection::new(120, 120),
        &InteractiveCurve {
            pts: [[10.0, 60.0], [40.0, 10.0], [80.0, 110.0], [110.0, 60.0]],
            color: ColorRgba::TPX_GREEN,
            width: 4.0,
            dash: DashStyle::Dashed,
            arrow_start: true,
            arrow_end: true,
            antialiasing: true,
        },
    );
    assert!(cv_surf.data.iter().skip(3).step_by(4).any(|&a| a > 0));

    // System font text rendering
    let mut txt_surf = Surface::new(240, 80);
    text::render_text(
        &mut txt_surf,
        &Selection::new(240, 80),
        "PaintIt TPX",
        [10.0, 10.0],
        ColorRgba::WHITE,
        "Segoe UI",
        32.0,
        true,
        false,
        true,
        TextAlign::Left,
        true,
    );
    assert!(txt_surf.data.iter().skip(3).step_by(4).any(|&a| a > 0));
}

#[test]
fn test_all_adjustments_and_effects() {
    let mut src = Surface::filled(96, 96, ColorRgba::from_rgb(100, 150, 200));
    for y in 20..70 {
        for x in 20..70 {
            src.set_pixel(x, y, [(x * 3) as u8, (y * 3) as u8, 120, 255]);
        }
    }
    let sel = Selection::new(96, 96);

    // Quick adjustments
    let inv = adjustments::invert_colors(&src, &sel);
    assert_eq!(inv.get_pixel(0, 0), [155, 105, 55, 255]);
    let bw = adjustments::black_and_white(&src, &sel);
    assert_eq!(bw.get_pixel(0, 0)[0], bw.get_pixel(0, 0)[1]);
    let _ = adjustments::sepia(&src, &sel);
    let _ = adjustments::auto_level(&src, &sel);

    // All dialog-based effects & adjustments
    let configs = vec![
        EffectConfig::BrightnessContrast { brightness: 20.0, contrast: 15.0 },
        EffectConfig::HueSaturation { hue: 45.0, saturation: 130.0, lightness: 10.0 },
        EffectConfig::Levels { in_black: 10, in_white: 240, gamma: 1.2, out_black: 0, out_white: 255 },
        EffectConfig::Curves { points: vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]], channel: CurveChannel::Rgb },
        EffectConfig::Posterize { levels: 5 },
        EffectConfig::TemperatureTint { temperature: 25.0, tint: -10.0 },
        EffectConfig::GaussianBlur { radius: 4.0 },
        EffectConfig::BoxBlur { radius: 3 },
        EffectConfig::MotionBlur { angle: 30.0, distance: 8 },
        EffectConfig::RadialBlur { angle: 10.0 },
        EffectConfig::ZoomBlur { amount: 25.0 },
        EffectConfig::AddNoise { intensity: 25.0, saturation: 100.0, coverage: 100.0, seed: 42 },
        EffectConfig::Median { radius: 2, percentile: 50.0 },
        EffectConfig::Sharpen { amount: 8.0 },
        EffectConfig::Glow { radius: 4.0, brightness: 15.0, contrast: 10.0 },
        EffectConfig::Vignette { radius: 0.7, density: 0.6 },
        EffectConfig::EdgeDetect { angle: 45.0 },
        EffectConfig::Emboss { angle: 45.0 },
        EffectConfig::Outline { thickness: 2, intensity: 50.0 },
        EffectConfig::Pixelate { cell_size: 8 },
        EffectConfig::Bulge { amount: 50.0 },
        EffectConfig::Twist { amount: 90.0, size: 1.0 },
        EffectConfig::FrostedGlass { scatter: 3, seed: 7 },
        EffectConfig::OilPainting { brush_size: 2, coarseness: 12 },
        EffectConfig::PencilSketch { tip_size: 3, range: 0.0 },
        EffectConfig::Clouds { scale: 64.0, roughness: 0.5, seed: 99 },
        EffectConfig::GridLines { cell_size: 16, line_width: 1 },
    ];

    for cfg in configs {
        let out = cfg.apply(&src, &sel, ColorRgba::TPX_EMERALD, ColorRgba::BLACK);
        assert_eq!(out.width, src.width);
        assert_eq!(out.height, src.height);
    }
}

#[test]
fn test_document_layers_history_and_pit_file_roundtrip() {
    let mut doc = Document::new_blank("Project", 160, 120, ColorRgba::WHITE);
    doc.add_layer();
    doc.active_layer_mut().name = "Neon Accent".to_string();
    doc.active_layer_mut().blend_mode = BlendMode::Screen;
    doc.active_layer_mut().opacity = 180;
    doc.active_layer_mut().surface.fill(ColorRgba::TPX_EMERALD);
    doc.push_history("Fill Neon");

    assert_eq!(doc.layers.len(), 2);

    // Undo / Redo roundtrip
    assert!(doc.undo());
    assert!(doc.redo());
    assert_eq!(doc.layers[1].name, "Neon Accent");
    assert_eq!(doc.layers[1].blend_mode, BlendMode::Screen);
    assert_eq!(doc.layers[1].opacity, 180);

    // Save & reload native `.pit` layered file + PNG
    let tmp = std::env::temp_dir();
    let pit_path = tmp.join("paintit_unit_test.pit");
    let png_path = tmp.join("paintit_unit_test.png");

    io::save_document(&doc, &pit_path, 92).expect("save .pit");
    match io::load_file(&pit_path).expect("load .pit") {
        LoadedDocument::Layered(w, h, layers) => {
            assert_eq!((w, h), (160, 120));
            assert_eq!(layers.len(), 2);
            assert_eq!(layers[1].name, "Neon Accent");
            assert_eq!(layers[1].blend_mode, BlendMode::Screen);
            assert_eq!(layers[1].opacity, 180);
            assert_eq!(layers[1].surface.data, doc.layers[1].surface.data);
        }
        _ => panic!("Expected layered .pit"),
    }

    io::save_document(&doc, &png_path, 92).expect("save .png");
    match io::load_file(&png_path).expect("load .png") {
        LoadedDocument::Flat(surf) => {
            assert_eq!((surf.width, surf.height), (160, 120));
        }
        _ => panic!("Expected flat PNG"),
    }

    let _ = std::fs::remove_file(&pit_path);
    let _ = std::fs::remove_file(&png_path);

    // Geometry transforms
    doc.resize_image(80, 60, ResampleMethod::Lanczos3);
    assert_eq!((doc.width, doc.height), (80, 60));
    doc.rotate_90_cw();
    assert_eq!((doc.width, doc.height), (60, 80));
    doc.flatten();
    assert_eq!(doc.layers.len(), 1);
}

#[test]
fn test_1080p_multilayer_performance_benchmark() {
    let mut doc = Document::new_blank("Perf1080p", 1920, 1080, ColorRgba::WHITE);
    doc.add_layer();
    doc.active_layer_mut().surface.fill(ColorRgba::new(30, 238, 118, 128));
    doc.active_layer_mut().blend_mode = BlendMode::Overlay;
    doc.add_layer();
    doc.active_layer_mut().surface.fill(ColorRgba::new(73, 236, 193, 96));
    doc.active_layer_mut().blend_mode = BlendMode::Screen;

    let t0 = Instant::now();
    doc.mark_dirty_all();
    doc.update_composite();
    let full_comp_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let sel = Selection::new(1920, 1080);
    let dirty = raster::stroke_brush_segment(
        &mut doc.active_layer_mut().surface,
        &sel,
        [200.0, 200.0],
        [400.0, 350.0],
        ColorRgba::TPX_GREEN,
        raster::BrushParams {
            radius: 15.0,
            hardness: 0.7,
            antialiasing: true,
            alpha_blending: true,
        },
        false,
    );
    doc.mark_dirty_rect(dirty);
    doc.update_composite();
    let brush_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let _blurred = filters::gaussian_blur(&doc.layers[1].surface, &sel, 8.0);
    let blur_ms = t2.elapsed().as_secs_f64() * 1000.0;

    println!(
        "[PaintIt 1080p Benchmark] 3-Layer Composite: {:.2} ms | Brush+DirtyComp: {:.2} ms | GaussianBlur(r=8): {:.2} ms",
        full_comp_ms, brush_ms, blur_ms
    );
}
