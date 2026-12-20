//! 왼쪽 "자주 쓰는 도구 줄" (기본값) 및 "전체 도구" 전환, 그리고 캔버스 위 mm 재기 큰 표시줄.

use egui::{Color32, Pos2, Rect, RichText, Stroke, Ui, UiBuilder, vec2};
use serde_json::json;
use vectorcraft_inspector::pt_to_mm;

use crate::VectorcraftApp;

pub const PANEL_WIDTH: f32 = 154.0;

/// 주어진 `strip_rect` 안에 왼쪽 자주 쓰는 도구 줄을 그린다.
pub fn show_strip_in(app: &mut VectorcraftApp, ui: &mut Ui, strip_rect: Rect) {
    let pc = ui.visuals().panel_fill; let dark = (0.2126 * pc.r() as f32 + 0.7152 * pc.g() as f32 + 0.0722 * pc.b() as f32) < 128.0 || ui.visuals().dark_mode;
    let bg = if dark { Color32::from_rgb(34, 37, 44) } else { Color32::from_rgb(244, 246, 250) };
    let border = if dark { Color32::from_rgb(62, 68, 80) } else { Color32::from_rgb(206, 212, 222) };
    let fg = if dark { Color32::from_rgb(242, 245, 250) } else { Color32::from_rgb(20, 24, 31) };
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
                ("selection", "↖", "선택·이동 (V)", "객체를 클릭해 선택하거나 이동합니다 (V)"),
                ("directSelection", "⬈", "직접 선택 (A)", "패스의 앵커 점이나 그룹 안 객체를 직접 고릅니다 (A)"),
                ("measure", "📏", "mm 재기", "캔버스 두 점을 찍어 거리와 가로·세로를 mm로 크게 잽니다"),
                ("type", "T", "글자 쓰기 (T)", "글자를 선택해 고치거나 새로 입력합니다 (T)"),
                ("eyedropper", "💧", "색 확인 (I)", "클릭한 곳의 칠·선 색상(CMYK)을 확인합니다 (I)"),
                ("zoom", "🔍", "확대·축소 (Z)", "클릭해 확대하고 Alt+클릭으로 축소합니다 (Z)"),
                ("hand", "✋", "화면 이동 (H)", "드래그해서 화면을 움직입니다 (H)"),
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

            let fit_btn = egui::Button::new(RichText::new("⛶  화면에 맞추기").color(fg).size(12.5)).min_size(vec2(btn_w, 29.0));
            if ui.add(fit_btn).on_hover_text("화면에 맞추기 (Ctrl+0)").clicked() {
                let _ = app.run("view.fitArtboard", json!({}));
            }

            let (can_undo, can_redo) = app
                .session
                .active()
                .map_or((false, false), |d| (!d.history.undo.is_empty(), !d.history.redo.is_empty()));
            ui.horizontal(|ui| {
                let half = ((btn_w - 6.0) * 0.5).max(40.0);
                if ui
                    .add_enabled(can_undo, egui::Button::new(RichText::new("↶ 취소").size(12.0)).min_size(vec2(half, 28.0)))
                    .on_hover_text("실행 취소 (Ctrl+Z)")
                    .clicked()
                {
                    let _ = app.run("edit.undo", json!({}));
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new(RichText::new("↷ 다시").size(12.0)).min_size(vec2(half, 28.0)))
                    .on_hover_text("다시 실행 (Ctrl+Shift+Z)")
                    .clicked()
                {
                    let _ = app.run("edit.redo", json!({}));
                }
            });

            ui.separator();
                ui.separator();
                let ruler_on = app.ui.view.rulers;
                if ui.add(egui::Button::new(RichText::new(if ruler_on { "눈금자: 켜짐" } else { "눈금자: 꺼짐" }).color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() { let _ = app.run("view.rulers", json!({})); }
                let (w_mm, h_mm) = app.session.active().map_or((0.0, 0.0), |d| {
                    let st = crate::panels::inspector::snapshot(d);
                    (st.width_mm, st.height_mm)
                });
                let label_mm = if w_mm > 0.0 && h_mm > 0.0 {
                    format!("라벨: {w_mm:.1}×{h_mm:.1} mm")
                } else {
                    "라벨 크기 (mm)".to_string()
                };
                if ui.add(egui::Button::new(RichText::new(label_mm).color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() {
                    if !app.ui.view.rulers { let _ = app.run("view.rulers", json!({})); }
                    let _ = app.run("view.fitArtboard", json!({}));
                    if !crate::panel_docking::visible(app, crate::panels::inspector::ID) {
                        let _ = app.run("inspector.toggle", json!({}));
                    }
                }
                if ui.add(egui::Button::new(RichText::new("AI 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() { let _ = app.run("file.saveAs", json!({ "format": "ai" })); }
                if ui.add(egui::Button::new(RichText::new("PDF 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() { let _ = app.run("file.export.pdf", json!({})); }
                if ui.add(egui::Button::new(RichText::new("다른 이름으로 저장").color(fg).size(12.0)).min_size(vec2(btn_w, 28.0))).clicked() { let _ = app.run("file.saveAs", json!({})); }


            let all_btn = egui::Button::new(RichText::new("🧰  전체 도구").color(fg).size(12.5)).min_size(vec2(btn_w, 30.0));
            if ui.add(all_btn).on_hover_text("전체 도구 모음으로 전환합니다").clicked() {
                app.ui.quick_tools_mode = false;
                crate::toolbar::set_shown(app, true);
            }
        });
    });
}

/// mm 재기 도구(`measure`)가 켜져 있을 때 두 점 거리와 가로·세로(mm)를 화면에 크게 그려 준다.
pub fn draw_mm_ruler_overlay(app: &mut VectorcraftApp, ui: &mut Ui, canvas_rect: Rect) {
    if app.session.tool_id() != "measure" {
        return;
    }
    let Some(cv) = app.canvas_view() else { return };

    let (pressed, down, hover_pos, esc) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.hover_pos(),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc {
        app.ui.quick_ruler_pts = (None, None);
    }
    if let Some(pos) = hover_pos.filter(|p| canvas_rect.contains(*p)) {
        let doc_pt = cv.to_doc(pos);
        if pressed {
            app.ui.quick_ruler_pts = (Some(doc_pt), Some(doc_pt));
        } else if down && app.ui.quick_ruler_pts.0.is_some() {
            app.ui.quick_ruler_pts.1 = Some(doc_pt);
        }
    }

    let painter = ui.painter();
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
        let hint = "mm 재기: 캔버스에서 시작점을 누른 채 끝점까지 드래그하세요 (Esc 초기화)";
        let anchor = Pos2::new(canvas_rect.center().x, (canvas_rect.top() + 26.0).min(canvas_rect.bottom() - 20.0));
        let galley = painter.layout_no_wrap(hint.into(), egui::FontId::proportional(13.5), Color32::WHITE);
        let pill = Rect::from_center_size(anchor, galley.size() + vec2(20.0, 12.0));
        painter.rect_filled(pill, 6.0, badge_bg);
        painter.galley(pill.min + vec2(10.0, 6.0), galley, Color32::WHITE);
    }
}