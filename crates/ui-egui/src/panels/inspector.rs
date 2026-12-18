//! 라벨 검수 패널 (창 › 라벨 검수): 선택한 글자의 글꼴·크기·높이, 기준보다 작은 글자 빨간 표시,
//! 두 시안 비교, 바코드 읽기, 그리고 글자 수정(`inspector/edit.rs`).
//!
//! 판단과 한국어 문구는 `vectorcraft-inspector` 크레이트에 있고, 여기서는 문서에서 값을 읽어 와
//! 화면에 그리고 엔진 명령(`select.set`, `document.serialize`, `text.editRange`, `document.export`)을 부른다.

use egui::{Color32, RichText, Ui};
use serde_json::{Value, json};
use vectorcraft_doc::{ColorMode, Document, Node, NodeKind};
use vectorcraft_engine::DocState;
use vectorcraft_inspector::compare::{BarcodeCheckResult, CharDiffKind, compare_label_text_with_spec, decode_barcode_from_render, diff_rendered_revisions};
use vectorcraft_inspector::i18n_ko::KoStrings;
use vectorcraft_inspector::tools::{TextInspectionStatus, find_small_text_nodes, inspect_node};
use vectorcraft_inspector::{DocColorMode, DocumentSnapshot, InspectableKind, InspectableNode, pt_to_mm};

use crate::VectorcraftApp;

mod edit;

pub const ID: &str = "inspector";

/// 경고·작은 글자에 쓰는 빨강.
const RED: Color32 = Color32::from_rgb(214, 40, 40);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Selection,
    SmallText,
    Compare,
    Barcode,
    Edit,
}

/// 패널이 앱이 도는 동안 기억하는 것.
#[derive(Clone, Debug, Default)]
pub struct View {
    tab: Tab,
    /// 비교할 다른 시안(열린 문서의 uid).
    compare_with: Option<u64>,
    compare: Option<Result<Vec<String>, String>>,
    barcode: Option<Result<BarcodeCheckResult, String>>,
    edit: edit::State,
}

/// 열린 문서에서 검수에 필요한 값만 읽어 온다. 글자는 모두, 글자가 아닌 것은 선택한 것만 담는다.
pub(crate) fn snapshot(st: &DocState) -> DocumentSnapshot {
    let doc: &Document = &st.doc;
    let mut snap = DocumentSnapshot {
        source_path: st.path.as_ref().map(std::path::PathBuf::from),
        color_mode: Some(match doc.color_mode {
            ColorMode::Cmyk => DocColorMode::Cmyk,
            ColorMode::Rgb => DocColorMode::Rgb,
        }),
        ..Default::default()
    };
    // 문서 크기는 모든 대지를 합친 영역.
    if let Some(first) = doc.artboards.first() {
        let mut r = first.rect;
        for a in &doc.artboards {
            r.x0 = r.x0.min(a.rect.x0);
            r.y0 = r.y0.min(a.rect.y0);
            r.x1 = r.x1.max(a.rect.x1);
            r.y1 = r.y1.max(a.rect.y1);
        }
        snap.width_mm = pt_to_mm(r.width());
        snap.height_mm = pt_to_mm(r.height());
    }
    snap.missing_fonts = missing_font_names(doc);
    let selected: std::collections::HashSet<u64> = selected_node_ids(doc, st);
    for layer in &doc.layers {
        let layer_name = layer.name.clone().unwrap_or_else(|| "(이름 없는 레이어)".into());
        snap.layer_names.push(layer_name.clone());
        layer.walk(&mut |n: &Node| {
            let bounds = n.visual_bounds();
            let artboard_index = bounds
                .and_then(|b| doc.artboards.iter().position(|a| a.rect.x0 <= (b.x0 + b.x1) / 2.0 && (b.x0 + b.x1) / 2.0 <= a.rect.x1 && a.rect.y0 <= (b.y0 + b.y1) / 2.0 && (b.y0 + b.y1) / 2.0 <= a.rect.y1))
                .unwrap_or(0);
            let bounds_pt = bounds.map_or([0.0; 4], |b| [b.x0, b.y0, b.x1, b.y1]);
            let kind = match &n.kind {
                NodeKind::Text(t) => Some(live_text(t)),
                NodeKind::Path { .. } | NodeKind::Compound { .. } if selected.contains(&n.id.0) => Some(InspectableKind::OutlinedOrVectorPath),
                NodeKind::Image(_) if selected.contains(&n.id.0) => Some(InspectableKind::RasterImage),
                _ => None,
            };
            if let Some(kind) = kind {
                snap.nodes.push(InspectableNode { node_id: n.id.0, artboard_index, layer_name: layer_name.clone(), bounds_pt, kind });
            }
        });
    }
    snap
}

fn live_text(t: &vectorcraft_doc::TextObject) -> InspectableKind {
    let db = vectorcraft_text::FontDb::global();
    let mut families: Vec<String> = Vec::new();
    let mut size = f64::MAX;
    let mut installed = true;
    for run in t.runs.iter().filter(|r| !r.text.trim().is_empty()) {
        let style = t.effective_char_style(&run.style).unwrap_or_else(|| run.style.clone());
        size = size.min(style.size);
        let name = format!("{} {}", run.style.font_family, run.style.font_style);
        if !families.contains(&name) {
            families.push(name);
        }
        installed &= db.resolve(&run.style.font_family, &run.style.font_style).is_some_and(|(_, m)| m == vectorcraft_text::FontMatch::Exact);
    }
    if size == f64::MAX {
        size = t.first_style().size;
    }
    // 글자 높이: 한 줄이면 실제로 그려진 높이, 여러 줄이면 크기로 어림한 대문자 높이.
    let content = t.plain_text();
    let glyph_height_pt = match t.ink() {
        Some(Some(ink)) if !content.contains('\n') => t.xf.transform_rect_bbox(ink).height(),
        _ => size * 0.72,
    };
    InspectableKind::LiveText { content, font_family: families.join(", "), font_size_pt: size, glyph_height_pt, font_installed: installed }
}

fn selected_node_ids(doc: &Document, st: &DocState) -> std::collections::HashSet<u64> {
    let mut out = std::collections::HashSet::new();
    for id in &st.selection.objects {
        if let Some(n) = doc.node(*id) {
            n.walk(&mut |c: &Node| {
                out.insert(c.id.0);
            });
        }
    }
    out
}

fn missing_font_names(doc: &Document) -> Vec<String> {
    vectorcraft_engine::cmd::fontfiles::missing_fonts(doc).into_iter().map(|m| format!("{} {}", m.family, m.style)).collect()
}

/// 선택한 객체 가운데 `snap.nodes`에 있는 것들.
fn selected_nodes<'a>(snap: &'a DocumentSnapshot, st: &DocState) -> Vec<&'a InspectableNode> {
    let ids = selected_node_ids(&st.doc, st);
    snap.nodes.iter().filter(|n| ids.contains(&n.node_id)).collect()
}

pub fn show(app: &mut VectorcraftApp, ui: &mut Ui) {
    let Some(st) = app.session.active() else {
        ui.label("열린 문서가 없습니다.");
        return;
    };
    let uid = st.uid;
    let snap = snapshot(st);
    let min_pt = app.session.prefs.inspector_min_pt;
    let mut action: Option<Action> = None;

    ui.label(RichText::new(KoStrings::MODE_READONLY_BADGE).weak());
    let mode = match snap.color_mode {
        Some(DocColorMode::Cmyk) => KoStrings::COLOR_CMYK,
        Some(DocColorMode::Rgb) => KoStrings::COLOR_RGB,
        None => "",
    };
    ui.label(format!("{mode}   문서 크기: {:.1} × {:.1} mm", snap.width_mm, snap.height_mm));
    if !snap.missing_fonts.is_empty() {
        ui.colored_label(RED, KoStrings::MISSING_FONTS_TITLE);
        ui.label(RichText::new(snap.missing_fonts.join(", ")).color(RED));
        ui.label(RichText::new(KoStrings::MISSING_FONTS_DESC).weak());
    }
    ui.separator();

    let mut tab = app.ui.inspector.tab;
    ui.horizontal_wrapped(|ui| {
        for (t, label) in [(Tab::Selection, "선택 정보"), (Tab::SmallText, "작은 글자"), (Tab::Compare, "두 시안 비교"), (Tab::Barcode, "바코드"), (Tab::Edit, "글자 수정")] {
            ui.selectable_value(&mut tab, t, label);
        }
    });
    app.ui.inspector.tab = tab;
    ui.separator();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match tab {
        Tab::Selection => selection_tab(app, ui, &snap, min_pt),
        Tab::SmallText => action = small_text_tab(ui, &snap, min_pt),
        Tab::Compare => compare_tab(app, ui, &snap, uid),
        Tab::Barcode => barcode_tab(app, ui),
        Tab::Edit => edit::show(app, ui, &snap),
    });

    match action {
        Some(Action::Select(id)) => {
            if let Err(e) = app.run("select.set", json!({ "ids": [id] })) {
                app.status(e);
            }
        }
        Some(Action::SetMin(v)) => {
            if let Err(e) = app.run("prefs.set", json!({ "key": "inspectorMinPt", "value": v })) {
                app.status(e);
            }
        }
        None => {}
    }
}

enum Action {
    Select(u64),
    SetMin(f64),
}

fn selection_tab(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot, min_pt: f64) {
    let Some(st) = app.session.active() else { return };
    let nodes = selected_nodes(snap, st);
    if nodes.is_empty() {
        ui.label("캔버스에서 글자나 객체를 선택하세요.");
        return;
    }
    for node in nodes {
        let info = inspect_node(node);
        ui.group(|ui| match info.text_status {
            TextInspectionStatus::Live { font_family, size_pt, glyph_height_mm } => {
                if let InspectableKind::LiveText { content, font_installed, .. } = &node.kind {
                    ui.label(RichText::new(content.replace('\n', " / ")).strong());
                    if !font_installed {
                        ui.colored_label(RED, "이 PC에 없는 글꼴입니다");
                    }
                }
                ui.label(format!("글꼴: {font_family}"));
                let size = format!("글자 크기: {size_pt:.2} pt");
                if size_pt < min_pt {
                    ui.label(RichText::new(format!("{size}  ▼ 기준 {min_pt:.1} pt보다 작음")).color(RED).strong());
                } else {
                    ui.label(size);
                }
                ui.label(format!("글자 높이: {glyph_height_mm:.2} mm"));
                ui.label(format!("객체 크기: {:.2} × {:.2} mm", info.width_mm, info.height_mm));
            }
            TextInspectionStatus::OutlinedLabel(msg) => {
                ui.label(msg);
                ui.label(format!("객체 크기: {:.2} × {:.2} mm", info.width_mm, info.height_mm));
            }
            TextInspectionStatus::NonText => {
                ui.label("이미지(글자 아님)");
                ui.label(format!("객체 크기: {:.2} × {:.2} mm", info.width_mm, info.height_mm));
            }
        });
    }
}

fn small_text_tab(ui: &mut Ui, snap: &DocumentSnapshot, min_pt: f64) -> Option<Action> {
    let mut action = None;
    let mut v = min_pt;
    ui.horizontal(|ui| {
        ui.label(KoStrings::SMALL_TEXT_LIMIT_LABEL);
        if ui.add(egui::DragValue::new(&mut v).range(1.0..=200.0).speed(0.1).suffix(" pt")).changed() {
            action = Some(Action::SetMin(v));
        }
    });
    ui.label(RichText::new("이 값은 설정(환경설정)에도 저장됩니다.").weak());
    let small = find_small_text_nodes(snap, min_pt);
    if small.is_empty() {
        ui.label("기준보다 작은 글자가 없습니다.");
    } else {
        ui.colored_label(RED, format!("기준보다 작은 글자 {}곳", small.len()));
    }
    for n in small {
        if let InspectableKind::LiveText { content, font_size_pt, .. } = &n.kind {
            let label = format!("{font_size_pt:.2} pt  {}", content.replace('\n', " / "));
            if ui.button(RichText::new(label).color(RED)).on_hover_text("누르면 이 글자를 선택합니다").clicked() {
                action = Some(Action::Select(n.node_id));
            }
        }
    }
    action
}

fn compare_tab(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot, uid: u64) {
    ui.label(KoStrings::TAB_COMPARE_REV);
    ui.label(RichText::new("지금 보는 문서(기준)와, 다른 열린 문서 한 개를 견줍니다. 비교할 문서는 저장된 파일이어야 합니다.").weak());
    let others: Vec<(u64, String)> = app.session.documents().iter().filter(|d| d.uid != uid).map(|d| (d.uid, doc_label(d))).collect();
    if others.is_empty() {
        ui.label("비교할 다른 문서를 먼저 여세요.");
        return;
    }
    let mut chosen = app.ui.inspector.compare_with.filter(|u| others.iter().any(|o| o.0 == *u)).unwrap_or(others[0].0);
    ui.horizontal(|ui| {
        use craft::behavior::Mixed;
        use craft::ui::contract::{Bind, Entry, Show as _};
        use craft::ui::pickers::Select;

        ui.label("비교할 시안");
        let entries: Vec<Entry<u64>> = others.iter().map(|(u, label)| Entry::new(*u, label.clone())).collect();
        if let Some(picked) = Select::new("비교할 시안", Bind::given(Mixed::Same(chosen)), &entries).show(ui).events.committed().copied() {
            chosen = picked;
        }
    });
    app.ui.inspector.compare_with = Some(chosen);
    if ui.button("비교하기").clicked() {
        let result = run_compare(app, snap, chosen);
        app.ui.inspector.compare = Some(result);
    }
    match &app.ui.inspector.compare {
        Some(Ok(lines)) => {
            for l in lines {
                ui.label(l);
            }
        }
        Some(Err(e)) => {
            ui.colored_label(RED, e);
        }
        None => {}
    }
}

fn doc_label(d: &DocState) -> String {
    d.path.as_deref().and_then(|p| std::path::Path::new(p).file_name()).map_or_else(|| d.doc.title.clone(), |n| n.to_string_lossy().into_owned())
}

/// 파일을 새 작업 공간에서 열어 PNG로 그린 그림과 글자 목록을 가져온다.
fn open_scratch(path: &str) -> Result<vectorcraft_engine::Session, String> {
    let mut s = vectorcraft_engine::Session::new();
    s.execute("document.open", &json!({ "path": path })).map_err(|e| format!("{}\n{e}", KoStrings::ERR_OPEN_FAILED))?;
    Ok(s)
}

fn render_png(s: &mut vectorcraft_engine::Session, extra: Value) -> Result<image::RgbaImage, String> {
    let mut p = json!({ "format": "png", "scale": 1.0 });
    if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    let r = s.execute("document.serialize", &p).map_err(|e| e.to_string())?;
    let bytes = vectorcraft_format::base64_decode(r["dataBase64"].as_str().unwrap_or_default()).ok_or("그림을 읽지 못했습니다.")?;
    Ok(image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8())
}

fn run_compare(app: &mut VectorcraftApp, snap: &DocumentSnapshot, other_uid: u64) -> Result<Vec<String>, String> {
    let other = app.session.documents().iter().find(|d| d.uid == other_uid).ok_or("비교할 문서를 찾을 수 없습니다.")?;
    let other_path = other.path.clone().ok_or("비교할 문서가 저장되어 있지 않습니다. 먼저 저장하세요.")?;
    let other_snap = snapshot(other);
    let mut b = open_scratch(&other_path)?;
    let img_b = render_png(&mut b, json!({}))?;
    let img_a = render_png(&mut app.session, json!({}))?;
    let regions = diff_rendered_revisions(&img_a, &img_b, 32);
    let mut lines = Vec::new();
    if (img_a.width(), img_a.height()) != (img_b.width(), img_b.height()) {
        lines.push(format!("그림 크기가 다릅니다 ({}×{} px ↔ {}×{} px)", img_a.width(), img_a.height(), img_b.width(), img_b.height()));
    }
    if regions.is_empty() {
        lines.push("그려진 모양은 같습니다.".into());
    } else {
        lines.push(format!("달라진 영역 {}곳 (1px = 1pt 기준)", regions.len()));
        for r in regions.iter().take(30) {
            lines.push(format!(
                "  {}번: 왼쪽 {:.1} mm, 위 {:.1} mm, {:.1}×{:.1} mm",
                r.index,
                pt_to_mm(f64::from(r.x_px)),
                pt_to_mm(f64::from(r.y_px)),
                pt_to_mm(f64::from(r.width_px)),
                pt_to_mm(f64::from(r.height_px))
            ));
        }
        if regions.len() > 30 {
            lines.push(format!("  … 외 {}곳", regions.len() - 30));
        }
    }
    // 글자 대조: 기준 문서의 글자를 다른 시안의 글자와 견준다.
    let spec: String = other_snap
        .nodes
        .iter()
        .filter_map(|n| if let InspectableKind::LiveText { content, .. } = &n.kind { Some(content.as_str()) } else { None })
        .collect::<Vec<_>>()
        .join("\n");
    lines.push(String::new());
    lines.push(KoStrings::TAB_TEXT_DIFF.to_string());
    let report = compare_label_text_with_spec(snap, &spec);
    if report.has_outlined_paths {
        lines.push(KoStrings::TEXT_DIFF_OUTLINE_WARN.to_string());
    }
    if report.extracted_text_empty {
        lines.push("기준 문서에 살아 있는 글자가 없어 문구를 대조하지 못했습니다.".into());
    } else if report.diffs.is_empty() {
        lines.push("문구가 같습니다.".into());
    } else {
        for d in report.diffs.iter().take(60) {
            lines.push(match d {
                CharDiffKind::MissingInLabel(s) => format!("  다른 시안에만 있음: {s:?}"),
                CharDiffKind::ExtraInLabel(s) => format!("  이 문서에만 있음: {s:?}"),
                CharDiffKind::WhitespaceMismatch { expected, actual } => format!("  공백 차이: {expected:?} ↔ {actual:?}"),
            });
        }
    }
    Ok(lines)
}

fn barcode_tab(app: &mut VectorcraftApp, ui: &mut Ui) {
    ui.label(KoStrings::TAB_BARCODE);
    ui.label(RichText::new("바코드를 선택하고 누르세요. 선택한 것이 없으면 첫 대지 전체에서 찾습니다.").weak());
    if ui.button("바코드 읽기").clicked() {
        let r = read_barcode(app);
        app.ui.inspector.barcode = Some(r);
    }
    match &app.ui.inspector.barcode {
        Some(Ok(b)) => {
            ui.label(RichText::new(format!("읽은 값: {}", b.text)).strong());
            ui.label(format!("종류: {}", b.format_name));
            ui.label(format!("읽힌 크기: {:.1} × {:.1} mm", b.width_mm, b.height_mm));
        }
        Some(Err(e)) => {
            ui.colored_label(RED, e);
        }
        None => {}
    }
}

fn read_barcode(app: &mut VectorcraftApp) -> Result<BarcodeCheckResult, String> {
    const SCALE: f64 = 4.0;
    let st = app.session.active().ok_or("열린 문서가 없습니다.")?;
    let rect = st
        .selection
        .objects
        .iter()
        .filter_map(|id| st.doc.node(*id).and_then(Node::visual_bounds))
        .map(|b| (b.x0, b.y0, b.x1, b.y1))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        .or_else(|| st.doc.artboards.first().map(|a| (a.rect.x0, a.rect.y0, a.rect.x1, a.rect.y1)))
        .ok_or("대지가 없습니다.")?;
    // 바코드 둘레에 흰 여백을 조금 둔다.
    let pad = 6.0;
    let area = json!([rect.0 - pad, rect.1 - pad, rect.2 - rect.0 + 2.0 * pad, rect.3 - rect.1 + 2.0 * pad]);
    let img = render_png(&mut app.session, json!({ "scale": SCALE, "rect": area, "background": "white" }))?;
    decode_barcode_from_render(&image::DynamicImage::ImageRgba8(img), 72.0 * SCALE).ok_or_else(|| KoStrings::BARCODE_FAIL.to_string())
}
