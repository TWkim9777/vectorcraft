//! 왼쪽 "자주 쓰는 도구 줄" (기본값) 및 "전체 도구" 전환, 캔버스 위 mm 재기(Shift 직선 고정).

use craft_geom::Point;
use egui::{Color32, Pos2, Rect, RichText, Stroke, Ui, UiBuilder, vec2};
use craft::behavior::IconId;
use craft::ui::buttons::Button;
use craft::ui::contract::{Props as _, Show as _};
use serde_json::json;
use vectorcraft_inspector::pt_to_mm;

use crate::VectorcraftApp;

pub const PANEL_WIDTH: f32 = 158.0;

/// 주어진 `strip_rect` 안에 왼쪽 자주 쓰는 도구 줄을 그린다.
pub fn show_strip_in(app: &mut VectorcraftApp, ui: &mut Ui, strip_rect: Rect) {
    let pc = ui.visuals().panel_fill;
    let dark = (0.2126 * pc.r() as f32 + 0.7152 * pc.g() as f32 + 0.0722 * pc.b() as f32) < 175.0 || ui.visuals().dark_mode;
    let bg = if dark { Color32::from_rgb(38, 41, 48) } else { Color32::from_rgb(245, 247, 250) };
    let border = if dark { Color32::from_rgb(66, 72, 84) } else { Color32::from_rgb(210, 216, 226) };
    let fg = if dark { Color32::from_rgb(244, 246, 250) } else { Color32::from_rgb(20, 24, 31) };
    let active_bg = if dark { Color32::from_rgb(37, 99, 235) } else { Color32::from_rgb(219, 234, 254) };
    let active_fg = if dark { Color32::WHITE } else { Color32::from_rgb(23, 58, 148) };

    ui.painter().rect_filled(strip_rect, 0.0, bg);
    ui.painter().line_segment(
        [Pos2::new(strip_rect.right(), strip_rect.top()), Pos2::new(strip_rect.right(), strip_rect.bottom())],
        Stroke::new(1.0, border),
    );

    let inner = strip_rect.shrink2(vec2(8.0, 8.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        let cur = app.session.tool_id();
        let btn_w = (inner.width() - 2.0).max(80.0);
        egui::ScrollArea::vertical().id_salt("ko_quick_tools_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let tools: &[(&str, &str, &str, &str)] = &[
                ("selection", "▸", "선택·이동 (V)", "객체를 클릭해 선택하거나 이동합니다 (V)"),
                ("directSelection", "▹", "직접 선택 (A)", "패스의 앵커 점이나 그룹 안 객체를 직접 고릅니다 (A)"),
                ("measure", "↔", "mm 재기", "드래그로 거리·가로·세로를 mm로 잽니다 (Shift: 수평·수직 직선)"),
                ("type", "T", "글자 쓰기 (T)", "글자를 선택해 고치거나 새로 입력합니다 (T)"),
                ("eyedropper", "◉", "색 확인 (I)", "객체를 클릭해 면·선 색상(CMYK/별색)을 확인합니다 (I)"),
                ("zoom", "⊕", "확대·축소 (Z)", "클릭으로 확대하고 Alt+클릭으로 축소합니다 (Z)"),
                ("hand", "✥", "화면 이동 (H)", "드래그해서 화면을 움직입니다 (H)"),
            ];

            for &(id, icon, label, tip) in tools {
                let is_on = cur == id;
                let fill = if is_on { active_bg } else { Color32::TRANSPARENT };
                let ink = if is_on { active_fg } else { fg };
                let btn = egui::Button::new(RichText::new(format!("{icon}  {label}")).color(ink).size(12.5))
                    .fill(fill)
                    .min_size(vec2(btn_w, 30.0));
                if ui.add(btn).on_hover_text(tip).clicked() {
                    if id != "measure" {
                        app.ui.quick_ruler_pts = (None, None);
                    }
                    let _ = app.run("tool.select", json!({ "tool": id }));
                }
            }

            ui.separator();

            let fit_btn = egui::Button::new(RichText::new("□  화면에 맞추기").color(fg).size(12.5)).min_size(vec2(btn_w, 29.0));
            if ui.add(fit_btn).on_hover_text("화면에 맞추기 (Ctrl+0)").clicked() {
                let _ = app.run("view.fitArtboard", json!({}));
            }

            let (can_undo, can_redo) = app
                .session
                .active()
                .map_or((false, false), |d| (!d.history.undo.is_empty(), !d.history.redo.is_empty()));
            ui.horizontal(|ui| {
                // 한국어판: ↶·↷ 기호는 Pretendard에 없어 네모로 보였다. 편집 메뉴와 같은 앱 아이콘을 쓴다.
                if Button::new("취소").icon(IconId::new("undo-2")).enabled(can_undo).tooltip("실행 취소 (Ctrl+Z)").show(ui).clicked() {
                    let _ = app.run("edit.undo", json!({}));
                }
                if Button::new("다시").icon(IconId::new("redo-2")).enabled(can_redo).tooltip("다시 실행 (Ctrl+Shift+Z)").show(ui).clicked() {
                    let _ = app.run("edit.redo", json!({}));
                }
            });

            ui.separator();
            let ruler_on = app.ui.view.rulers;
            if ui.add(egui::Button::new(RichText::new(if ruler_on { "눈금자: 켜짐" } else { "눈금자: 꺼짐" }).color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() {
                let _ = app.run("view.rulers", json!({}));
            }

            // 대지마다 한 줄: 누르면 그 대지가 화면에 꽉 차게 이동하고 검수 패널을 연다.
            let boards: Vec<craft_geom::Rect> = app.session.active().map_or_else(Vec::new, |d| d.doc.artboards.iter().map(|a| a.rect).collect());
            if boards.is_empty() {
                ui.add_enabled(false, egui::Button::new(RichText::new("라벨 크기 (mm)").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0)));
            }
            for (idx, r) in boards.iter().enumerate() {
                let label = if boards.len() == 1 {
                    format!("라벨: {:.1}×{:.1} mm", pt_to_mm(r.width()), pt_to_mm(r.height()))
                } else {
                    format!("대지 {}: {:.1}×{:.1} mm", idx + 1, pt_to_mm(r.width()), pt_to_mm(r.height()))
                };
                if ui
                    .add(egui::Button::new(RichText::new(label).color(fg).size(12.0)).min_size(vec2(btn_w, 28.0)))
                    .on_hover_text("누르면 이 대지로 이동하고 검수 패널을 엽니다")
                    .clicked()
                {
                    if !app.ui.view.rulers {
                        let _ = app.run("view.rulers", json!({}));
                    }
                    crate::panels::inspector::fit_rect_on_canvas(app, *r);
                    if !crate::panel_docking::visible(app, crate::panels::inspector::ID) {
                        let _ = app.run("inspector.toggle", json!({}));
                    }
                }
            }
            if ui.add(egui::Button::new(RichText::new("AI 사본 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).on_hover_text("원본 덮어쓰기 방지를 위해 다른 이름으로 AI 저장").clicked() {
                let _ = app.run("file.saveAs", json!({ "format": "ai" }));
            }
            if ui.add(egui::Button::new(RichText::new("PDF 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() {
                let _ = app.run("file.export.pdf", json!({}));
            }
            if ui.add(egui::Button::new(RichText::new("다른 이름으로 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() {
                let _ = app.run("file.saveAs", json!({}));
            }

            ui.separator();
            if Button::new("전체 도구").icon(IconId::new("layout-grid")).tooltip("전체 도구 모음으로 전환합니다").show(ui).clicked() {
                app.ui.quick_tools_mode = false;
                crate::toolbar::set_shown(app, true);
            }
        });
    });
}

/// mm 재기 도구(`measure`)가 켜져 있을 때 두 점 거리와 가로·세로(mm)를 화면에 크게 그려 준다.
/// Shift 키를 누른 채 드래그하면 완벽한 수평(0°) 또는 수직(90°) 직선으로 고정된다.
fn snap_doc_point(app: &VectorcraftApp, cv: &craft::behavior::CanvasView, screen_pos: Pos2, fallback: Point) -> (Point, bool) {
    let Some(st) = app.session.active() else { return (fallback, false); };
    let mut best_dist = 11.0_f32;
    let mut best_pt = fallback;
    let mut snapped = false;
    let mut check_rect = |r: craft_geom::Rect| {
        let cx = (r.x0 + r.x1) * 0.5;
        let cy = (r.y0 + r.y1) * 0.5;
        let pts = [
            Point::new(r.x0, r.y0), Point::new(r.x1, r.y0),
            Point::new(r.x0, r.y1), Point::new(r.x1, r.y1),
            Point::new(cx, r.y0),   Point::new(cx, r.y1),
            Point::new(r.x0, cy),   Point::new(r.x1, cy),
        ];
        for p in pts {
            let sp = cv.to_screen(p);
            let d = sp.distance(screen_pos);
            if d < best_dist {
                best_dist = d;
                best_pt = p;
                snapped = true;
            }
        }
    };
    for a in &st.doc.artboards {
        check_rect(a.rect);
    }
    let mut count = 0usize;
    for layer in &st.doc.layers {
        layer.walk(&mut |n: &vectorcraft_doc::Node| {
            if count > 4000 { return; }
            count += 1;
            if let Some(b) = n.visual_bounds() {
                check_rect(b);
            }
        });
    }
    (best_pt, snapped)
}

pub fn draw_mm_ruler_overlay(app: &mut VectorcraftApp, ui: &mut Ui, canvas_rect: Rect) {
    if app.session.tool_id() != "measure" {
        return;
    }
    let Some(cv) = app.canvas_view() else { return };

    let (pressed, down, hover_pos, esc, shift) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.hover_pos(),
            i.key_pressed(egui::Key::Escape),
            i.modifiers.shift,
        )
    });
    if esc {
        app.ui.quick_ruler_pts = (None, None);
    }
    let mut snapped_screen: Option<Pos2> = None;
    if let Some(pos) = hover_pos.filter(|p| canvas_rect.contains(*p)) {
        let raw_pt = cv.to_doc(pos);
        let (mut doc_pt, is_snapped) = snap_doc_point(app, &cv, pos, raw_pt);
        if is_snapped {
            snapped_screen = Some(cv.to_screen(doc_pt));
        }
        if pressed {
            app.ui.quick_ruler_pts = (Some(doc_pt), Some(doc_pt));
        } else if down && let Some(start) = app.ui.quick_ruler_pts.0 {
            if shift {
                if (doc_pt.x - start.x).abs() >= (doc_pt.y - start.y).abs() {
                    doc_pt.y = start.y;
                } else {
                    doc_pt.x = start.x;
                }
            }
            app.ui.quick_ruler_pts.1 = Some(doc_pt);
        }
    }

    let painter = ui.painter();
    if let Some(sp) = snapped_screen { painter.circle_stroke(sp, 6.0, Stroke::new(2.0, Color32::from_rgb(16, 185, 129))); }
    let badge_bg = Color32::from_rgba_unmultiplied(15, 23, 42, 235);
    let accent = Color32::from_rgb(239, 68, 68);

    if let (Some(a), Some(b)) = app.ui.quick_ruler_pts {
        let sa = cv.to_screen(a);
        let sb = cv.to_screen(b);
        painter.line_segment([sa, sb], Stroke::new(2.0, accent));
        let box_rect = Rect::from_two_pos(sa, sb);
        painter.rect_stroke(
            box_rect,
            0.0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(239, 68, 68, 150)),
            egui::StrokeKind::Middle,
        );
        painter.circle_filled(sa, 4.5, accent);
        painter.circle_filled(sb, 4.5, accent);

        let dx_mm = pt_to_mm((b.x - a.x).abs());
        let dy_mm = pt_to_mm((b.y - a.y).abs());
        let dist_mm = (dx_mm * dx_mm + dy_mm * dy_mm).sqrt();

        let text = format!("거리: {dist_mm:.2} mm   |   가로: {dx_mm:.2} mm   ·   세로: {dy_mm:.2} mm");
        let anchor = Pos2::new(canvas_rect.center().x, (canvas_rect.top() + 28.0).min(canvas_rect.bottom() - 20.0));
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(15.5), Color32::WHITE);
        let pill = Rect::from_center_size(anchor, galley.size() + vec2(24.0, 14.0));
        painter.rect_filled(pill, 6.0, badge_bg);
        painter.rect_stroke(pill, 6.0, Stroke::new(1.5, accent), egui::StrokeKind::Outside);
        painter.galley(pill.min + vec2(12.0, 7.0), galley, Color32::WHITE);
    } else {
        let hint = "mm 재기: 시작점을 누른 채 드래그 (Shift: 수평·수직 직선 고정 / Esc: 초기화)";
        let anchor = Pos2::new(canvas_rect.center().x, (canvas_rect.top() + 26.0).min(canvas_rect.bottom() - 20.0));
        let galley = painter.layout_no_wrap(hint.into(), egui::FontId::proportional(13.5), Color32::WHITE);
        let pill = Rect::from_center_size(anchor, galley.size() + vec2(20.0, 12.0));
        painter.rect_filled(pill, 6.0, badge_bg);
        painter.galley(pill.min + vec2(10.0, 6.0), galley, Color32::WHITE);
    }
}