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
                editing_layer_idx: None,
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

#[test]
fn test_all_26_brushes_symmetry_and_custom_tip() {
    use crate::tools::brushes::{self, BrushPreset, CustomBrushTip, StrokeContext, SymmetryMode};

    let sel = Selection::new(128, 128);
    let tip_surf = Surface::filled(16, 16, ColorRgba::BLACK);
    let custom_tip = CustomBrushTip::from_surface("Square".to_string(), &tip_surf);

    for &preset in BrushPreset::ALL.iter().chain(std::iter::once(&BrushPreset::CustomTip)) {
        let mut layer = if preset.is_eraser() {
            crate::engine::Layer::new_filled("Bg", 128, 128, ColorRgba::from_rgb(40, 180, 120))
        } else {
            crate::engine::Layer::new("Draw", 128, 128)
        };
        let sctx = StrokeContext {
            preset,
            radius: 8.0,
            hardness: 0.7,
            opacity: 1.0,
            antialiasing: true,
            alpha_blending: true,
            angle_deg: 45.0,
            pressure: 0.85,
            symmetry: SymmetryMode::Quad,
            radial_axes: 6,
            smart_erase_target: Some([40, 180, 120, 255]),
            smart_erase_tolerance: 25.0,
            custom_tip: Some(&custom_tip),
        };
        let dirty = brushes::stroke_layer_segment(
            &mut layer,
            &sel,
            [20.0, 20.0],
            [50.0, 45.0],
            ColorRgba::TPX_EMERALD,
            sctx,
        );
        assert!(!dirty.is_empty(), "Brush {:?} produced empty dirty rect", preset);
        let prev = brushes::render_brush_preview(preset, true, Some(&custom_tip));
        assert_eq!((prev.width, prev.height), (96, 24));
    }
}

#[test]
fn test_masks_clipping_styles_groups_smart_layers_and_pit_v2() {
    use crate::engine::{AlignKind, FloatingOverlay, LayerStyle, ShapeLayerData, TextLayerData};

    let mut doc = Document::new_blank("StudioTest", 160, 120, ColorRgba::WHITE);
    doc.add_group();
    doc.add_text_layer(TextLayerData {
        text: "TPX".to_string(),
        pos: [20.0, 20.0],
        color: ColorRgba::TPX_EMERALD,
        font_family: "Segoe UI".to_string(),
        font_size: 36.0,
        bold: true,
        italic: false,
        underline: false,
        align: TextAlign::Left,
        antialiasing: true,
    });
    doc.add_shape_layer(ShapeLayerData {
        rect: [40.0, 30.0, 120.0, 90.0],
        kind: ShapeKind::Star5,
        draw_mode: ShapeDrawMode::FilledWithOutline,
        stroke_color: ColorRgba::BLACK,
        fill_color: ColorRgba::TPX_MINT,
        stroke_width: 3.0,
        corner_radius: 8.0,
        antialiasing: true,
    });

    let mut style = LayerStyle::default();
    style.drop_shadow.enabled = true;
    style.outer_glow.enabled = true;
    style.stroke.enabled = true;
    style.bevel.enabled = true;
    doc.active_layer_mut().style = style;
    doc.active_layer_mut().mark_style_modified();
    doc.active_layer_mut().add_mask(true);
    doc.active_layer_mut().clipped = true;
    doc.align_active_layer(AlignKind::CenterH);
    doc.mark_dirty_all();
    doc.update_composite();

    let inv = adjustments::invert_colors(&doc.active_layer_ref().surface, &Selection::new(160, 120));
    doc.set_overlay(Some(FloatingOverlay {
        target_layer_index: doc.active_layer,
        replace_layer: true,
        surface: inv,
        split_x: Some(80.0),
    }));
    doc.update_composite();
    doc.set_overlay(None);

    let pit_path = std::env::temp_dir().join("paintit_v2_test.pit");
    io::save_document(&doc, &pit_path, 92).expect("save v2 pit");
    match io::load_file(&pit_path).expect("load v2 pit") {
        LoadedDocument::Layered(w, h, layers) => {
            assert_eq!((w, h), (160, 120));
            assert_eq!(layers.len(), doc.layers.len());
            assert!(layers.last().unwrap().style.is_active());
            assert!(layers.last().unwrap().mask.is_some());
            assert!(layers.last().unwrap().clipped);
        }
        _ => panic!("Expected layered .pit v2"),
    }
    let _ = std::fs::remove_file(&pit_path);
}

#[test]
fn test_retouch_inpaint_perspective_bg_remove_selection_refine_and_svg() {
    use crate::effects::bg_remove;
    use crate::tools::{retouch, transform::PerspectiveTransform, LiquifyMode};

    let mut sel = Selection::new(100, 100);
    sel.select_rect(IntRect::new(25, 25, 50, 50), SelectionCombineMode::Replace);
    sel.expand_or_contract(4);
    sel.expand_or_contract(-2);
    sel.smooth(2);
    sel.border(6);
    sel.feather(3.0);
    assert!(sel.is_active());

    let mut surf = Surface::filled(96, 96, ColorRgba::from_rgb(120, 160, 200));
    for y in 40..56 {
        for x in 40..56 {
            surf.set_pixel(x, y, [255, 20, 20, 255]);
        }
    }
    let full = Selection::new(96, 96);
    let _ = retouch::smudge_segment(&mut surf, &full, [10.0, 10.0], [30.0, 30.0], 8.0, 0.6);
    let _ = retouch::liquify_dab(&mut surf, &full, [20.0, 20.0], [28.0, 24.0], 14.0, 0.7, LiquifyMode::Push);
    let _ = retouch::liquify_dab(&mut surf, &full, [20.0, 20.0], [20.0, 20.0], 14.0, 0.7, LiquifyMode::Bloat);
    let _ = retouch::dodge_burn_segment(&mut surf, &full, [10.0, 80.0], [30.0, 80.0], 8.0, 0.6, false);
    let _ = retouch::blur_sharpen_segment(&mut surf, &full, [10.0, 70.0], [30.0, 70.0], 8.0, 0.6, false);
    let snap = surf.clone();
    let _ = retouch::healing_brush_segment(&mut surf, &snap, &full, [44.0, 44.0], [50.0, 50.0], [-25.0, -25.0], 8.0);

    let mut mask = vec![0u8; 96 * 96];
    for y in 40..56 {
        for x in 40..56 {
            mask[y * 96 + x] = 255;
        }
    }
    let dirty = retouch::content_aware_inpaint(&mut surf, &mask);
    assert!(!dirty.is_empty());
    assert!(surf.get_pixel(48, 48)[2] > 140);

    let src_box = Surface::filled(40, 40, ColorRgba::TPX_EMERALD);
    let mut pt = PerspectiveTransform::from_rect(src_box, IntRect::new(20, 20, 40, 40), surf.clone(), 0);
    pt.corners[0] = [28.0, 15.0];
    pt.corners[1] = [65.0, 22.0];
    let mut dst = Surface::new(96, 96);
    pt.render_into(&mut dst);
    assert!(dst.data.iter().skip(3).step_by(4).any(|&a| a > 0));

    let mut fg_test = Surface::filled(80, 80, ColorRgba::WHITE);
    for y in 20..60 {
        for x in 20..60 {
            fg_test.set_pixel(x, y, [10, 220, 90, 255]);
        }
    }
    let cutout = bg_remove::remove_background(&fg_test, 15.0, 1.0);
    assert_eq!(cutout.get_pixel(2, 2)[3], 0);
    assert_eq!(cutout.get_pixel(40, 40)[3], 255);

    let svg_path = std::path::Path::new("TPX Logo/NoBGSVG.svg");
    if svg_path.exists() {
        match io::load_file(svg_path).expect("load TPX SVG") {
            LoadedDocument::Flat(s) => {
                assert!(s.width >= 512 && s.height >= 512);
                let png_bytes = io::encode_surface_to_bytes(&s, io::ExportFormat::Png, 90).unwrap();
                let jpg_bytes = io::encode_surface_to_bytes(&s, io::ExportFormat::Jpeg, 85).unwrap();
                assert!(!png_bytes.is_empty() && !jpg_bytes.is_empty());
            }
            _ => panic!("Expected flat rasterized SVG"),
        }
    }
}
