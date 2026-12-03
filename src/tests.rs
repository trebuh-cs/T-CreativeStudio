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
                repeat: crate::tools::GradientRepeat::NoRepeat,
                alpha_blending: true,
                swapped: false,
            },
        );
        assert_eq!(out.get_pixel(10, 10)[3], 255);
    }

    // All 15 Paint.NET shape kinds + Cubic Bézier Curve
    for kind in ShapeKind::ALL {
        let mut s = Surface::new(120, 120);
        let s_sel = Selection::new(120, 120);
        shapes::render_shape(
            &mut s,
            &s_sel,
            &InteractiveShape {
                rect: [20.0, 20.0, 100.0, 100.0],
                angle: 0.0,
                pivot_offset: [0.0, 0.0],
                kind,
                draw_mode: ShapeDrawMode::FilledWithOutline,
                stroke_color: ColorRgba::BLACK,
                fill_color: ColorRgba::TPX_MINT,
                stroke_width: 3.0,
                corner_radius: 10.0,
                dash_style: DashStyle::Solid,
                antialiasing: true,
                alpha_blending: true,
                swapped: false,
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
            alpha_blending: true,
            swapped: false,
            spline_mode: true,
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
        "[T-CreativeStudio 1080p Benchmark] 3-Layer Composite: {:.2} ms | Brush+DirtyComp: {:.2} ms | GaussianBlur(r=8): {:.2} ms",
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
            wrap_tile: false,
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
        strikethrough: false,
        align: TextAlign::Left,
        antialiasing: true,
    });
    doc.add_shape_layer(ShapeLayerData {
        rect: [40.0, 30.0, 120.0, 90.0],
        angle: 0.0,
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


#[test]
fn test_v030_alternate_history_branching_and_pruning() {
    use crate::engine::HistorySettings;

    let mut doc = Document::new_blank("AltHist", 64, 64, ColorRgba::WHITE);
    doc.history_settings = HistorySettings {
        max_tree_length: 40,
        max_branches: 4,
        max_branch_age_mins: 180,
        min_undo_for_branch: 5,
        max_total_nodes: 120,
        max_memory_mb: 100,
    };

    // Push 7 edits along Main
    for i in 1..=7 {
        doc.active_layer_mut()
            .surface
            .set_pixel(i, i, [i as u8 * 20, 100, 200, 255]);
        doc.push_history(format!("Edit {i}"));
    }
    let main_tip = doc.history.current_id;
    assert_eq!(doc.history.branches.len(), 1);

    // Undo 5 times (reaches min_undo_for_branch = 5!)
    for _ in 0..5 {
        assert!(doc.undo());
    }
    assert_eq!(doc.history.undo_streak, 5);

    // Making a new edit MUST automatically fork Timeline 2 without destroying Main!
    doc.active_layer_mut().surface.set_pixel(50, 50, [255, 0, 128, 255]);
    doc.push_history("Alternate Fork Edit");
    assert_eq!(doc.history.branches.len(), 2, "Expected automatic Alternate Timeline fork after 5 undos!");
    let alt_tip = doc.history.current_id;
    assert!(doc.history.nodes.contains_key(&main_tip), "Main tip must survive after fork!");

    // Jump back to Main tip and verify pixel (7, 7) is intact!
    assert!(doc.jump_history_node(main_tip));
    assert_eq!(doc.active_layer_ref().surface.get_pixel(7, 7), [140, 100, 200, 255]);

    // Jump back to Alternate Timeline tip and verify pixel (50, 50) is intact!
    assert!(doc.jump_history_node(alt_tip));
    assert_eq!(doc.active_layer_ref().surface.get_pixel(50, 50), [255, 0, 128, 255]);

    // Manual forks exceeding max_branches=4 must prune gracefully!
    for k in 0..5 {
        doc.fork_branch(Some(format!("Idea {k}")));
    }
    assert!(doc.history.branches.len() <= 4, "max_branches cap must be enforced");
}

#[test]
fn test_v030_fast_line_curve_spline_benchmark() {
    let mut surf = Surface::new(1920, 1080);
    let sel = Selection::new(1920, 1080);
    let curve = InteractiveCurve {
        pts: [[100.0, 900.0], [580.0, 180.0], [1280.0, 920.0], [1820.0, 140.0]],
        color: ColorRgba::TPX_EMERALD,
        width: 14.0,
        dash: DashStyle::Solid,
        arrow_start: false,
        arrow_end: true,
        antialiasing: true,
        alpha_blending: true,
        swapped: false,
        spline_mode: true,
    };

    let t0 = Instant::now();
    shapes::render_curve(&mut surf, &sel, &curve);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio Line/Curve 1080p Spline] rendered in {:.2} ms", ms);

    // Spline mode must pass directly through inner control points (580, 180) and (1280, 920)!
    assert!(surf.get_pixel(580, 180)[3] > 200, "Spline must pass through nub 1!");
    assert!(surf.get_pixel(1280, 920)[3] > 200, "Spline must pass through nub 2!");
    assert!(ms < 80.0, "Line/Curve render took too long: {ms:.2} ms");
}

#[test]
fn test_v030_all_14_stylized_effects_adjustments_and_adjustment_layers() {
    use crate::effects::DitherMode;

    let mut src = Surface::filled(96, 96, ColorRgba::from_rgb(70, 110, 180));
    for y in 16..80 {
        for x in 16..80 {
            src.set_pixel(x, y, [(x * 3) as u8, (y * 3) as u8, 200, 255]);
        }
    }
    let sel = Selection::new(96, 96);

    let configs = vec![
        EffectConfig::ColorBalance {
            shadows: [10.0, 0.0, -10.0],
            midtones: [0.0, 15.0, 0.0],
            highlights: [15.0, 5.0, -15.0],
        },
        EffectConfig::ShadowsHighlights { shadows_lift: 35.0, highlights_recover: 25.0 },
        EffectConfig::SelectiveColor { target_hue: 210.0, hue_shift: 30.0, sat_shift: 25.0, light_shift: 5.0 },
        EffectConfig::GradientMap {
            dark: ColorRgba::from_rgb(10, 15, 40),
            mid: ColorRgba::TPX_EMERALD,
            light: ColorRgba::WHITE,
        },
        EffectConfig::CinematicBloom { threshold: 165.0, intensity: 0.9, anamorphic_streak: 20.0 },
        EffectConfig::VintageFilm { grain: 22.0, fade: 0.2, warmth: 0.3, seed: 42 },
        EffectConfig::ChromaticAberration { strength: 6.0, radial: true },
        EffectConfig::GlitchVhs { intensity: 0.6, slice_count: 10, rgb_shift: 6.0, seed: 99 },
        EffectConfig::ComicHalftone { dot_size: 6.0, angle: 30.0, color_mode: true },
        EffectConfig::CrtScanlines { line_spacing: 3, darkness: 0.5, curvature: 0.2 },
        EffectConfig::RetroDither { levels: 4, mode: DitherMode::Bayer4x4 },
        EffectConfig::RetroDither { levels: 4, mode: DitherMode::FloydSteinberg },
        EffectConfig::Duotone { shadow: ColorRgba::from_rgb(20, 20, 60), highlight: ColorRgba::TPX_EMERALD, contrast: 1.2 },
        EffectConfig::PixelSort { low_thresh: 0.2, high_thresh: 0.85, vertical: false },
        EffectConfig::Kuwahara { radius: 3 },
        EffectConfig::StainedGlass { cell_size: 20, border_width: 1.5, seed: 7 },
        EffectConfig::AsciiMatrix { cell_size: 8, green_matrix: true },
        EffectConfig::Kaleidoscope { segments: 8, rotation: 15.0 },
        EffectConfig::WaveRipple { amplitude: 8.0, wavelength: 32.0, phase: 0.5 },
    ];

    for cfg in configs {
        let out = cfg.apply(&src, &sel, ColorRgba::TPX_EMERALD, ColorRgba::BLACK);
        assert_eq!((out.width, out.height), (96, 96));
    }

    // Dominant palette extraction
    let pal = adjustments::extract_dominant_palette(&src, 8);
    assert!(!pal.is_empty() && pal.len() <= 8);

    // Non-destructive Adjustment Layer compositing + `.pit` roundtrip
    let mut doc = Document::new_blank("AdjTest", 64, 64, ColorRgba::from_rgb(100, 150, 200));
    doc.add_adjustment_layer(EffectConfig::InvertColors);
    doc.update_composite();
    assert_eq!(doc.composite.get_pixel(32, 32), [155, 105, 55, 255]);

    let pit_path = std::env::temp_dir().join("paintit_v030_adj.pit");
    io::save_document(&doc, &pit_path, 92).expect("save adj pit");
    match io::load_file(&pit_path).expect("load adj pit") {
        LoadedDocument::Layered(_, _, layers) => {
            assert_eq!(layers.len(), 2);
            assert!(layers[1].is_adjustment());
        }
        _ => panic!("Expected layered .pit with adjustment layer"),
    }
    let _ = std::fs::remove_file(&pit_path);
}

#[test]
fn test_v030_vector_pen_mesh_warp_color_range_quick_mask_and_seamless_tile() {
    use crate::tools::brushes::{self, BrushPreset, StrokeContext, SymmetryMode};
    use crate::tools::{MeshWarp, PenNode, VectorPath};

    // Vector Pen: multi-node Bezier path stroke, fill, and selection
    let mut path = VectorPath::default();
    path.nodes.push(PenNode { pos: [10.0, 50.0], handle_in: [-10.0, 0.0], handle_out: [15.0, -30.0] });
    path.nodes.push(PenNode { pos: [70.0, 50.0], handle_in: [-15.0, 30.0], handle_out: [10.0, 0.0] });
    path.nodes.push(PenNode::corner([40.0, 85.0]));
    path.closed = true;

    let mut layer = crate::engine::Layer::new("PenLayer", 96, 96);
    let sel = Selection::new(96, 96);
    let fill_dirty = path.fill_into(&mut layer.surface, &sel, ColorRgba::TPX_MINT);
    assert!(!fill_dirty.is_empty());

    let sctx = StrokeContext {
        preset: BrushPreset::Fineliner,
        radius: 3.0,
        hardness: 0.9,
        opacity: 1.0,
        antialiasing: true,
        alpha_blending: true,
        angle_deg: 0.0,
        pressure: 1.0,
        symmetry: SymmetryMode::Off,
        radial_axes: 6,
        smart_erase_target: None,
        smart_erase_tolerance: 25.0,
        custom_tip: None,
        wrap_tile: true,
    };
    let stroke_dirty = path.stroke_with_brush(&mut layer, &sel, ColorRgba::BLACK, sctx);
    assert!(!stroke_dirty.is_empty());

    let mut psel = Selection::new(96, 96);
    path.to_selection(&mut psel, SelectionCombineMode::Replace);
    assert!(psel.is_active());

    // Seamless Tile Mode wrap-around stroke across left/right boundary!
    let mut tile_layer = crate::engine::Layer::new("Tile", 64, 64);
    let tile_sel = Selection::new(64, 64);
    brushes::stroke_layer_segment(&mut tile_layer, &tile_sel, [1.0, 32.0], [1.0, 32.0], ColorRgba::TPX_EMERALD, sctx);
    assert!(tile_layer.surface.get_pixel(63, 32)[3] > 0, "Seamless tile stroke must wrap from x=1 to x=63!");

    // Quick Mask paint + Color Range selection
    let mut qsel = Selection::new(64, 64);
    brushes::stroke_quick_mask_segment(&mut qsel, [20.0, 20.0], [40.0, 20.0], 255, sctx);
    qsel.recompute_cache();
    assert!(qsel.contains(30, 20));

    let mut cr_sel = Selection::new(96, 96);
    cr_sel.select_color_range(&layer.surface, [73, 236, 193], 45.0, false, SelectionCombineMode::Replace);
    assert!(cr_sel.is_active());

    // Mesh Warp 4x4 grid
    let src_box = Surface::filled(48, 48, ColorRgba::TPX_EMERALD);
    let mut mw = MeshWarp::new(src_box, IntRect::new(20, 20, 48, 48), Surface::new(96, 96), 0, 4);
    mw.pts[5] = [42.0, 28.0];
    mw.pts[10] = [56.0, 58.0];
    let mut warped = Surface::new(96, 96);
    mw.render_into(&mut warped);
    assert!(warped.data.iter().skip(3).step_by(4).any(|&a| a > 0));
}

#[test]
fn test_v030_animation_studio_onion_skin_gif_spritesheet_and_timelapse() {
    let mut doc = Document::new_blank("AnimTest", 64, 64, ColorRgba::WHITE);
    doc.active_layer_mut().surface.set_pixel(10, 32, [255, 0, 0, 255]);
    doc.push_history("Frame 1 dot");

    doc.add_blank_frame();
    doc.active_layer_mut().surface.set_pixel(32, 32, [0, 200, 80, 255]);
    doc.push_history("Frame 2 dot");

    doc.duplicate_frame();
    doc.active_layer_mut().surface.set_pixel(50, 32, [0, 100, 255, 255]);
    doc.push_history("Frame 3 dot");

    assert_eq!(doc.animation.frames.len(), 3);
    assert!(doc.timelapse.len() >= 3);

    // Onion skin blending
    doc.animation.onion_skin = true;
    doc.switch_frame(1);
    doc.mark_dirty_all();
    doc.update_composite();
    assert!(doc.onion_composite.is_some());

    // Playback stepping
    doc.animation.playing = true;
    doc.animation.fps = 20.0;
    assert!(doc.step_animation(0.06));
    assert_eq!(doc.animation.current_frame, 2);

    // Export Animated GIF, Sprite Sheet PNG, PNG Sequence, and Timelapse GIF!
    let tmp = std::env::temp_dir();
    let gif_path = tmp.join("paintit_v030_anim.gif");
    let sheet_path = tmp.join("paintit_v030_sheet.png");
    let tl_path = tmp.join("paintit_v030_timelapse.gif");
    let seq_dir = tmp.join("paintit_v030_seq");

    let gif_bytes = doc.animation.export_gif(&gif_path, doc.width, doc.height).expect("export anim gif");
    assert!(gif_bytes > 100);
    let (sw, sh) = doc.animation.export_spritesheet(&sheet_path, doc.width, doc.height, 2, 4).expect("export spritesheet");
    assert_eq!((sw, sh), (64 * 2 + 4, 64 * 2 + 4));
    let seq_count = doc.animation.export_png_sequence(&seq_dir, doc.width, doc.height).expect("export png seq");
    assert_eq!(seq_count, 3);
    let tl_bytes = doc.timelapse.export_gif(&tl_path, 8.0).expect("export timelapse gif");
    assert!(tl_bytes > 100);

    let _ = std::fs::remove_file(&gif_path);
    let _ = std::fs::remove_file(&sheet_path);
    let _ = std::fs::remove_file(&tl_path);
    let _ = std::fs::remove_dir_all(&seq_dir);
}


#[test]
fn test_v040_main_monitor_placement_and_100mb_animation_history() {
    use crate::engine::HistorySettings;

    // 1. Main-monitor placement resolver must return sane window bounds
    let cfg = io::AppConfig::default();
    let (pos, size, maxed) = io::resolve_initial_window_rect(&cfg);
    assert!(size[0] >= 900.0 && size[1] >= 600.0);
    assert!(pos[0].is_finite() && pos[1].is_finite());
    assert!(!maxed);

    // 2. Generous 100MB default HistorySettings
    let hs = HistorySettings::default();
    assert_eq!(hs.max_memory_mb, 100);
    assert_eq!(hs.max_tree_length, 500);
    assert_eq!(hs.max_branches, 32);

    // 3. Animation Base Image + Onion Skin over OPAQUE colored background + Full Alternate History sync!
    let mut doc = Document::new_blank("AnimV4", 64, 64, ColorRgba::from_rgb(35, 55, 95));
    // Paint a base feature on Frame 1 and set it as Base Image
    doc.active_layer_mut().surface.set_pixel(5, 5, [220, 220, 40, 255]);
    doc.set_base_from_current_frame();
    assert!(doc.animation.base_layers.is_some());

    // Add Frame 2 from Base Image -> must inherit Base Image AND give us a fresh transparent Ink layer on top!
    doc.add_frame_from_base();
    assert_eq!(doc.animation.frames.len(), 2);
    assert_eq!(doc.layers.len(), 2);
    assert_eq!(doc.layers[0].surface.get_pixel(5, 5), [220, 220, 40, 255]);
    // Draw moving stroke on Frame 2 Ink layer
    doc.active_layer_mut().surface.set_pixel(25, 25, [255, 40, 40, 255]);
    doc.push_history("Frame 2 Ink");

    // Add Frame 3 from Base Image and turn on Onion Skinning!
    doc.add_frame_from_base();
    assert_eq!(doc.animation.frames.len(), 3);
    doc.animation.onion_skin = true;
    doc.animation.onion_on_top = true;
    doc.animation.onion_skip_bg = true;
    doc.mark_dirty_all();
    doc.update_composite();

    // Even though Frame 3 has an OPAQUE blue background rgb(35,55,95), the Onion Skin ghost from Frame 2
    // MUST be clearly visible at (25, 25), while background pixel (50, 50) remains pure untouched blue!
    let disp = doc.display_composite();
    let ghost_px = disp.get_pixel(25, 25);
    let bg_px = disp.get_pixel(50, 50);
    assert_eq!(bg_px, [35, 55, 95, 255], "Static opaque background must NOT be muddied by onion skin!");
    assert_ne!(ghost_px, [35, 55, 95, 255], "Onion skin ghost MUST be visible over opaque backgrounds!");

    // Geometry resize on multi-frame animation must resize ALL frames + Base Image consistently!
    doc.resize_image(48, 48, ResampleMethod::Bilinear);
    assert_eq!((doc.width, doc.height), (48, 48));
    for f in &doc.animation.frames {
        assert_eq!((f.layers[0].surface.width, f.layers[0].surface.height), (48, 48));
    }

    // Undo MUST restore full 64x64 multi-frame state cleanly!
    assert!(doc.undo());
    assert_eq!((doc.width, doc.height), (64, 64));
    assert_eq!(doc.animation.frames.len(), 3);

    // Undo past Frame 3 creation -> must drop back to 2 frames!
    assert!(doc.undo());
    assert_eq!(doc.animation.frames.len(), 2);

    // Redo -> restores Frame 3!
    assert!(doc.redo());
    assert_eq!(doc.animation.frames.len(), 3);
    assert!(doc.history.total_memory_bytes() > 0);
}

#[test]
fn test_v040_svg_logo_creator_booleans_spline_bend_and_svg_roundtrip() {
    use crate::engine::Layer;
    use crate::tools::vector_logo::{
        export_layers_to_svg, render_vector_layer, BooleanOp, LogoShapeKind, VectorLayerData,
    };

    let mut vdata = VectorLayerData::new();

    // 1. Base Circle at center (100, 100) radius 60
    let c_idx = vdata.add_primitive(
        LogoShapeKind::Ellipse,
        [100.0, 100.0],
        [120.0, 120.0],
        ColorRgba::TPX_EMERALD,
        ColorRgba::BLACK,
    );
    assert_eq!(c_idx, 0);

    // 2. Overlapping Subtract Rectangle right through the middle -> must dynamically carve a hole!
    let s_idx = vdata.add_primitive(
        LogoShapeKind::Rectangle,
        [100.0, 100.0],
        [44.0, 44.0],
        ColorRgba::WHITE,
        ColorRgba::BLACK,
    );
    vdata.objects[s_idx].boolean_op = BooleanOp::Subtract;
    assert!(vdata.is_actively_interacting(s_idx));

    // 3. Spline-Bent Arrow curving smoothly across the bottom!
    let a_idx = vdata.add_primitive(
        LogoShapeKind::Arrow,
        [100.0, 170.0],
        [140.0, 40.0],
        ColorRgba::TPX_MINT,
        ColorRgba::BLACK,
    );
    vdata.objects[a_idx].bend_enabled = true;
    vdata.objects[a_idx].spine = vec![[30.0, 180.0], [80.0, 145.0], [130.0, 190.0], [175.0, 160.0]];
    vdata.objects[a_idx].bend_sharpness = 0.2;

    let mut surf = Surface::new(200, 220);
    let t0 = Instant::now();
    render_vector_layer(&mut surf, &vdata);
    let render_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio SVG Logo Render] 3 Boolean+Bent shapes in {:.2} ms", render_ms);

    // Center (100, 100) MUST be carved transparent by the Subtract rectangle!
    assert_eq!(surf.get_pixel(100, 100)[3], 0, "Subtract Boolean must carve center transparent!");
    // Circle rim at (100, 55) MUST remain solid TPX Emerald!
    assert_eq!(surf.get_pixel(100, 55)[3], 255, "Non-overlapped circle rim must remain solid!");

    // Test converting a bent shape to editable nodes & verifying Union/Intersect/Exclude don't panic
    let mut node_clone = vdata.objects[a_idx].clone();
    node_clone.convert_to_editable_nodes();
    assert!(node_clone.custom_nodes.len() >= 4);

    // Export to real SVG and roundtrip-parse & rasterize via resvg!
    let layer = Layer::new_vector_layer("TPX Logo", 200, 220, vdata);
    let svg_str = export_layers_to_svg(200, 220, &[layer]);
    assert!(svg_str.contains("<svg") && svg_str.contains("<mask") && svg_str.contains("<path"));

    let svg_path = std::env::temp_dir().join("t_creativestudio_logo_test.svg");
    std::fs::write(&svg_path, svg_str.as_bytes()).expect("write svg");
    match io::load_file(&svg_path).expect("resvg roundtrip load") {
        LoadedDocument::Flat(rasterized) => {
            assert!(rasterized.width >= 200 && rasterized.height >= 200);
            assert!(rasterized.data.iter().skip(3).step_by(4).any(|&a| a > 0));
        }
        _ => panic!("Expected flat rasterized SVG from resvg"),
    }
    let _ = std::fs::remove_file(&svg_path);
}

#[test]
fn test_v100_audio_studio_noise_reduction_dsp_and_wav_roundtrip() {
    use crate::audio::{
        compute_spectrogram_rgba, export_wav_file, generate_audio, load_audio_file, AudioEffect,
        AudioGeneratorKind, AudioProject, EqPreset, FadeCurve,
    };

    let mut proj = AudioProject::new();
    let sr = proj.sample_rate;

    // Build 1.5s clip: first 0.5s pure white noise hiss, next 1.0s clean 440Hz tone + same hiss!
    let mut noise = generate_audio(AudioGeneratorKind::WhiteNoise, sr, 1.5, 440.0, 880.0, 0.12, 120.0);
    let tone = generate_audio(AudioGeneratorKind::Sine, sr, 1.0, 440.0, 440.0, 0.55, 120.0);
    let tone_start = (0.5 * sr as f32) as usize;
    for (i, &(l, r)) in tone.iter().enumerate() {
        if tone_start + i < noise.len() {
            noise[tone_start + i].0 = (noise[tone_start + i].0 + l).clamp(-1.0, 1.0);
            noise[tone_start + i].1 = (noise[tone_start + i].1 + r).clamp(-1.0, 1.0);
        }
    }

    let rms = |slice: &[(f32, f32)]| -> f32 {
        let sum: f64 = slice.iter().map(|&(l, r)| (l * l + r * r) as f64 * 0.5).sum();
        (sum / slice.len().max(1) as f64).sqrt() as f32
    };
    let noise_rms_before = rms(&noise[2048..tone_start - 2048]);
    let tone_rms_before = rms(&noise[tone_start + 4096..noise.len() - 4096]);

    proj.add_clip_to_track(0, "Voice+Hiss", 0.0, noise);

    // Step 1: Select noisy intro (0.05s..0.45s) & Capture Audacity-style Noise Profile!
    proj.selection_secs = Some((0.05, 0.45));
    proj.capture_noise_profile_from_selection().expect("capture noise profile");
    assert!(proj.noise_profile.is_some());

    // Step 2: Clear selection & apply Dynamic Spectral Noise Reduction across full clip!
    proj.selection_secs = None;
    let t0 = Instant::now();
    proj.apply_effect(&AudioEffect::NoiseReduction {
        reduction_db: 24.0,
        sensitivity: 6.0,
        freq_smoothing: 3,
    })
    .expect("apply noise reduction");
    let nr_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio Audio NR] 1.5s stereo STFT Noise Reduction in {:.2} ms", nr_ms);

    let cleaned = &proj.tracks[0].clips[0].samples;
    let noise_rms_after = rms(&cleaned[2048..tone_start - 2048]);
    let tone_rms_after = rms(&cleaned[tone_start + 4096..cleaned.len() - 4096]);
    assert!(
        noise_rms_after < noise_rms_before * 0.45,
        "Noise floor must drop dramatically! before={noise_rms_before:.4} after={noise_rms_after:.4}"
    );
    assert!(
        tone_rms_after > tone_rms_before * 0.55,
        "Target tone must stay strong & intelligible! before={tone_rms_before:.4} after={tone_rms_after:.4}"
    );

    // Test full Audacity DSP rack + edit ops (EQ, Compressor, Reverb, Echo, Pitch/Tempo, Split, Undo)
    proj.apply_effect(&AudioEffect::GraphicEq { bands_db: EqPreset::VoiceClarity.bands() }).unwrap();
    proj.apply_effect(&AudioEffect::Compressor { threshold_db: -18.0, ratio: 4.0, attack_ms: 8.0, release_ms: 100.0, makeup_db: 2.0 }).unwrap();
    proj.apply_effect(&AudioEffect::Reverb { room_size: 0.5, damping: 0.4, wet: 0.25 }).unwrap();
    proj.apply_effect(&AudioEffect::Echo { delay_ms: 120.0, feedback: 0.3, wet: 0.2 }).unwrap();
    proj.apply_effect(&AudioEffect::FadeIn { curve: FadeCurve::SCurve }).unwrap();
    proj.apply_effect(&AudioEffect::ChangeTempo { factor: 1.25 }).unwrap();
    proj.playhead_secs = 0.4;
    assert!(proj.split_at_playhead());
    assert_eq!(proj.tracks[0].clips.len(), 2);
    assert!(proj.undo());
    assert_eq!(proj.tracks[0].clips.len(), 1);

    // Spectrogram + WAV Export & Symphonia/Hound Re-Import Roundtrip
    let mix = proj.mixdown(0.0, proj.total_duration_secs());
    let spec = compute_spectrogram_rgba(&mix, 128, 64);
    assert_eq!(spec.len(), 128 * 64 * 4);

    let wav_path = std::env::temp_dir().join("tcs_v100_audio_test.wav");
    let bytes = export_wav_file(&wav_path, &mix, sr, false).expect("export wav");
    assert!(bytes > 1000);
    let (loaded, lsr) = load_audio_file(&wav_path, sr).expect("reload wav");
    assert_eq!(lsr, sr);
    assert_eq!(loaded.len(), mix.len());
    let _ = std::fs::remove_file(&wav_path);
}

#[test]
fn test_v100_video_editor_timeline_in_out_anim_detach_audio_and_avi_roundtrip() {
    use std::sync::Arc;
    use crate::audio::{generate_audio, AudioGeneratorKind};
    use crate::video::{
        io::{export_mjpeg_avi, import_video_file},
        render::{compose_video_frame, VideoRenderContext},
        ClipAnimKind, ClipMaskShape, EasingKind, TextAnimKind, VideoClip, VideoClipSource,
        VideoEffectKind, VideoFilterKind, VideoProject, VideoTextData, VideoTrackKind,
    };

    let mut doc = Document::new_blank("Live2D", 320, 180, ColorRgba::TPX_EMERALD);
    doc.update_composite();
    let docs = vec![doc];

    let mut vproj = VideoProject::new(320, 180, 15.0);
    let main_tr = vproj.find_track_idx(VideoTrackKind::Video, true);
    let txt_tr = vproj.find_track_idx(VideoTrackKind::Text, false);

    // 1. Live 2D Document clip with embedded audio, In/Out animations, Color Filter & Effect
    let mut main_clip = VideoClip::new(
        0,
        "Live 2D Canvas",
        main_tr,
        0.0,
        2.0,
        VideoClipSource::LiveDocument { doc_id: docs[0].id },
    );
    let audio_samps = Arc::new(generate_audio(AudioGeneratorKind::Sine, 44100, 2.0, 520.0, 520.0, 0.4, 120.0));
    main_clip.embedded_audio = Some((audio_samps, 44100));
    main_clip.anim_in = ClipAnimKind::SlideLeft;
    main_clip.anim_in_secs = 0.5;
    main_clip.anim_out = ClipAnimKind::Fade;
    main_clip.anim_out_secs = 0.5;
    main_clip.anim_easing = EasingKind::EaseOutCubic;
    main_clip.filter = VideoFilterKind::TealOrange;
    main_clip.effect = VideoEffectKind::Vignette;
    main_clip.mask_shape = ClipMaskShape::Circle;
    let main_id = vproj.add_clip(main_clip);

    // 2. Animated Text clip
    let mut txt_clip = VideoClip::new(
        0,
        "Hero Title",
        txt_tr,
        0.2,
        1.5,
        VideoClipSource::Text(VideoTextData {
            text: "TPX STUDIO".into(),
            anim_in: TextAnimKind::PopBounce,
            ..Default::default()
        }),
    );
    txt_clip.add_or_update_keyframe(0.0);
    txt_clip.pos_y = -0.15;
    txt_clip.add_or_update_keyframe(1.0);
    vproj.add_clip(txt_clip);

    // Detach Audio from Video onto Audio Track!
    vproj.selected_clip_id = Some(main_id);
    let detached_id = vproj.detach_audio_from_selected().expect("detach audio");
    assert!(vproj.clips.iter().any(|c| c.id == detached_id && c.is_audio_only()));

    // Split clip at playhead
    vproj.selected_clip_id = Some(main_id);
    vproj.playhead_secs = 1.0;
    assert!(vproj.split_at_playhead());

    // Render 8 frames + benchmark 1280x720 single frame render!
    let rctx = VideoRenderContext {
        documents: &docs,
        render_3d_frame: None,
        exact_streaming: false,
    };
    let mut frames = Vec::new();
    for i in 0..8 {
        frames.push(compose_video_frame(&vproj, i as f64 / 15.0, 320, 180, &rctx));
    }
    let t0 = Instant::now();
    let hd_frame = compose_video_frame(&vproj, 0.8, 1280, 720, &rctx);
    let hd_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio Video 720p Composite] Filter+FX+Mask+Text in {:.2} ms", hd_ms);
    assert_eq!((hd_frame.width, hd_frame.height), (1280, 720));

    // Export pure-Rust MJPEG-AVI with interleaved 16-bit Stereo PCM audio & re-import roundtrip!
    let mix = vproj.mixdown_audio(0.0, 8.0 / 15.0, 44100);
    let avi_path = std::env::temp_dir().join("tcs_v100_video_test.avi");
    let avi_bytes = export_mjpeg_avi(&avi_path, &frames, 15.0, &mix, 44100, 88).expect("export avi");
    assert!(avi_bytes > 4000);
    let (re_frames, re_fps, re_audio) = import_video_file(&avi_path, 30).expect("import avi");
    assert_eq!(re_frames.len(), 8);
    assert!((re_fps - 15.0).abs() < 1.0);
    assert!(re_audio.is_some() && !re_audio.unwrap().0.is_empty());
    let _ = std::fs::remove_file(&avi_path);
}

#[test]
fn test_v200_unified_3d_keyframes_video_on_cube_bezier_curves_and_unlimited_tracks() {
    use crate::engine::keyframes::CurveEasing;
    use crate::engine::Layer;
    use crate::studio3d::{
        raycast_scene, render_scene_3d, ExternalTextures3D, Mesh3D, Modifier3D, Primitive3D,
        Scene3D, TextureSource3D, Vec3,
    };
    use crate::tools::vector_logo::{LogoShapeKind, VectorLayerData};
    use crate::video::{
        render::{render_single_clip_surface, sample_clip_texture_at, VideoRenderContext},
        ClipKeyframe, VideoClip, VideoClipSource, VideoProject, VideoTrackKind,
    };
    use std::sync::Arc;

    // 1. Cubic-Bezier Motion Curves (smooth monotonic + overshoot BackBounce!)
    let custom = CurveEasing::CubicBezier([0.16, 1.0, 0.3, 1.0]);
    assert!((custom.eval(0.0) - 0.0).abs() < 1e-4);
    assert!((custom.eval(1.0) - 1.0).abs() < 1e-4);
    assert!(custom.eval(0.5) > 0.7, "Fast-out CubicBezier must be >0.7 at t=0.5!");
    assert!(CurveEasing::BackBounce.eval(0.8) > 1.0, "BackBounce must overshoot past 1.0!");

    // 2. Unlimited Stacked Video / Text / Audio Tracks + Track Reorder/Delete + Bezier Clip Keyframes
    let mut vproj = VideoProject::new(1280, 720, 30.0);
    let init_tracks = vproj.tracks.len();
    let _extra_v = vproj.add_track(VideoTrackKind::Video, Some("Overlay Track 99".into()));
    let _extra_t = vproj.add_track(VideoTrackKind::Text, Some("Titles 2".into()));
    let extra_a = vproj.add_track(VideoTrackKind::Audio, Some("SFX 2".into()));
    assert_eq!(vproj.tracks.len(), init_tracks + 3);
    let ov_idx = vproj.tracks.iter().position(|t| t.name == "Overlay Track 99").unwrap();
    vproj.move_track(ov_idx, 0);
    assert_eq!(vproj.tracks[0].name, "Overlay Track 99");
    assert!(vproj.remove_track(extra_a));

    // Create a vivid 2-frame synthetic video clip and animate it with Cubic-Bezier keyframes!
    let f0 = Surface::filled(64, 64, ColorRgba::new(255, 60, 40, 255));
    let f1 = Surface::filled(64, 64, ColorRgba::new(30, 238, 118, 255));
    let mut clip = VideoClip::new(
        0,
        "MinecraftClip",
        0,
        0.0,
        4.0,
        VideoClipSource::FrameSequence {
            frames: Arc::new(vec![f0, f1]),
            source_fps: 2.0,
        },
    );
    clip.keyframes.push(ClipKeyframe {
        time_secs: 0.0,
        pos_x: -0.5,
        pos_y: 0.0,
        scale: 0.5,
        rotation_deg: 0.0,
        opacity: 1.0,
        pos_3d: [0.0, 0.0, 0.0],
        rot_3d_deg: [0.0, 0.0, 0.0],
        scale_3d: [1.0, 1.0, 1.0],
        easing: CurveEasing::CubicBezier([0.42, 0.0, 0.58, 1.0]),
    });
    clip.keyframes.push(ClipKeyframe {
        time_secs: 2.0,
        pos_x: 0.5,
        pos_y: 0.0,
        scale: 1.5,
        rotation_deg: 180.0,
        opacity: 1.0,
        pos_3d: [0.0, 0.0, 0.0],
        rot_3d_deg: [0.0, 0.0, 0.0],
        scale_3d: [1.0, 1.0, 1.0],
        easing: CurveEasing::Linear,
    });
    let (mid_x, _, mid_s, mid_r, _) = clip.eval_transform(1.0);
    assert!(mid_x.abs() < 0.05 && (mid_s - 1.0).abs() < 0.05 && (mid_r - 90.0).abs() < 5.0);
    let cid = vproj.add_clip(clip);

    // 3. 3D Scene Keyframe Animation (360° Spin + Float Bob) + Live Video Mapped onto 3D Cube!
    let mut scene = Scene3D::new_starter();
    let cube_id = scene.objects[0].id;
    scene.selected_obj_id = Some(cube_id);
    assert!(scene.add_spin_360_preset(0.0, 4.0));
    scene.apply_timeline_time(2.0);
    assert!(
        (scene.objects[0].rotation_deg.y - 212.0).abs() < 45.0,
        "3D Cube must smoothly rotate via keyframes at t=2.0s (got {})!",
        scene.objects[0].rotation_deg.y
    );

    // Bind live video clip directly onto the 3D Cube!
    scene.objects[0].material.texture_source = TextureSource3D::LiveVideoClip(cid);
    scene.objects[0].material.base_color = ColorRgba::WHITE;

    // 4. Unified Layer Stack: 2D Base + Live `LayerKind::Video` + Live `LayerKind::Scene3D`!
    let mut doc = Document::new_blank("Unified2D+Vid+3D", 320, 180, ColorRgba::WHITE);
    let rctx = VideoRenderContext {
        documents: &[],
        render_3d_frame: None,
        exact_streaming: false,
    };
    let vid_surf = render_single_clip_surface(&vproj.clips[0], 0.6, 320, 180, &rctx);
    let mut vlayer = Layer::new_video_layer("Live Video", 320, 180, cid);
    vlayer.surface = vid_surf;
    doc.layers.push(vlayer);

    let live_tex = sample_clip_texture_at(&vproj.clips[0], 0.6, 128, 128, &rctx).expect("sample video frame");
    let mut ext = ExternalTextures3D::default();
    ext.video_frames.insert(cid, live_tex);
    let cube_render = render_scene_3d(&scene, 320, 180, true, &ext);
    let mut layer_3d = Layer::new_scene3d_layer("3D Cube", 320, 180);
    layer_3d.surface = cube_render;
    doc.layers.push(layer_3d);
    doc.mark_dirty_all();
    doc.update_composite();
    assert_eq!((doc.composite.width, doc.composite.height), (320, 180));

    // 5. Non-Destructive Modifiers Stack (Subdivide + Bevel + Twist + Array)
    {
        let cube = scene.objects.iter_mut().find(|o| o.id == cube_id).unwrap();
        let orig_tris = cube.cached_mesh.indices.len();
        cube.modifiers.push(Modifier3D::Subdivide { levels: 1 });
        cube.modifiers.push(Modifier3D::Bevel { amount: 0.15 });
        cube.modifiers.push(Modifier3D::Twist { angle_deg: 35.0 });
        cube.modifiers.push(Modifier3D::Array { count: 2, offset: Vec3::new(1.5, 0.0, 0.0), rot_y_deg: 15.0 });
        cube.rebuild_mesh();
        assert!(cube.cached_mesh.indices.len() >= orig_tris * 8);
    }

    // 6. SVG Logo Studio Shape -> Extruded 3D Mesh + OBJ Export/Import Roundtrip
    let mut vdata = VectorLayerData::new();
    let si = vdata.add_primitive(LogoShapeKind::Star5, [100.0, 100.0], [80.0, 80.0], ColorRgba::TPX_EMERALD, ColorRgba::BLACK);
    let poly = vdata.objects[si].eval_world_polygons().into_iter().next().unwrap_or_default();
    let star_mesh = Mesh3D::from_extruded_polygon(&poly, 0.3);
    assert!(star_mesh.indices.len() >= 20);
    let obj_path = std::env::temp_dir().join("tcs_v200_star.obj");
    let obj_bytes = star_mesh.export_obj(&obj_path).expect("export obj");
    assert!(obj_bytes > 500);
    let loaded_mesh = Mesh3D::import_obj(&obj_path).expect("import obj");
    assert_eq!(loaded_mesh.indices.len(), star_mesh.indices.len());
    let _ = std::fs::remove_file(&obj_path);

    // 7. Direct 3D Raycast + Live 3D Surface Painting + High-Quality Bilinear Viewport Benchmark!
    let hit = raycast_scene(&scene, 0.5, 0.5, 16.0 / 9.0);
    if let Some(h) = hit {
        scene.objects[h.object_idx].paint_at_uv(h.uv, ColorRgba::new(255, 40, 180, 255), 24.0);
        assert!(scene.objects[h.object_idx].texture.is_some());
    } else {
        scene.objects[0].paint_at_uv([0.5, 0.5], ColorRgba::new(255, 40, 180, 255), 24.0);
        assert!(scene.objects[0].texture.is_some());
    }

    let _ = scene.add_primitive(Primitive3D::Torus);
    let t0 = Instant::now();
    let render = render_scene_3d(&scene, 800, 450, true, &ext);
    let r_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio v2.0 3D Bilinear+Gizmos Render] 800x450 in {:.2} ms", r_ms);
    assert_eq!((render.width, render.height), (800, 450));
    assert!(render.data.iter().skip(3).step_by(4).any(|&a| a == 255));
}

#[cfg(windows)]
#[test]
fn test_v210_native_windows_mf_mp4_encode_and_zero_ffmpeg_decode() {
    use crate::video::io::{export_video_mp4_or_avi, import_video_file};

    let frames = vec![
        Surface::filled(160, 120, ColorRgba::new(220, 40, 40, 255)),
        Surface::filled(160, 120, ColorRgba::new(40, 220, 90, 255)),
        Surface::filled(160, 120, ColorRgba::new(40, 110, 240, 255)),
        Surface::filled(160, 120, ColorRgba::new(240, 210, 40, 255)),
        Surface::filled(160, 120, ColorRgba::new(30, 238, 118, 255)),
        Surface::filled(160, 120, ColorRgba::new(200, 80, 230, 255)),
    ];
    let mp4_path = std::env::temp_dir().join("tcs_v210_native_mf_test.mp4");
    let _ = std::fs::remove_file(&mp4_path);
    let (saved_path, bytes, is_mp4) =
        export_video_mp4_or_avi(&mp4_path, &frames, 12.0, &[], 44100).expect("native MF MP4 export");
    assert!(is_mp4, "Windows Media Foundation must export real H.264 .mp4 natively without FFmpeg!");
    assert!(bytes > 1000 && saved_path.exists());

    let (dec_frames, dec_fps, _aud) =
        import_video_file(&saved_path, 60).expect("native MF MP4 import without FFmpeg");
    println!(
        "[T-CreativeStudio Native Windows MF MP4] Encoded {} bytes -> Decoded {} frames @ {:.1}fps (ZERO FFmpeg!)",
        bytes,
        dec_frames.len(),
        dec_fps
    );
    assert!(dec_frames.len() >= 4, "Must decode H.264 MP4 frames natively (got {})", dec_frames.len());
    assert_eq!((dec_frames[0].width, dec_frames[0].height), (160, 120));

    // Also verify INSTANT StreamingVideoHandle (< 50ms probe!) + on-demand exact seek!
    let t_open = Instant::now();
    let stream = crate::video::streaming::StreamingVideoHandle::open_native(&saved_path)
        .expect("instant streaming MP4 open");
    let open_ms = t_open.elapsed().as_secs_f64() * 1000.0;
    let f0 = stream.sample_frame_exact(0.0);
    let f2 = stream.sample_frame_exact(0.25);
    println!(
        "[T-CreativeStudio Streaming Video] Opened MP4 in {:.2} ms (poster {}x{}, frame@0.25s {}x{})",
        open_ms, f0.width, f0.height, f2.width, f2.height
    );
    assert_eq!((f0.width, f0.height), (160, 120));
    let _ = std::fs::remove_file(&saved_path);
}

#[test]
fn test_v220_3d_screen_z_occlusion_back_texture_non_overlap_and_auto_keyframe() {
    use crate::engine::keyframes::CurveEasing;
    use crate::studio3d::{render_scene_3d, ExternalTextures3D, Scene3D, ScreenPlane3D};
    use crate::video::{VideoClip, VideoClipSource, VideoProject, VideoTrackKind};
    use std::sync::Arc;

    // 1. Strict Non-Overlap Timeline + Universal Track Reordering + Starting Z-Depth!
    let mut vp = VideoProject::new(1280, 720, 30.0);
    assert!(vp.tracks.is_empty(), "Timeline must start clean without clutter tracks!");
    let t1 = vp.find_non_overlapping_track(VideoTrackKind::Video, 0.0, 4.0, 0);
    let _c1 = vp.add_clip(VideoClip::new(0, "ClipA", t1, 0.0, 4.0, VideoClipSource::Image(Arc::new(Surface::filled(16, 16, ColorRgba::new(220, 40, 40, 255))))));
    // Placing a second clip at the SAME time [1..5] MUST auto-spawn a separate track (NO same-track overlap)!
    // Note: new visual tracks insert at top (index 0) and shift ClipA's track_idx to 1!
    let t2 = vp.find_non_overlapping_track(VideoTrackKind::Video, 1.0, 5.0, 0);
    assert_eq!(vp.tracks.len(), 2, "Overlapping clips must spawn a second track!");
    assert_ne!(vp.clips[0].track_idx, t2, "Overlapping clips must NOT occupy the same track!");
    let _c2 = vp.add_clip(VideoClip::new(0, "ClipB", t2, 1.0, 4.0, VideoClipSource::Image(Arc::new(Surface::filled(16, 16, ColorRgba::new(40, 220, 40, 255))))));
    // Placing a clip AFTER [5..8] can cleanly reuse an existing track (no 3rd track needed)!
    let t3 = vp.find_non_overlapping_track(VideoTrackKind::Video, 5.0, 8.0, 0);
    assert_eq!(vp.tracks.len(), 2, "Non-overlapping clip at [5..8] must reuse an existing track!");
    assert!(!vp.has_overlap(t3, 5.0, 8.0, 0));

    // 2. Auto-Keyframe Rule: once a clip or 3D object has >=1 KF, editing automatically adds/updates a KF at playhead!
    vp.clips[0].add_or_update_keyframe_with_easing(0.0, CurveEasing::Linear);
    vp.clips[0].pos_x = 0.42;
    vp.clips[0].auto_keyframe_if_animated(2.0, CurveEasing::EaseInOut);
    assert_eq!(vp.clips[0].keyframes.len(), 2, "Auto-keyframe must automatically record a 2nd keyframe at t=2.0s!");

    // 3. True 3D Z-Depth Occlusion (Cube IN FRONT of Red 2D Screen at Z=+0.8 vs BEHIND Red 2D Screen at Z=-0.8!)
    //    AND 180° Back-of-Screen Custom Blue Texture!
    let mut scene = Scene3D::new_starter();
    assert!(scene.camera.is_front_default(), "Standard 3D camera must face straight front (+Z forward, -Z back)!");
    let front_red = Surface::filled(200, 120, ColorRgba::new(230, 30, 30, 255));
    let back_blue = Surface::filled(200, 120, ColorRgba::new(30, 80, 240, 255));

    // Cube at Z = +0.8 (IN FRONT of red screen at Z = 0.0) -> center pixel MUST be emerald green (NOT red)!
    scene.objects[0].position.z = 0.8;
    let mut ext = ExternalTextures3D::default();
    ext.screen_planes.push(ScreenPlane3D {
        clip_id: None,
        front: &front_red,
        back: Some(&back_blue),
        mirror_back: false,
        back_color: ColorRgba::BLACK,
        pos_3d: crate::studio3d::Vec3::ZERO,
        rot_3d_deg: crate::studio3d::Vec3::ZERO,
        scale_3d: crate::studio3d::Vec3::ONE,
        perspective_3d: false,
        opacity: 1.0,
    });
    let r_front = render_scene_3d(&scene, 200, 120, false, &ext);
    let px_front = r_front.get_pixel(100, 60);
    assert!(px_front[1] > px_front[0], "Cube at Z=+0.8 must be IN FRONT of red 2D screen (got {:?})!", px_front);

    // Move Cube to Z = -1.2 (BEHIND red screen at Z = 0.0) -> center pixel MUST be red (cube occluded!)
    scene.objects[0].position.z = -1.2;
    let r_behind = render_scene_3d(&scene, 200, 120, false, &ext);
    let px_behind = r_behind.get_pixel(100, 60);
    assert!(px_behind[0] > 180 && px_behind[1] < 80, "Cube at Z=-1.2 must be OCCLUDED BEHIND red 2D screen (got {:?})!", px_behind);

    // Orbit 3D Camera 180° behind the 2D screen -> center pixel MUST show the custom BLUE Back-Side Texture!
    scene.objects[0].visible = false;
    scene.camera.yaw_deg = 180.0;
    scene.camera.pitch_deg = 0.0;
    let r_back = render_scene_3d(&scene, 200, 120, false, &ext);
    let px_back = r_back.get_pixel(100, 60);
    assert!(px_back[2] > 180 && px_back[0] < 80, "Orbiting 180° behind 2D screen must reveal custom BLUE back texture (got {:?})!", px_back);

    // 4. v2.3.0: Clip-Local 3D Keyframes stick to the 3D object clip when dragged,
    //    CapCut cross-track drag auto-creates tracks, AND `R` / `Ctrl+R` Camera Resets!
    let cube_id = scene.objects[0].id;
    let c3d = vp.ensure_3d_object_clip(cube_id, "TPX Cube".into(), 2.0, 4.0);
    scene.objects[0].position.x = 0.0;
    scene.objects[0].add_or_update_keyframe(0.0, CurveEasing::Linear);
    scene.objects[0].position.x = 4.0;
    scene.objects[0].add_or_update_keyframe(2.0, CurveEasing::Linear);
    // Move clip from start=2.0s to start=5.0s -> at playhead=6.0s (local_t=1.0s), X MUST be 2.0!
    assert!(vp.move_clip_to_track_or_insert(c3d, Some(0), None, 5.0));
    let mut starts = std::collections::HashMap::new();
    starts.insert(cube_id, vp.clip_start_for_3d_object(cube_id));
    scene.apply_timeline_time_with_clips(6.0, &starts, false);
    assert!((scene.objects[0].position.x - 2.0).abs() < 0.05, "3D keyframes MUST stick to clip when moved (got x={})!", scene.objects[0].position.x);

    // Camera R (reset to keyframed camera) vs Ctrl+R (always reset to standard front)!
    scene.camera.yaw_deg = 45.0;
    scene.camera.add_or_update_keyframe(0.0, CurveEasing::Linear);
    scene.camera.yaw_deg = 120.0; // User orbited freely in viewport
    scene.camera_view_overridden = true;
    scene.reset_view_to_actual_camera(0.0);
    assert!((scene.camera.yaw_deg - 45.0).abs() < 0.1, "R must snap viewport back to keyframed camera (45°)!");
    scene.reset_camera_to_standard();
    assert!(scene.camera.is_front_default(), "Ctrl+R must ALWAYS reset camera to standard front!");

    // 5. v2.3.1 Regression Check: Moving a 2D Image Plane to X = +6.0 in 3D space (while camera is Front!)
    //    MUST render an opaque 3D studio sky at screen center (NOT transparent alpha=0 that lets a ghost duplicate bleed through)!
    let mut ext_moved = ExternalTextures3D::default();
    ext_moved.screen_planes.push(ScreenPlane3D {
        clip_id: Some(99),
        front: &front_red,
        back: Some(&back_blue),
        mirror_back: false,
        back_color: ColorRgba::BLACK,
        pos_3d: crate::studio3d::Vec3::new(12.0, 0.0, 0.0), // Moved far off-screen to the right!
        rot_3d_deg: crate::studio3d::Vec3::ZERO,
        scale_3d: crate::studio3d::Vec3::ONE,
        perspective_3d: false,
        opacity: 1.0,
    });
    let r_moved = render_scene_3d(&scene, 200, 120, false, &ext_moved);
    let px_center = r_moved.get_pixel(100, 60);
    assert_eq!(px_center[3], 255, "Moved 3D plane must render opaque 3D background so NO ghost immovable duplicate bleeds through!");
    assert!(px_center[0] < 60, "Center must be dark 3D studio sky, NOT the red plane that was moved away (got {:?})!", px_center);

    // 6. v2.4.0 Regression Check:
    //    (a) Scrolling 3D camera out (`distance = 10.0`) MUST make `is_front_default() == false` so 2D images zoom out WITH 3D objects!
    //    (b) `raycast_plane_uv` MUST accurately hit a moved/tilted 2D canvas plane in 3D space for ray-mapped painting!
    scene.camera.reset_front();
    assert!(scene.camera.is_front_default());
    scene.camera.distance = 10.0;
    assert!(!scene.camera.is_front_default(), "Zooming 3D camera out must zoom 2D images AND 3D objects together!");
    let r_zoomed = render_scene_3d(&scene, 200, 120, false, &ext);
    let corner_px = r_zoomed.get_pixel(5, 5);
    assert!(corner_px[0] < 60, "Zooming 3D camera out must shrink the red 2D screen away from corners (got {:?})!", corner_px);

    let uv_hit = crate::studio3d::raycast_plane_uv(
        &scene,
        0.5,
        0.5,
        200.0 / 120.0,
        crate::studio3d::Vec3::ZERO,
        crate::studio3d::Vec3::new(0.0, 25.0, 0.0),
        crate::studio3d::Vec3::ONE,
        false,
    );
    let (_, uv) = uv_hit.expect("Ray through center must hit tilted 2D plane!");
    assert!((uv[0] - 0.5).abs() < 0.03 && (uv[1] - 0.5).abs() < 0.03, "Center ray must hit center UV (0.5, 0.5), got {:?}!", uv);
}

#[test]
fn test_v250_bug_hunt_regressions() {
    use std::sync::Arc;
    use crate::studio3d::{
        render_scene_3d, ExternalTextures3D, Mesh3D, Primitive3D, Scene3D, ScreenPlane3D, Vec3,
    };
    use crate::video::{VideoClip, VideoClipSource, VideoProject, VideoTrackKind};

    // 1. Outward CCW winding on Sphere, Capsule, Cylinder, and Torus (NO inside-out backface culling!)
    for kind in [
        Primitive3D::Sphere,
        Primitive3D::Capsule,
        Primitive3D::Cylinder,
        Primitive3D::Torus,
    ] {
        let mesh = Mesh3D::primitive(kind);
        let mut outward_count = 0usize;
        let mut total_count = 0usize;
        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0];
            let v1 = mesh.vertices[i1];
            let v2 = mesh.vertices[i2];
            let face_n = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos));
            if face_n.len() < 1e-6 {
                continue;
            }
            let avg_n = v0.normal.add(v1.normal).add(v2.normal);
            if face_n.dot(avg_n) > 0.0 {
                outward_count += 1;
            }
            total_count += 1;
        }
        assert!(
            outward_count * 100 / total_count.max(1) >= 95,
            "Primitive {:?} has inverted winding ({}/{} outward)!",
            kind,
            outward_count,
            total_count
        );
    }

    // 2. Near-plane clipping (`w >= 0.08`): when 1+ corners of a 2D ScreenPlane go behind the camera,
    //    the visible portion MUST still render instead of popping out!
    let mut scene = Scene3D::new_starter();
    scene.objects.clear();
    scene.camera.yaw_deg = 55.0;
    scene.camera.distance = 1.1; // Left edge of quad goes behind camera plane!
    let front_red = Surface::filled(160, 96, ColorRgba::new(235, 30, 30, 255));
    let mut ext = ExternalTextures3D::default();
    ext.screen_planes.push(ScreenPlane3D {
        clip_id: Some(1),
        front: &front_red,
        back: None,
        mirror_back: true,
        back_color: ColorRgba::BLACK,
        pos_3d: Vec3::ZERO,
        rot_3d_deg: Vec3::ZERO,
        scale_3d: Vec3::ONE,
        perspective_3d: true,
        opacity: 1.0,
    });
    let clipped_render = render_scene_3d(&scene, 160, 96, false, &ext);
    let center_px = clipped_render.get_pixel(80, 48);
    assert!(
        center_px[0] > 180 && center_px[1] < 80,
        "Near-plane clipped ScreenPlane must remain visible at center (got {:?})!",
        center_px
    );

    // 3. Per-plane `mirror_back: true`: orbiting 180° behind renders the plane's own front surface!
    scene.camera.yaw_deg = 180.0;
    scene.camera.distance = 5.0;
    let mirror_render = render_scene_3d(&scene, 160, 96, false, &ext);
    let back_px = mirror_render.get_pixel(80, 48);
    assert!(
        back_px[0] > 180 && back_px[1] < 80,
        "mirror_back=true must mirror the plane's own red front texture (got {:?})!",
        back_px
    );

    // 4. VideoProject::undo() after remove_track() MUST restore BOTH tracks and clips (zero orphaned invisible clips!)
    let mut vp = VideoProject::new(320, 180, 30.0);
    let t0 = vp.add_track(VideoTrackKind::Drawing2D, None);
    let t1 = vp.add_track(VideoTrackKind::Video, None);
    vp.add_clip(VideoClip::new(
        0,
        "Img A",
        t0,
        0.0,
        3.0,
        VideoClipSource::Image(Arc::new(front_red.clone())),
    ));
    vp.add_clip(VideoClip::new(
        0,
        "Img B",
        t1,
        0.0,
        3.0,
        VideoClipSource::Image(Arc::new(front_red.clone())),
    ));
    assert_eq!(vp.tracks.len(), 2);
    assert!(vp.remove_track(0));
    assert_eq!(vp.tracks.len(), 1);
    assert!(vp.undo(), "Undo after remove_track must succeed!");
    assert_eq!(vp.tracks.len(), 2, "Undo must restore deleted track so no clip has track_idx >= tracks.len()!");
    assert!(
        vp.clips.iter().all(|c| c.track_idx < vp.tracks.len()),
        "Every restored clip must point to a valid track!"
    );

    // 5. Document::move_frame() preserves moved frame's pixel art (no overwrite on push_history!)
    let mut doc = Document::new_blank("MoveFrameTest", 32, 32, ColorRgba::WHITE);
    doc.active_layer_mut().surface.fill(ColorRgba::new(220, 20, 20, 255)); // Frame 0 = RED
    doc.add_blank_frame();
    doc.active_layer_mut().surface.fill(ColorRgba::new(20, 40, 230, 255)); // Frame 1 = BLUE
    doc.move_frame(0, 1); // Move RED frame from 0 -> 1
    let flat_f0 = Compositor::flatten(&doc.animation.frames[0].layers, 32, 32);
    let flat_f1 = Compositor::flatten(&doc.animation.frames[1].layers, 32, 32);
    assert_eq!(
        flat_f1.get_pixel(16, 16),
        [220, 20, 20, 255],
        "Moved frame 1 must keep its original RED art!"
    );
    assert_eq!(
        flat_f0.get_pixel(16, 16),
        [20, 40, 230, 255],
        "Remaining frame 0 must keep its BLUE art!"
    );

    // 6. Document::merge_layer_down() refuses to merge Scene3D into 2D layers!
    let s3d_layer = crate::engine::Layer::new_scene3d_layer("3D Scene", 32, 32);
    doc.layers.push(s3d_layer);
    doc.active_layer = doc.layers.len() - 1;
    assert!(!doc.merge_layer_down(), "merge_layer_down must refuse to flatten LayerKind::Scene3D!");

    // 7. Native Windows MF H.264 MP4 Export orientation check: TOP half RED, BOTTOM half BLUE -> MUST NOT BE UPSIDE DOWN!
    #[cfg(windows)]
    {
        let mut frame = Surface::new(64, 64);
        for y in 0..64u32 {
            let col = if y < 32 {
                [235, 25, 25, 255] // TOP = RED
            } else {
                [25, 45, 235, 255] // BOTTOM = BLUE
            };
            for x in 0..64u32 {
                frame.set_pixel(x, y, col);
            }
        }
        let frames = vec![frame.clone(), frame.clone(), frame.clone(), frame];
        let mp4_path = std::env::temp_dir().join("tcs_v250_orient_test.mp4");
        let _ = std::fs::remove_file(&mp4_path);
        let bytes = crate::video::win_mf::encode_mp4_native(&mp4_path, &frames, 24.0, &[], 44100)
            .expect("Native MF H.264 MP4 encode must succeed!");
        assert!(bytes > 256, "MP4 output must be non-empty!");
        let (dec_frames, _, _) =
            crate::video::win_mf::decode_video_native(&mp4_path, 4).expect("Decode exported MP4!");
        assert!(!dec_frames.is_empty());
        let top_px = dec_frames[0].get_pixel(32, 10);
        let bot_px = dec_frames[0].get_pixel(32, 54);
        let _ = std::fs::remove_file(&mp4_path);
        assert!(
            top_px[0] > 160 && top_px[2] < 90,
            "MP4 top half MUST be RED (not upside-down!), got {:?}",
            top_px
        );
        assert!(
            bot_px[2] > 160 && bot_px[0] < 90,
            "MP4 bottom half MUST be BLUE (not upside-down!), got {:?}",
            bot_px
        );
    }
}

#[test]
fn test_v100_smart_paint_bucket_close_gap_and_procedural_textures() {
    use crate::effects::procedural::{generate_procedural_texture, ProceduralTexKind};
    use crate::tools::fill::paint_bucket_fill_smart;

    // Draw a 40x40 black outline box inside a 64x64 white canvas with a deliberate 3px gap on top!
    let mut line_art = Surface::filled(64, 64, ColorRgba::WHITE);
    for i in 12..=52u32 {
        if !(30..=32).contains(&i) {
            line_art.set_pixel(i, 12, [0, 0, 0, 255]); // 3px gap at x=30..32
        }
        line_art.set_pixel(i, 52, [0, 0, 0, 255]);
        line_art.set_pixel(12, i, [0, 0, 0, 255]);
        line_art.set_pixel(52, i, [0, 0, 0, 255]);
    }
    let mut color_layer = Surface::new(64, 64);
    let sel = Selection::new(64, 64);

    // Fill inside box (32, 32) sampling line_art with CloseGap=3px + Expand=1px!
    paint_bucket_fill_smart(
        &mut color_layer,
        &line_art,
        &sel,
        32,
        32,
        ColorRgba::TPX_EMERALD,
        15.0,
        FloodMode::Contiguous,
        false,
        3,
        1,
    );
    assert_eq!(color_layer.get_pixel(32, 32), ColorRgba::TPX_EMERALD.to_array(), "Interior must fill!");
    assert_eq!(color_layer.get_pixel(2, 2)[3], 0, "Auto-Close Gaps MUST prevent leaking outside box!");

    // 4. Verify all 8 Procedural Texture generators run cleanly
    for kind in ProceduralTexKind::ALL {
        let tex = generate_procedural_texture(kind, 64, 64, 6.0, 42, ColorRgba::BLACK, ColorRgba::TPX_EMERALD);
        assert_eq!((tex.width, tex.height), (64, 64));
        assert!(tex.data.iter().skip(3).step_by(4).all(|&a| a == 255));
    }
}

#[test]
fn test_v260_ssaa_filmic_3d_streaming_mp4_and_big_logo() {
    use crate::studio3d::{render_scene_3d, ExternalTextures3D, Primitive3D, Scene3D};
    use crate::ui::dialogs::{VideoExportDialog, VideoExportPreset};

    // 1. Big full-bleed TPX logo & Windows taskbar icon check
    let icon = crate::ui::load_window_icon().expect("Full-bleed taskbar window icon must load!");
    assert_eq!((icon.width, icon.height), (256, 256));
    // Verify opaque rounded badge fills >= 90% of width at center row (big in taskbar!)
    let mid_y = 128usize;
    let opaque_px = (0..256usize)
        .filter(|&x| icon.rgba[(mid_y * 256 + x) * 4 + 3] > 200)
        .count();
    assert!(opaque_px >= 248, "Taskbar icon badge must fill >= 96% width (got {opaque_px}/256)!");

    // 2. ACES Filmic 3D Shading + 2x2 Supersampled AA (`quality_aa = 2`)
    let mut scene = Scene3D::new_starter();
    scene.add_primitive(Primitive3D::Sphere);
    let mut ext = ExternalTextures3D::default();
    ext.opaque_studio_bg = true;
    ext.quality_aa = 2;
    let rendered = render_scene_3d(&scene, 240, 140, false, &ext);
    assert_eq!((rendered.width, rendered.height), (240, 140));
    let cpx = rendered.get_pixel(120, 70);
    assert_eq!(cpx[3], 255);

    // 3. Video Export Quality Presets & Bitrate curve
    let mut dlg = VideoExportDialog::default();
    dlg.apply_preset(VideoExportPreset::DraftFast);
    let b_draft = dlg.computed_bitrate_bps(1280, 720);
    dlg.apply_preset(VideoExportPreset::HighCrisp);
    let b_high = dlg.computed_bitrate_bps(1280, 720);
    dlg.apply_preset(VideoExportPreset::UltraStudio);
    let b_ultra = dlg.computed_bitrate_bps(1920, 1080);
    assert!(b_draft < b_high && b_high < b_ultra, "Bitrates must scale cleanly with preset/quality!");

    // 4. Streaming Native Windows H.264 MP4 Writer with live parallel scaling + audio
    #[cfg(windows)]
    {
        let mp4_path = std::env::temp_dir().join("tcs_v260_stream_test.mp4");
        let _ = std::fs::remove_file(&mp4_path);
        let mut wtr = crate::video::win_mf::NativeMp4StreamWriter::new(
            &mp4_path,
            160,
            90,
            24.0,
            3_000_000,
            true,
            44100,
        )
        .expect("Open NativeMp4StreamWriter");
        for fi in 0..4usize {
            wtr.write_video_frame(&rendered, fi)
                .expect("Stream scaled 240x140 -> 160x90 frame into H.264");
        }
        let audio = vec![(0.05f32, -0.05f32); 44100 / 6];
        let bytes = wtr.finish(&audio, 44100).expect("Finalize streaming MP4");
        assert!(bytes > 512, "Streaming MP4 must be non-empty (got {bytes} bytes)!");
        let _ = std::fs::remove_file(&mp4_path);
    }
}

#[test]
fn test_v270_msaa_3d_edges_nv12_speed_and_resource_efficiency() {
    use std::sync::Arc;
    use std::time::Instant;
    use crate::audio::{AudioClip, AudioProject};
    use crate::studio3d::{render_scene_3d, ExternalTextures3D, Scene3D};

    // 1. 4× RGSS MSAA 3D Cube Edge Smoothness + No Flat-Face Neon Rim Glitch + 720p Speed Benchmark
    let scene = Scene3D::new_starter();
    let mut ext = ExternalTextures3D::default();
    ext.opaque_studio_bg = true;
    ext.quality_aa = 0; // Live viewport now gets crisp 4× RGSS MSAA!

    // Warm up thread-local scratch buffers
    let _warm = render_scene_3d(&scene, 640, 360, true, &ext);
    let t0 = Instant::now();
    let img_720p = render_scene_3d(&scene, 1280, 720, false, &ext);
    let ms_3d = t0.elapsed().as_secs_f64() * 1000.0;
    println!("[T-CreativeStudio v2.7 3D 4x RGSS MSAA] 1280x720 rendered in {ms_3d:.2} ms");
    assert_eq!((img_720p.width, img_720p.height), (1280, 720));

    // Verify smooth anti-aliased edge pixels exist between cube and dark studio sky!
    let mut partial_edge_px = 0usize;
    let mut cube_px = 0usize;
    for y in 120..600u32 {
        for x in 320..960u32 {
            let p = img_720p.get_pixel(x, y);
            // Green cube interior has high G relative to R/B; sky is dark slate (r<30, g<40, b<45)
            if p[1] > 140 && p[1] > p[0] + 50 {
                cube_px += 1;
            } else if p[1] > 45 && p[1] <= 140 && p[1] > p[0] + 10 {
                partial_edge_px += 1;
            }
        }
    }
    assert!(cube_px > 5000, "Starter TPX Cube must render cleanly (cube_px={cube_px})");
    assert!(
        partial_edge_px > 40,
        "4x RGSS MSAA must produce smooth intermediate AA edge pixels (got {partial_edge_px})!"
    );

    // 2. AudioProject Undo/Redo shares PCM via Arc (ZERO multi-GB deep-clone explosion!)
    let mut ap = AudioProject::new();
    let big_pcm = vec![(0.25f32, -0.25f32); 44100];
    ap.tracks[0].clips.push(AudioClip::new(1, "Voice", 0.0, big_pcm));
    let ptr_before = Arc::clone(&ap.tracks[0].clips[0].samples);
    ap.push_undo();
    ap.tracks[0].clips[0].start_secs = 2.5; // Metadata edit must NOT clone PCM!
    ap.push_undo();
    assert!(
        Arc::ptr_eq(&ptr_before, &ap.tracks[0].clips[0].samples),
        "AudioClip PCM buffer must remain Arc-shared across undo snapshots!"
    );
    assert!(ap.undo());
    assert!(Arc::ptr_eq(&ptr_before, &ap.tracks[0].clips[0].samples));

    // 3. Group layer uses 1x1 (4 bytes) instead of full-canvas RGBA surface, & single-frame doc doesn't duplicate layers!
    let grp = crate::engine::Layer::new_group("Folder", 1920, 1080);
    assert_eq!(grp.surface.data.len(), 4, "Group layer must NOT allocate 8.3 MB pixel buffer!");
    let doc = Document::new_blank("MemCheck", 512, 512, ColorRgba::WHITE);
    assert!(
        doc.animation.frames[0].layers.is_empty(),
        "Single-frame doc must NOT permanently duplicate uncompressed layers in animation.frames[0]!"
    );

    // 4. Native Windows MF NV12 H.264 Streaming Throughput Benchmark
    #[cfg(windows)]
    {
        let mp4_path = std::env::temp_dir().join("tcs_v270_nv12_bench.mp4");
        let _ = std::fs::remove_file(&mp4_path);
        let t_enc = Instant::now();
        let mut wtr = crate::video::win_mf::NativeMp4StreamWriter::new(
            &mp4_path,
            1280,
            720,
            30.0,
            8_000_000,
            true,
            44100,
        )
        .expect("Open NV12 HW NativeMp4StreamWriter");
        let audio = vec![(0.04f32, -0.04f32); 44100];
        for fi in 0..30usize {
            wtr.write_video_frame(&img_720p, fi).expect("Write 720p NV12 frame");
            if fi % 4 == 3 || fi == 29 {
                let target = (((fi + 1) as f64 / 30.0) * 44100.0).round() as usize;
                wtr.write_audio_up_to(&audio, target);
            }
        }
        let bytes = wtr.finish(&audio, 44100).expect("Finalize 720p NV12 MP4");
        let enc_ms = t_enc.elapsed().as_secs_f64() * 1000.0;
        let enc_fps = 30.0 / (enc_ms / 1000.0);
        println!(
            "[T-CreativeStudio v2.7 NV12 H.264+AAC] 30 frames @ 1280x720 encoded in {enc_ms:.1} ms ({enc_fps:.1} fps, {bytes} bytes)"
        );
        assert!(bytes > 2048);
        let _ = std::fs::remove_file(&mp4_path);
    }
}

#[test]
fn test_v280_paintnet_basic_tools_parity() {
    use crate::tools::{
        apply_box_corner_drag, apply_box_edge_drag, apply_box_rotate_around_pivot,
        snap_angle_15deg, FillPattern, FloatingPixels, FloatingSelection, GradientRepeat,
        TransformSampling,
    };

    // 1. Exact Paint.NET 8-handle Opposite-Edge & Opposite-Corner Scaling + Shift Aspect Lock + Custom Pivot Rotation!
    let mut center = [100.0f32, 100.0];
    let mut size = [80.0f32, 40.0]; // left=60, right=140, top=80, bottom=120
    // Drag Right edge (1) to x=180 -> Left edge MUST stay anchored at x=60 -> width=120, center.x=120!
    apply_box_edge_drag(&mut center, &mut size, 0.0, 1, [180.0, 100.0]);
    assert!((size[0] - 120.0).abs() < 1e-3 && (center[0] - 120.0).abs() < 1e-3);
    assert!((size[1] - 40.0).abs() < 1e-3);

    // Drag Bottom-Right corner (2) with Shift aspect lock (2:1) -> Top-Left (60, 80) MUST stay anchored!
    let mut c2 = [100.0f32, 100.0];
    let mut s2 = [80.0f32, 40.0];
    apply_box_corner_drag(&mut c2, &mut s2, 0.0, 2, [220.0, 140.0], true, 2.0);
    assert!((s2[0] - 160.0).abs() < 1e-3 && (s2[1] - 80.0).abs() < 1e-3);
    assert!((c2[0] - s2[0] * 0.5 - 60.0).abs() < 1e-3, "Top-left X must stay anchored!");
    assert!((c2[1] - s2[1] * 0.5 - 80.0).abs() < 1e-3, "Top-left Y must stay anchored!");

    // Custom pivot rotation: rotate 90° around world pivot (100, 50) -> center (100, 100) orbits to (50, 50), pivot stays fixed!
    let mut cp = [100.0f32, 100.0];
    let mut piv_off = [0.0f32, -50.0]; // world pivot = (100, 50)
    let mut ang = 0.0f32;
    let target_90 = snap_angle_15deg(88.0f32.to_radians());
    assert!((target_90.to_degrees() - 90.0).abs() < 1e-3);
    apply_box_rotate_around_pivot(&mut cp, &mut piv_off, &mut ang, target_90);
    assert!((cp[0] + piv_off[0] - 100.0).abs() < 1e-2 && (cp[1] + piv_off[1] - 50.0).abs() < 1e-2);
    assert!((cp[0] - 50.0).abs() < 1e-2 && (cp[1] - 50.0).abs() < 1e-2);

    // 2. FloatingPixels Nearest vs Bilinear + Flip H + Live sync_selection marching ants!
    let mut patch = Surface::new(4, 4);
    for y in 0..4 {
        for x in 0..4 {
            patch.set_pixel(x, y, if x < 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        }
    }
    let fp = FloatingPixels {
        pixels: patch,
        orig_bounds: IntRect::new(20, 20, 4, 4),
        center: [60.0, 60.0],
        size: [40.0, 40.0],
        angle: 0.0,
        pivot_offset: [0.0, 0.0],
        flip_h: true,
        flip_v: false,
        sampling: TransformSampling::Nearest,
        orig_sel_mask: None,
        orig_mask_dims: (128, 128),
        layer_backup: Surface::new(128, 128),
        layer_index: 0,
        is_paste: true,
        is_new_layer_paste: false,
    };
    let mut dst = Surface::new(128, 128);
    fp.render_into(&mut dst);
    // Because flip_h = true, left half (x=45) MUST be pure crisp blue [0,0,255,255] with Nearest sampling!
    assert_eq!(dst.get_pixel(45, 60), [0, 0, 255, 255]);
    assert_eq!(dst.get_pixel(75, 60), [255, 0, 0, 255]);
    let mut live_sel = Selection::new(128, 128);
    fp.sync_selection(&mut live_sel);
    assert!(live_sel.contains(60, 60) && !live_sel.contains(10, 10));

    // 3. FloatingSelection affine transform (Move Selection 8-handle parity!)
    let mut fs_sel = Selection::new(128, 128);
    fs_sel.select_rect(IntRect::new(10, 10, 20, 20), SelectionCombineMode::Replace);
    let mut fs = FloatingSelection::from_selection(&fs_sel).expect("FloatingSelection");
    fs.center = [80.0, 80.0];
    fs.size = [40.0, 20.0];
    fs.apply_to(&mut fs_sel);
    assert!(fs_sel.contains(80, 80) && !fs_sel.contains(15, 15));

    // 4. Rotated Shapes + DashStyle + New Shapes (Heart, Cross, Lightning)
    let mut sh_surf = Surface::new(128, 128);
    shapes::render_shape(
        &mut sh_surf,
        &Selection::new(128, 128),
        &InteractiveShape {
            rect: [30.0, 30.0, 98.0, 98.0],
            angle: 30.0f32.to_radians(),
            pivot_offset: [0.0, 0.0],
            kind: ShapeKind::Heart,
            draw_mode: ShapeDrawMode::FilledWithOutline,
            stroke_color: ColorRgba::BLACK,
            fill_color: ColorRgba::from_rgb(240, 40, 90),
            stroke_width: 3.0,
            corner_radius: 8.0,
            dash_style: DashStyle::Dashed,
            antialiasing: true,
            alpha_blending: true,
            swapped: false,
            editing_layer_idx: None,
        },
    );
    assert!(sh_surf.get_pixel(64, 64)[0] > 180, "Rotated Heart center must be filled!");

    // 5. GradientRepeat::Mirror & Wrap
    let g_base = Surface::filled(120, 40, ColorRgba::WHITE);
    let mut g_out = Surface::new(120, 40);
    gradient::render_gradient(
        &g_base,
        &mut g_out,
        &Selection::new(120, 40),
        &InteractiveGradient {
            start: [0.0, 20.0],
            end: [40.0, 20.0],
            primary: ColorRgba::BLACK,
            secondary: ColorRgba::WHITE,
            kind: GradientKind::Linear,
            mode: GradientMode::Color,
            repeat: GradientRepeat::Mirror,
            alpha_blending: true,
            swapped: false,
        },
    );
    // At x=0 (t=0) black; x=40 (t=1) white; x=80 (mirror t=2 -> 0) black again!
    assert!(g_out.get_pixel(1, 20)[0] < 30);
    assert!(g_out.get_pixel(40, 20)[0] > 225);
    assert!(g_out.get_pixel(80, 20)[0] < 30);

    // 6. Patterned Paint Bucket (Checkerboard using Primary + Secondary!)
    let mut b_surf = Surface::filled(32, 32, ColorRgba::WHITE);
    let sample_copy = b_surf.clone();
    let b_dirty = fill::paint_bucket_fill_patterned(
        &mut b_surf,
        &sample_copy,
        &Selection::new(32, 32),
        16,
        16,
        ColorRgba::from_rgb(255, 0, 0),
        ColorRgba::from_rgb(0, 255, 0),
        FillPattern::Checkerboard,
        10.0,
        FloodMode::Contiguous,
        true,
        0,
        0,
    );
    assert!(!b_dirty.is_empty());
    let has_red = b_surf.data.chunks_exact(4).any(|p| p == [255, 0, 0, 255]);
    let has_green = b_surf.data.chunks_exact(4).any(|p| p == [0, 255, 0, 255]);
    assert!(has_red && has_green, "Checkerboard Paint Bucket must alternate Primary & Secondary colors!");

    // 7. Translucent Pencil skip_first (zero double-blending at segment joints!)
    let mut p_surf = Surface::new(32, 32);
    let p_sel = Selection::new(32, 32);
    let semi = ColorRgba::new(255, 0, 0, 128);
    raster::stroke_pencil_segment_ex(&mut p_surf, &p_sel, [2, 10], [8, 10], semi, true, false);
    raster::stroke_pencil_segment_ex(&mut p_surf, &p_sel, [8, 10], [14, 10], semi, true, true);
    assert_eq!(p_surf.get_pixel(8, 10)[3], 128, "Joint pixel (8,10) must NOT double-blend!");

    // 8. Text strikethrough + multi-line caret measurement!
    let mut t_surf = Surface::new(220, 120);
    text::render_text_ex(
        &mut t_surf,
        &Selection::new(220, 120),
        "Line 1\nLine 2",
        [10.0, 10.0],
        ColorRgba::BLACK,
        "Segoe UI",
        24.0,
        false,
        false,
        false,
        true,
        TextAlign::Left,
        true,
        true,
    );
    let (caret_line2, lh, bounds) = text::measure_text_caret_and_bounds(
        "Line 1\nLine 2",
        9,
        [10.0, 10.0],
        "Segoe UI",
        24.0,
        false,
        false,
        TextAlign::Left,
    );
    assert!(caret_line2[1] >= 10.0 + lh - 1.0, "Caret on Line 2 must advance vertically!");
    assert!(bounds[3] > bounds[1] + lh * 1.5);
    assert!(t_surf.data.iter().skip(3).step_by(4).any(|&a| a > 0));
}

#[test]
fn test_v281_universal_clipboard_audit() {
    use crate::audio::AudioProject;
    use crate::studio3d::{Primitive3D, Scene3D, Vec3};
    use crate::tools::{FloatingPixels, TransformSampling};
    use crate::video::{VideoClip, VideoClipSource, VideoProject, VideoTrackKind};

    // 1. 2D Selection -> Copy -> Paste creates a SECOND floating area preserving exact bounds & Ellipse mask,
    //    moving it leaves the ORIGINAL pixels completely untouched!
    let mut doc = Document::new_blank("ClipAudit", 160, 160, ColorRgba::TRANSPARENT);
    // Paint a bright emerald 40x40 square at (20..60, 20..60)
    for y in 20..60 {
        for x in 20..60 {
            doc.active_layer_mut().surface.set_pixel(x, y, [30, 238, 118, 255]);
        }
    }
    // Mark an Ellipse selection over (20..60, 20..60)
    doc.selection.select_ellipse(IntRect::new(20, 20, 40, 40), SelectionCombineMode::Replace);
    let (copied_surf, copied_bounds) = doc.extract_selected_surface(false);
    let copied_mask = doc.selection.mask.clone();
    assert_eq!(copied_bounds, IntRect::new(20, 20, 40, 40));
    assert_eq!(copied_surf.get_pixel(20, 20), [30, 238, 118, 255], "Center of ellipse must be copied");
    assert_eq!(copied_surf.get_pixel(0, 0)[3], 0, "Corners outside ellipse must stay transparent");

    // Simulate Paste into FloatingPixels at the exact marked bounds, then drag it to (100, 100)!
    let mut fp = FloatingPixels {
        pixels: copied_surf,
        orig_bounds: copied_bounds,
        center: [
            copied_bounds.x as f32 + copied_bounds.w as f32 * 0.5,
            copied_bounds.y as f32 + copied_bounds.h as f32 * 0.5,
        ],
        size: [copied_bounds.w as f32, copied_bounds.h as f32],
        angle: 0.0,
        pivot_offset: [0.0, 0.0],
        flip_h: false,
        flip_v: false,
        sampling: TransformSampling::Bilinear,
        orig_sel_mask: copied_mask,
        orig_mask_dims: (160, 160),
        layer_backup: doc.active_layer_ref().surface.clone(),
        layer_index: 0,
        is_paste: true,
        is_new_layer_paste: false,
    };
    fp.center = [100.0, 100.0];
    fp.sync_selection(&mut doc.selection);
    assert!(doc.selection.contains(100, 100), "Live selection must follow moved paste!");
    assert!(!doc.selection.contains(81, 81), "Non-rectangular ellipse corners must remain unselected!");
    fp.render_into(&mut doc.active_layer_mut().surface);
    // BOTH the original area (40,40) AND the second moved copy (100,100) must be present!
    assert_eq!(doc.active_layer_ref().surface.get_pixel(40, 40), [30, 238, 118, 255]);
    assert_eq!(doc.active_layer_ref().surface.get_pixel(100, 100), [30, 238, 118, 255]);

    // 2. 3D Object Copy & Paste clones object with fresh ID + visible X offset
    let mut s3d = Scene3D::new_starter();
    let orig_obj = s3d.selected_object().cloned().expect("starter cube");
    let new_oid = s3d.paste_object(&orig_obj);
    assert_ne!(new_oid, orig_obj.id);
    assert_eq!(s3d.objects.len(), 2);
    let pasted_obj = s3d.selected_object().expect("pasted cube selected");
    assert!((pasted_obj.position.x - (orig_obj.position.x + 0.45)).abs() < 1e-4);

    // 3. Unified Timeline Clip Copy & Paste at playhead (auto-avoids overlap by spawning track above!)
    let mut vp = VideoProject::default();
    let tr = vp.add_track(VideoTrackKind::Drawing2D, None);
    let c1 = VideoClip::new(
        10,
        "Drawing 1",
        tr,
        1.0,
        2.0,
        VideoClipSource::Image(std::sync::Arc::new(Surface::filled(16, 16, ColorRgba::TPX_EMERALD))),
    );
    vp.clips.push(c1.clone());
    vp.playhead_secs = 1.5; // Overlaps c1!
    let c2_id = vp.paste_clip_at_playhead(&c1, None);
    assert_ne!(c2_id, 10);
    assert_eq!(vp.clips.len(), 2);
    let c2 = vp.clips.iter().find(|c| c.id == c2_id).unwrap();
    assert!((c2.start_secs - 1.5).abs() < 1e-4);
    assert_ne!(
        c2.track_idx,
        vp.clips.iter().find(|c| c.id == 10).unwrap().track_idx,
        "Overlapping paste at playhead must spawn a non-overlapping track!"
    );

    // 4. Audio Studio clip-level Copy / Cut / Paste without requiring a time-range drag!
    let mut ap = AudioProject::default();
    let cid = ap.add_clip_to_track(0, "Voice", 0.5, vec![(0.25, -0.25); 4410]);
    ap.selected_clip_id = Some(cid);
    ap.selection_secs = None;
    assert!(ap.copy_selection(), "Ctrl+C must copy selected audio clip even without range highlight!");
    ap.playhead_secs = 2.0;
    assert!(ap.paste_at_playhead());
    assert_eq!(ap.tracks[0].clips.len(), 2);
    assert!(ap.cut_selection(), "Ctrl+X must cut selected audio clip cleanly!");
    assert_eq!(ap.tracks[0].clips.len(), 1);

    // 5. Verify helper functions compile & run cleanly
    let _seq = crate::io::os_clipboard_seq();
    let _v = crate::io::win_v_key_down();
    let _ = Vec3::ZERO;
    let _ = Primitive3D::Cube;
}

#[test]
fn test_v290_fbf_animation_tracks_clipboard_and_alt_snap() {
    use crate::video::{
        render::{compose_video_frame, VideoRenderContext},
        FrameByFrameCell, VideoClipSource, VideoProject, VideoTrackKind,
    };

    let mut vp = VideoProject::default();
    vp.width = 128;
    vp.height = 128;

    // 1. Create TWO independent transparent 2D Frame-by-Frame Animation Groups on dedicated FBF tracks!
    let g1 = vp.create_fbf_group(Some("Hero Walk".into()), 128, 128, 10.0, 0.0);
    let g2 = vp.create_fbf_group(Some("FX Sparks".into()), 128, 128, 20.0, 0.0);
    assert_ne!(g1, g2);
    assert_eq!(
        vp.tracks.iter().filter(|t| t.kind == VideoTrackKind::FrameByFrame2D).count(),
        2,
        "Overlapping FBF groups at t=0 must stack on two separate 2D Anim (FBF) tracks!"
    );

    // 2. Add & duplicate transparent cels, paint distinct colors on cels 0, 1, 2
    let (c1_idx, _) = vp.fbf_add_blank_cell(g1, 0, 128, 128).expect("add cel 1");
    assert_eq!(c1_idx, 1);
    let (c2_idx, _) = vp.fbf_duplicate_cell(g1, 1).expect("dup cel 1");
    assert_eq!(c2_idx, 2);
    {
        let clip = vp.clips.iter_mut().find(|c| c.id == g1).unwrap();
        let fbf = clip.fbf_group_mut().unwrap();
        assert_eq!(fbf.cells.len(), 3);
        let mut s0 = Surface::new(128, 128);
        s0.set_pixel(10, 10, [255, 0, 0, 255]);
        let mut s1 = Surface::new(128, 128);
        s1.set_pixel(10, 10, [0, 255, 0, 255]);
        let mut s2 = Surface::new(128, 128);
        s2.set_pixel(10, 10, [0, 0, 255, 255]);
        fbf.cells[0].surface = std::sync::Arc::new(s0);
        fbf.cells[1].surface = std::sync::Arc::new(s1);
        fbf.cells[2].surface = std::sync::Arc::new(s2);
        // Verify onion skin compositing includes previous & next tinted ghosts!
        let onion = fbf.composite_with_onion(1).expect("onion skin");
        assert_eq!(onion.get_pixel(10, 10), [0, 255, 0, 255]);
    }

    // 3. Render FBF group at different timestamps (10 fps -> 0.1s per cel!) and verify transparency!
    let rctx = VideoRenderContext {
        documents: &[],
        render_3d_frame: None,
        exact_streaming: true,
    };
    vp.bg_color = ColorRgba::TRANSPARENT;
    let frame_0 = compose_video_frame(&vp, 0.02, 128, 128, &rctx);
    let frame_1 = compose_video_frame(&vp, 0.12, 128, 128, &rctx);
    let frame_2 = compose_video_frame(&vp, 0.22, 128, 128, &rctx);
    assert_eq!(frame_0.get_pixel(10, 10), [255, 0, 0, 255]);
    assert_eq!(frame_1.get_pixel(10, 10), [0, 255, 0, 255]);
    assert_eq!(frame_2.get_pixel(10, 10), [0, 0, 255, 255]);
    assert_eq!(frame_0.get_pixel(100, 100)[3], 0, "FBF animation must stay transparent (no background)!");

    // 4. Per-group FPS update scales duration accurately!
    vp.fbf_set_fps(g1, 5.0);
    let g1_dur = vp.clips.iter().find(|c| c.id == g1).unwrap().duration_secs;
    assert!((g1_dur - 0.6).abs() < 1e-3, "3 cels @ 5fps must equal 0.6s, got {g1_dur}");

    // 5. Split FBF Group cleanly into TWO independent FBF groups!
    vp.selected_clip_id = Some(g1);
    vp.playhead_secs = 0.25; // Inside cel 1 (0.2..0.4s) -> splits into [cel 0] and [cel 1, cel 2]!
    assert!(vp.split_at_playhead(), "FBF group must split cleanly into two groups!");
    let g1_right = vp.selected_clip_id.unwrap();
    assert_ne!(g1_right, g1);
    assert_eq!(vp.clips.iter().find(|c| c.id == g1).unwrap().fbf_group().unwrap().cells.len(), 1);
    assert_eq!(vp.clips.iter().find(|c| c.id == g1_right).unwrap().fbf_group().unwrap().cells.len(), 2);

    // 6. Pull cel OUT of FBF group onto 2D / Image track, AND pull Image clip IN to FBF group!
    let extracted_ids = vp.fbf_extract_cells_to_image_clips(g1_right, &[0], true);
    assert_eq!(extracted_ids.len(), 1);
    assert_eq!(vp.clips.iter().find(|c| c.id == g1_right).unwrap().fbf_group().unwrap().cells.len(), 1);
    let absorbed = vp.fbf_absorb_image_clip(g1, extracted_ids[0], None);
    assert!(absorbed.is_some());
    assert_eq!(vp.clips.iter().find(|c| c.id == g1).unwrap().fbf_group().unwrap().cells.len(), 2);
    assert!(vp.clips.iter().all(|c| c.id != extracted_ids[0]), "Absorbed image clip must be consumed cleanly!");

    // 7. Paste canvas pixels directly onto Timeline as Image clip AND into FBF group!
    let mut patch = Surface::new(32, 32);
    patch.fill(ColorRgba::TPX_EMERALD);
    let pasted_img_ids = vp.paste_surfaces_as_image_clips(vec![("Canvas Cutout".into(), patch.clone())], 1.5);
    assert_eq!(pasted_img_ids.len(), 1);
    assert!(matches!(
        vp.clips.iter().find(|c| c.id == pasted_img_ids[0]).unwrap().source,
        VideoClipSource::Image(_)
    ));
    let inserted = vp.fbf_insert_cells(
        g1,
        1,
        vec![FrameByFrameCell {
            id: 0,
            name: "Inserted".into(),
            surface: std::sync::Arc::new(patch),
            hold_frames: 1,
        }],
    );
    assert!(inserted.is_some());
    assert_eq!(vp.clips.iter().find(|c| c.id == g1).unwrap().fbf_group().unwrap().cells.len(), 3);

    // 8. Delete selected cels (multi-delete) & verify clean group removal when last cel is deleted!
    let (changed, deleted_group) = vp.fbf_delete_cells(g1, &[0, 2]);
    assert!(changed && !deleted_group);
    assert_eq!(vp.clips.iter().find(|c| c.id == g1).unwrap().fbf_group().unwrap().cells.len(), 1);
    let (changed2, deleted_group2) = vp.fbf_delete_cells(g1, &[0]);
    assert!(changed2 && deleted_group2);
    assert!(vp.clips.iter().all(|c| c.id != g1), "Empty FBF group must be deleted cleanly!");
}
