//! 라벨 검수 보조 패널 (검수 › 라벨 검수 열기/닫기, 또는 오른쪽 위 "라벨 검수" 버튼):
//! - 선택한 것 정보 / 기준보다 작은 글자 찾기(처음 값 6pt) / 두 파일 차이 찾기 / 바코드 숫자 읽기 / 글자 고치기
//! - 모든 안내 문구는 배경 대비 4.5:1 이상의 고대비 색상으로 그리고, 부연 설명은 ⓘ 아이콘 호버 툴팁에 담는다.

use craft::behavior::Mixed;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, Sizing};
use craft::ui::pickers::Select;
use craft::ui::style::TypeRole;
use craft::ui::text::{NumberField, TextField};
use craft_geom::{Point, Rect};
use egui::{Color32, RichText, Ui};
use serde_json::json;
use vectorcraft_doc::{ColorMode, Document, Node, NodeId, NodeKind};
use vectorcraft_engine::DocState;
use vectorcraft_inspector::compare::{BarcodeCheckResult, decode_barcode_from_render, diff_rendered_revisions};
use vectorcraft_inspector::i18n_ko::KoStrings;
use vectorcraft_inspector::tools::{TextInspectionStatus, find_small_text_nodes, inspect_node};
use vectorcraft_inspector::{DocColorMode, DocumentSnapshot, InspectableKind, InspectableNode, estimated_outlined_pt, pt_to_mm};
use vectorcraft_render::encode::{RasterExportOptions, RasterFormat};

use crate::VectorcraftApp;

mod edit;
mod outline;
mod reading;

pub const ID: &str = "inspector";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Selection,
    SmallText,
    Compare,
    Barcode,
    Edit,
}

/// 두 파일 차이 찾기 결과: 바뀐 글자 행
#[derive(Clone, Debug)]
pub struct TextDiffRow {
    pub before: String,
    pub after: String,
    pub node_id: Option<u64>,
    pub bounds_pt: Option<[f64; 4]>,
}

/// 두 파일 차이 찾기 결과: 위치·크기 바뀜(mm) 행
#[derive(Clone, Debug)]
pub struct GeomDiffRow {
    pub label: String,
    pub detail_mm: String,
    pub node_id: Option<u64>,
    pub bounds_pt: [f64; 4],
}

#[derive(Clone, Debug, Default)]
pub struct CompareReport {
    pub other_title: String,
    pub text_rows: Vec<TextDiffRow>,
    pub geom_rows: Vec<GeomDiffRow>,
    pub outline_note: bool,
}

#[derive(Clone, Debug)]
pub struct BarcodeReport {
    pub decoded: BarcodeCheckResult,
    /// 라벨 안 텍스트에서 찾은 바코드 후보 숫자(일치 여부 확인용)
    pub printed_digits: Option<String>,
    pub mismatch: bool,
}

/// 패널 세션 상태
#[derive(Clone, Debug, Default)]
pub struct View {
    tab: Tab,
    compare_with: Option<u64>,
    compare: Option<Result<CompareReport, String>>,
    barcode: Option<Result<BarcodeReport, String>>,
    pub include_outlined_estimate: bool,
    edit: edit::State,
}

/// 배경 대비 4.5:1 이상을 보장하는 기본 본문 색·보조 색·경고 빨강을 돌려준다.
pub(super) fn high_contrast_colors(ui: &Ui) -> (Color32, Color32, Color32) {
    let bg = ui.style().visuals.panel_fill;
    let luma = 0.2126 * (bg.r() as f32) + 0.7152 * (bg.g() as f32) + 0.0722 * (bg.b() as f32);
    if luma < 175.0 || ui.visuals().dark_mode {
        (Color32::from_rgb(246, 248, 252), Color32::from_rgb(214, 222, 235), Color32::from_rgb(255, 188, 130))
    } else {
        (Color32::from_rgb(18, 22, 29), Color32::from_rgb(52, 60, 72), Color32::from_rgb(166, 38, 38))
    }
}

/// 제목 옆에 ⓘ 아이콘을 붙여 마우스를 올렸을 때만 설명이 뜨게 한다.
pub(super) fn label_with_info(ui: &mut Ui, title: &str, tip: &str) {
    let (fg, sub, _) = high_contrast_colors(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).color(fg).strong().size(13.0));
        ui.label(RichText::new("ⓘ").color(sub).size(13.0)).on_hover_text(tip);
    });
}

/// 열린 문서에서 검수에 필요한 스냅샷 추출(살아 있는 글자는 전체, 도형·이미지는 선택된 것 포함).
pub(crate) fn snapshot(st: &DocState) -> DocumentSnapshot {
    snapshot_of_doc(&st.doc, st.path.as_deref(), Some(st))
}

/// 문서 전체 스냅샷(살아 있는 글자·미설치 글꼴)을 다시 만들지 가르는 열쇠: 문서 내용(Arc 주소)과 경로.
/// 선택이 바뀌어도 문서 전체를 다시 훑지 않도록 선택은 넣지 않는다.
type BaseKey = (u64, usize, Option<String>);

/// 선택 정보를 다시 만들지 가르는 열쇠: 문서 내용과 선택.
#[derive(Clone, PartialEq)]
struct SelKey {
    uid: u64,
    doc_ptr: usize,
    selections: u64,
    selected: Vec<NodeId>,
}

impl SelKey {
    fn of(st: &DocState) -> Self {
        Self { uid: st.uid, doc_ptr: std::sync::Arc::as_ptr(&st.doc) as usize, selections: st.selections, selected: st.selection.objects.clone() }
    }
}

/// 고른 개체에서 뽑은 것: 그 안의 모든 노드 번호와, 글자가 아닌 노드(윤곽선·도형·이미지) 목록.
pub(crate) struct SelectionInfo {
    pub ids: std::collections::HashSet<u64>,
    pub others: Vec<InspectableNode>,
    /// 너무 많아 목록에서 뺀 글자 아닌 노드 수.
    pub others_cut: usize,
}

/// 선택 목록에 담는 글자 아닌 노드의 최대 개수(라벨 전체를 골라도 렉이 없게).
const MAX_SELECTED_OTHERS: usize = 2000;

thread_local! {
    /// 검수 패널 렉 방지: 화면을 그릴 때마다(초당 수십 번) 다시 계산하지 않는다.
    static BASE_CACHE: std::cell::RefCell<Option<(BaseKey, std::rc::Rc<DocumentSnapshot>)>> = const { std::cell::RefCell::new(None) };
    static SNAP_CACHE: std::cell::RefCell<Option<(SelKey, std::rc::Rc<DocumentSnapshot>, std::rc::Rc<SelectionInfo>)>> = const { std::cell::RefCell::new(None) };
    /// 윤곽선 작은 글자 묶음도 문서·기준 pt가 바뀔 때만 다시 계산한다.
    static OUTLINED_CACHE: std::cell::RefCell<Option<((u64, usize, u64), std::rc::Rc<Vec<OutlinedCluster>>)>> = const { std::cell::RefCell::new(None) };
}

/// 마우스를 누르고 있는 동안(개체 끌기·끌어서 고르기)에는 이전 결과를 그대로 쓰고, 손을 뗀 뒤 한 번만 다시 계산한다.
fn pointer_held(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.any_down())
}

fn cached_base(st: &DocState, frozen: bool) -> std::rc::Rc<DocumentSnapshot> {
    let key: BaseKey = (st.uid, std::sync::Arc::as_ptr(&st.doc) as usize, st.path.clone());
    BASE_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, snap)) = c.as_ref()
            && (*k == key || (frozen && k.0 == key.0))
        {
            return std::rc::Rc::clone(snap);
        }
        let snap = std::rc::Rc::new(snapshot_impl(&st.doc, st.path.as_deref(), Paths::None));
        *c = Some((key, std::rc::Rc::clone(&snap)));
        snap
    })
}

fn selection_info(doc: &Document, st: &DocState) -> SelectionInfo {
    let ids = selected_node_ids(doc, st);
    let mut others = Vec::new();
    let mut others_cut = 0usize;
    for id in &st.selection.objects {
        let Some(top) = doc.node(*id) else { continue };
        top.walk(&mut |n: &Node| {
            let kind = match &n.kind {
                NodeKind::Path { .. } | NodeKind::Compound { .. } => InspectableKind::OutlinedOrVectorPath,
                NodeKind::Image(_) => InspectableKind::RasterImage,
                _ => return,
            };
            if others.len() >= MAX_SELECTED_OTHERS {
                others_cut += 1;
                return;
            }
            let bounds_pt = n.visual_bounds().map_or([0.0; 4], |b| [b.x0, b.y0, b.x1, b.y1]);
            others.push(InspectableNode { node_id: n.id.0, artboard_index: 0, layer_name: String::new(), bounds_pt, kind });
        });
    }
    SelectionInfo { ids, others, others_cut }
}

/// 검수 탭들이 쓰는 스냅샷: 문서 전체의 살아 있는 글자(문서가 바뀔 때만 다시 계산) + 고른 윤곽선·도형·이미지.
fn cached_snapshot(st: &DocState, frozen: bool) -> (std::rc::Rc<DocumentSnapshot>, std::rc::Rc<SelectionInfo>) {
    let key = SelKey::of(st);
    if let Some(hit) = SNAP_CACHE.with(|c| {
        c.borrow().as_ref().and_then(|(k, snap, sel)| {
            (*k == key || (frozen && k.uid == key.uid)).then(|| (std::rc::Rc::clone(snap), std::rc::Rc::clone(sel)))
        })
    }) {
        return hit;
    }
    let base = cached_base(st, frozen);
    let sel = std::rc::Rc::new(selection_info(&st.doc, st));
    let mut snap = (*base).clone();
    snap.nodes.extend(sel.others.iter().cloned());
    let snap = std::rc::Rc::new(snap);
    SNAP_CACHE.with(|c| *c.borrow_mut() = Some((key, std::rc::Rc::clone(&snap), std::rc::Rc::clone(&sel))));
    (snap, sel)
}

fn cached_outlined_small(st: &DocState, min_pt: f64, frozen: bool) -> std::rc::Rc<Vec<OutlinedCluster>> {
    let key = (st.uid, std::sync::Arc::as_ptr(&st.doc) as usize, min_pt.to_bits());
    OUTLINED_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, v)) = c.as_ref()
            && (*k == key || (frozen && k.0 == key.0 && k.2 == key.2))
        {
            return std::rc::Rc::clone(v);
        }
        let v = std::rc::Rc::new(collect_clustered_outlined_small(&st.doc, min_pt));
        *c = Some((key, std::rc::Rc::clone(&v)));
        v
    })
}

/// 스냅샷에 담을 윤곽선·도형·이미지.
enum Paths<'a> {
    /// 하나도 담지 않음(살아 있는 글자만).
    None,
    /// 모두 담음(두 파일 비교).
    All,
    /// 고른 것만.
    Selected(&'a std::collections::HashSet<u64>),
}

pub(crate) fn snapshot_of_doc(doc: &Document, path: Option<&str>, st: Option<&DocState>) -> DocumentSnapshot {
    match st {
        Some(st) => {
            let ids = selected_node_ids(doc, st);
            snapshot_impl(doc, path, Paths::Selected(&ids))
        }
        None => snapshot_impl(doc, path, Paths::All),
    }
}

fn snapshot_impl(doc: &Document, path: Option<&str>, paths: Paths<'_>) -> DocumentSnapshot {
    let mut snap = DocumentSnapshot {
        source_path: path.map(std::path::PathBuf::from),
        color_mode: Some(match doc.color_mode {
            ColorMode::Cmyk => DocColorMode::Cmyk,
            ColorMode::Rgb => DocColorMode::Rgb,
        }),
        ..Default::default()
    };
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
    let wanted = |id: u64| match &paths {
        Paths::None => false,
        Paths::All => true,
        Paths::Selected(ids) => ids.contains(&id),
    };
    for layer in &doc.layers {
        let layer_name = layer.name.clone().unwrap_or_else(|| "(이름 없는 레이어)".into());
        snap.layer_names.push(layer_name.clone());
        layer.walk(&mut |n: &Node| {
            let kind = match &n.kind {
                NodeKind::Text(t) => Some(live_text(t)),
                NodeKind::Path { .. } | NodeKind::Compound { .. } if wanted(n.id.0) => {
                    Some(InspectableKind::OutlinedOrVectorPath)
                }
                NodeKind::Image(_) if wanted(n.id.0) => Some(InspectableKind::RasterImage),
                _ => None,
            };
            let Some(kind) = kind else { return };
            let bounds = n.visual_bounds();
            let artboard_index = bounds
                .and_then(|b| {
                    let cx = (b.x0 + b.x1) * 0.5;
                    let cy = (b.y0 + b.y1) * 0.5;
                    doc.artboards.iter().position(|a| a.rect.x0 <= cx && cx <= a.rect.x1 && a.rect.y0 <= cy && cy <= a.rect.y1)
                })
                .unwrap_or(0);
            let bounds_pt = bounds.map_or([0.0; 4], |b| [b.x0, b.y0, b.x1, b.y1]);
            snap.nodes.push(InspectableNode { node_id: n.id.0, artboard_index, layer_name: layer_name.clone(), bounds_pt, kind });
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
    let content = t.plain_text();
    let glyph_height_pt = match t.ink() {
        Some(Some(ink)) if !content.contains('\n') => t.xf.transform_rect_bbox(ink).height(),
        _ => size * 0.72,
    };
    InspectableKind::LiveText { content, font_family: families.join(", "), font_size_pt: size, glyph_height_pt, font_installed: installed }
}

pub(super) fn selected_node_ids(doc: &Document, st: &DocState) -> std::collections::HashSet<u64> {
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

/// 디스크의 파일을 임시 세션에서 연다 (저장 후 검증용).
pub(super) fn open_scratch(path: &str) -> Result<vectorcraft_engine::Session, String> {
    let mut s = vectorcraft_engine::Session::new();
    s.execute("document.open", &json!({ "path": path })).map_err(|e| format!("{}\n{e}", KoStrings::ERR_OPEN_FAILED))?;
    Ok(s)
}

/// 열린 `Document`를 `.vectorcraft` 저장 없이 메모리에서 바로 PNG 비트맵으로 렌더링한다.
fn render_doc_region_rgba(doc: &Document, region: Rect, ppi: f64) -> Result<image::RgbaImage, String> {
    let mut renderer = vectorcraft_render::Renderer::new();
    let opts = RasterExportOptions { ppi, background: Some([255, 255, 255]), ..RasterExportOptions::default() };
    let png_bytes = renderer.export_region(doc, region, RasterFormat::Png, &opts)?;
    Ok(image::load_from_memory(&png_bytes).map_err(|e| e.to_string())?.to_rgba8())
}

fn doc_union_artboard_rect(doc: &Document) -> Option<Rect> {
    let first = doc.artboards.first()?.rect;
    Some(doc.artboards[1..].iter().fold(first, |acc, a| {
        Rect::new(acc.x0.min(a.rect.x0), acc.y0.min(a.rect.y0), acc.x1.max(a.rect.x1), acc.y1.max(a.rect.y1))
    }))
}

enum Action {
    Focus { node_id: Option<u64>, bounds_pt: Option<[f64; 4]> },
    SetMin(f64),
}

/// 대지 같은 큰 영역을 화면에 꽉 차게 보여 준다(확대·축소 둘 다).
pub(crate) fn fit_rect_on_canvas(app: &mut VectorcraftApp, r: Rect) {
    if let Some(v) = app.view_mut() {
        v.center = Point::new((r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5);
        let canvas_w = f64::from(v.rect.width().max(240.0));
        let canvas_h = f64::from(v.rect.height().max(240.0));
        let padded_w = (r.width() + 36.0).max(24.0);
        let padded_h = (r.height() + 36.0).max(24.0);
        v.zoom = (canvas_w / padded_w).min(canvas_h / padded_h).clamp(0.05, 16.0);
        v.fit_zoom = None;
        v.fitted = true;
        v.moved = Some(crate::state::ViewMove::Jump);
    }
}

fn focus_on_canvas(app: &mut VectorcraftApp, node_id: Option<u64>, bounds_pt: Option<[f64; 4]>) {
    if let Some(id) = node_id {
        let _ = app.run("select.set", json!({ "ids": [id] }));
    }
    let target_rect = bounds_pt
        .filter(|b| (b[2] - b[0]).abs() > 0.01 || (b[3] - b[1]).abs() > 0.01)
        .map(|b| Rect::new(b[0], b[1], b[2], b[3]))
        .or_else(|| {
            let st = app.session.active()?;
            let id = NodeId(node_id?);
            st.doc.node(id)?.visual_bounds()
        });
    if let Some(r) = target_rect
        && let Some(v) = app.view_mut()
    {
        v.center = Point::new((r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5);
        let canvas_w = f64::from(v.rect.width().max(240.0));
        let canvas_h = f64::from(v.rect.height().max(240.0));
        let padded_w = (r.width() + 48.0).max(24.0);
        let padded_h = (r.height() + 48.0).max(24.0);
        let fit_z = (canvas_w / padded_w).min(canvas_h / padded_h).clamp(1.0, 8.0);
        v.zoom = v.zoom.max(fit_z);
        v.fit_zoom = None;
        v.fitted = true;
        v.moved = Some(crate::state::ViewMove::Jump);
    }
}

/// 라벨 검수 패널의 글자 고치기 탭을 연다: 고른 윤곽선이 있으면 '윤곽선 글자 바꾸기' 칸이 보인다.
pub(crate) fn open_outline_text(app: &mut VectorcraftApp) {
    app.ui.inspector.tab = Tab::Edit;
    if !crate::panel_docking::visible(app, ID)
        && let Err(e) = app.run("inspector.toggle", json!({}))
    {
        app.status(e);
    }
}

/// 문서 정보와 탭 단추까지 통째로 스크롤한다: 패널이 낮으면 탭 아래로는 몇 줄밖에 남지 않고, 탭 위에서 굴린 휠도 들어야 한다.
pub fn show(app: &mut VectorcraftApp, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| body(app, ui));
}

fn body(app: &mut VectorcraftApp, ui: &mut Ui) {
    let (fg, sub, red) = high_contrast_colors(ui);
    let Some(st) = app.session.active() else {
        ui.label(RichText::new("열린 문서가 없습니다. .ai 또는 .pdf 파일을 열어 주세요.").color(fg));
        return;
    };
    let uid = st.uid;
    let (snap, sel) = cached_snapshot(st, pointer_held(ui.ctx()));
    let min_pt = app.session.prefs.inspector_min_pt;
    let mut action: Option<Action> = None;

    ui.horizontal_wrapped(|ui| {
        let mode = match snap.color_mode {
            Some(DocColorMode::Cmyk) => KoStrings::COLOR_CMYK,
            Some(DocColorMode::Rgb) => KoStrings::COLOR_RGB,
            None => "",
        };
        ui.label(RichText::new(format!("{mode}  ·  문서 크기: {:.1} × {:.1} mm", snap.width_mm, snap.height_mm)).color(fg).strong());
        ui.label(RichText::new("ⓘ").color(sub)).on_hover_text(KoStrings::MODE_READONLY_BADGE);
    });
    let live_ids: Vec<u64> = snap.nodes.iter().filter(|n| matches!(n.kind, InspectableKind::LiveText { .. })).map(|n| n.node_id).collect();
    let mut convert_all_outlines = false;
    if !live_ids.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("⚠ 아웃라인 안 된 글자 {}곳", live_ids.len())).color(red).strong());
            if ui.small_button("전체 윤곽선으로 변환").on_hover_text("문서의 살아 있는 글자를 모두 윤곽선(아웃라인)으로 변환합니다").clicked() {
                convert_all_outlines = true;
            }
        });
    }
    if convert_all_outlines {
        let _ = app.run("select.set", json!({ "ids": live_ids }));
        let _ = app.run("type.createOutlines", json!({}));
    }
    if !snap.missing_fonts.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("⚠ {}: {}", KoStrings::MISSING_FONTS_TITLE, snap.missing_fonts.join(", "))).color(red).strong());
            ui.label(RichText::new("ⓘ").color(red)).on_hover_text(KoStrings::MISSING_FONTS_DESC);
        });
    }
    ui.separator();

    let mut tab = app.ui.inspector.tab;
    ui.horizontal_wrapped(|ui| {
        for (t, label) in [
            (Tab::Selection, KoStrings::TAB_SELECTION),
            (Tab::SmallText, KoStrings::TAB_SMALL_TEXT),
            (Tab::Compare, KoStrings::TAB_COMPARE_REV),
            (Tab::Barcode, KoStrings::TAB_BARCODE),
            (Tab::Edit, KoStrings::TAB_EDIT),
        ] {
            ui.selectable_value(&mut tab, t, RichText::new(label).color(fg));
        }
    });
    app.ui.inspector.tab = tab;
    ui.separator();

    match tab {
        Tab::Selection => selection_tab(ui, &snap, &sel, min_pt),
        Tab::SmallText => action = small_text_tab(app, ui, &snap, min_pt),
        Tab::Compare => action = compare_tab(app, ui, &snap, uid),
        Tab::Barcode => barcode_tab(app, ui, &snap),
        Tab::Edit => edit::show(app, ui, &snap),
    }

    match action {
        Some(Action::Focus { node_id, bounds_pt }) => focus_on_canvas(app, node_id, bounds_pt),
        Some(Action::SetMin(v)) => {
            if let Err(e) = app.run("prefs.set", json!({ "key": "inspectorMinPt", "value": v })) {
                app.status(e);
            }
        }
        None => {}
    }
}

/// 여러 줄을 치는 넓은 입력칸. egui의 `TextEdit`는 이 프로그램이 글 쓰는 칸으로 알아보지 못해 Ctrl+A·C·V와 글쇠를 캔버스 단축키로
/// 가로채므로, 다른 패널과 같은 `TextField`를 쓴다. 글이 길면 칸이 길어지고 패널이 스크롤한다.
fn wide_field<'a>(label: &'static str, text: &'a mut String, rows: usize) -> TextField<'a> {
    TextField::new(label, Bind::bound(text))
        .role(TypeRole::BodyLarge)
        .lines(rows)
        .wraps()
        .max_lines(400)
        .limit(None)
        .escape_keeps()
        .sizing(Sizing::FillWidth)
}

/// 예상 pt를 보여 주는 고른 영역의 짧은 변 상한(mm): 이보다 크면 글자 한 줄이 아니라 그림·라벨 전체를 고른 것.
const MAX_ESTIMATE_SHORT_MM: f64 = 25.0;
/// 선택한 것 정보에 한 번에 보여 주는 살아 있는 글자 수.
const MAX_LIVE_ROWS: usize = 10;

fn selection_tab(ui: &mut Ui, snap: &DocumentSnapshot, sel: &SelectionInfo, min_pt: f64) {
    let (fg, sub, red) = high_contrast_colors(ui);
    label_with_info(ui, KoStrings::TAB_SELECTION, "캔버스에서 글자나 도형을 클릭하면 글꼴·크기(pt/mm)·객체 치수를 보여 줍니다.");
    let live: Vec<&InspectableNode> =
        snap.nodes.iter().filter(|n| matches!(n.kind, InspectableKind::LiveText { .. }) && sel.ids.contains(&n.node_id)).collect();
    if live.is_empty() && sel.others.is_empty() {
        ui.label(RichText::new("캔버스에서 확인할 글자나 객체를 클릭하세요.").color(sub));
        return;
    }

    // 윤곽선·도형·이미지는 조각마다 칸을 그리지 않고 한 칸으로 묶는다(라벨 전체를 골라도 가볍게).
    if !sel.others.is_empty() {
        let mut bx = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut images = 0usize;
        for n in &sel.others {
            if matches!(n.kind, InspectableKind::RasterImage) {
                images += 1;
            }
            let b = n.bounds_pt;
            if b[2] > b[0] || b[3] > b[1] {
                bx = [bx[0].min(b[0]), bx[1].min(b[1]), bx[2].max(b[2]), bx[3].max(b[3])];
            }
        }
        let count = sel.others.len() + sel.others_cut;
        let paths = count - images;
        ui.group(|ui| {
            let what = match (paths, images) {
                (p, 0) => format!("윤곽선·도형 {p}개"),
                (0, i) => format!("비트맵 이미지 {i}개 (글자 아님)"),
                (p, i) => format!("윤곽선·도형 {p}개, 이미지 {i}개"),
            };
            ui.label(RichText::new(what).color(fg).strong());
            if bx[2] > bx[0] || bx[3] > bx[1] {
                let w_mm = pt_to_mm(bx[2] - bx[0]);
                let h_mm = pt_to_mm(bx[3] - bx[1]);
                ui.label(RichText::new(format!("고른 영역: {w_mm:.2} × {h_mm:.2} mm")).color(fg));
                // 세로로 돌린 라벨도 있어서 짧은 변을 글자 높이로 본다.
                let short = w_mm.min(h_mm);
                if paths > 0 && short <= MAX_ESTIMATE_SHORT_MM {
                    let est = estimated_outlined_pt(short);
                    let line = format!("윤곽선 글자 예상 크기: 약 {est:.1} pt");
                    let r = if est < min_pt {
                        ui.label(RichText::new(format!("{line}  ▼ 기준 {min_pt:.1} pt 미만")).color(red).strong().size(13.5))
                    } else {
                        ui.label(RichText::new(line).color(fg).strong().size(13.5))
                    };
                    r.on_hover_text("글자 모양(곡선)의 높이로 짐작한 값이라 실제 pt와 조금 다를 수 있어요. 한 글자나 한 줄을 골랐을 때 가장 정확해요.");
                } else if paths > 0 {
                    ui.label(RichText::new("예상 pt는 글자 한 줄만 고르면 보여요").color(sub));
                }
            }
        });
    }

    for node in live.iter().take(MAX_LIVE_ROWS) {
        let info = inspect_node(node);
        ui.group(|ui| {
            if let TextInspectionStatus::Live { font_family, size_pt, glyph_height_mm } = info.text_status {
                if let InspectableKind::LiveText { content, font_installed, .. } = &node.kind {
                    ui.label(RichText::new(content.replace('\n', " / ")).color(fg).strong().size(13.5));
                    if !font_installed {
                        ui.label(RichText::new("⚠ 이 PC에 설치되지 않은 글꼴입니다").color(red).strong());
                    }
                }
                ui.label(RichText::new(format!("글꼴: {font_family}")).color(fg));
                let pt_mm = pt_to_mm(size_pt);
                let size_line = format!("글자 크기: {size_pt:.2} pt ({pt_mm:.2} mm)  ·  글자 높이: {glyph_height_mm:.2} mm");
                if size_pt < min_pt {
                    ui.label(RichText::new(format!("{size_line}  ▼ 기준 {min_pt:.1} pt 미만")).color(red).strong());
                } else {
                    ui.label(RichText::new(size_line).color(fg));
                }
                ui.label(RichText::new(format!("영역 크기: {:.2} × {:.2} mm", info.width_mm, info.height_mm)).color(sub));
            }
        });
    }
    if live.len() > MAX_LIVE_ROWS {
        ui.label(RichText::new(format!("살아 있는 글자 외 {}개 (글자를 하나씩 고르면 자세히 보여요)", live.len() - MAX_LIVE_ROWS)).color(sub));
    }
}

struct OutlinedCluster {
    node_id: u64,
    layer_name: String,
    bounds_pt: [f64; 4],
}

fn collect_clustered_outlined_small(doc: &Document, min_pt: f64) -> Vec<OutlinedCluster> {
    let mut raw: Vec<OutlinedCluster> = Vec::new();
    for layer in &doc.layers {
        let layer_name = layer.name.clone().unwrap_or_else(|| "(이름 없는 레이어)".into());
        layer.walk(&mut |n: &Node| {
            if matches!(n.kind, NodeKind::Path { .. } | NodeKind::Compound { .. })
                && let Some(b) = n.visual_bounds()
            {
                let w_mm = pt_to_mm(b.width());
                let h_mm = pt_to_mm(b.height());
                if w_mm >= 0.25 && h_mm >= 0.25 && w_mm <= 12.0 && h_mm <= 12.0 {
                    raw.push(OutlinedCluster { node_id: n.id.0, layer_name: layer_name.clone(), bounds_pt: [b.x0, b.y0, b.x1, b.y1] });
                }
            }
        });
    }
    let gap_pt = 1.6; // 약 0.56mm 이내 자음·모음 조각을 한 음절 박스로 병합
    let max_glyph_pt = 26.0;
    let mut clusters: Vec<OutlinedCluster> = Vec::new();
    for item in raw {
        let mut merged = false;
        for c in &mut clusters {
            if c.layer_name != item.layer_name { continue; }
            let nx0 = c.bounds_pt[0].min(item.bounds_pt[0]);
            let ny0 = c.bounds_pt[1].min(item.bounds_pt[1]);
            let nx1 = c.bounds_pt[2].max(item.bounds_pt[2]);
            let ny1 = c.bounds_pt[3].max(item.bounds_pt[3]);
            let near_x = item.bounds_pt[0] <= c.bounds_pt[2] + gap_pt && item.bounds_pt[2] >= c.bounds_pt[0] - gap_pt;
            let near_y = item.bounds_pt[1] <= c.bounds_pt[3] + gap_pt && item.bounds_pt[3] >= c.bounds_pt[1] - gap_pt;
            if near_x && near_y && (nx1 - nx0) <= max_glyph_pt && (ny1 - ny0) <= max_glyph_pt {
                c.bounds_pt = [nx0, ny0, nx1, ny1];
                merged = true;
                break;
            }
        }
        if !merged {
            clusters.push(item);
        }
    }
    clusters.into_iter().filter(|c| {
        let h_mm = pt_to_mm((c.bounds_pt[3] - c.bounds_pt[1]).abs());
        let est_pt = estimated_outlined_pt(h_mm);
        est_pt > 1.2 && est_pt < min_pt
    }).take(60).collect()
}

fn small_text_tab(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot, min_pt: f64) -> Option<Action> {
    let (fg, _, red) = high_contrast_colors(ui);
    label_with_info(
        ui,
        KoStrings::TAB_SMALL_TEXT,
        "정한 기준(처음 값 6pt, 바꾸면 자동 저장)보다 작은 살아 있는 글자를 모두 찾아 주며, 항목을 누르면 그 글자로 화면이 이동합니다.",
    );
    let mut action = None;
    // 기준 크기: 숫자를 지우고 바로 치거나 −/+로 바꾼다.
    ui.horizontal(|ui| {
        ui.label(RichText::new(KoStrings::SMALL_TEXT_LIMIT_LABEL).color(fg));
        if ui.small_button("−").on_hover_text("0.5 pt 줄이기").clicked() {
            action = Some(Action::SetMin((min_pt - 0.5).max(1.0)));
        }
        let field = NumberField::new(KoStrings::SMALL_TEXT_LIMIT_LABEL, Bind::given(Some(min_pt))).range(1.0..=200.0).commit_decimals(1);
        if let Some(Some(x)) = field.show(ui).edit.events.landed()
            && (x - min_pt).abs() > 1e-9
        {
            action = Some(Action::SetMin(*x));
        }
        ui.label(RichText::new("pt").color(fg));
        if ui.small_button("+").on_hover_text("0.5 pt 늘리기").clicked() {
            action = Some(Action::SetMin((min_pt + 0.5).min(200.0)));
        }
    });
    let mut include_outlined = app.ui.inspector.include_outlined_estimate;
    if ui
        .checkbox(&mut include_outlined, RichText::new("윤곽선(아웃라인) 예상 크기도 포함").color(fg))
        .on_hover_text("곡선 높이로 추정한 pt가 기준 미만인 항목도 함께 표시합니다 (OCR 복원 전 단계)")
        .changed()
    {
        app.ui.inspector.include_outlined_estimate = include_outlined;
    }
    let small = find_small_text_nodes(snap, min_pt);
    let outlined_small: std::rc::Rc<Vec<OutlinedCluster>> = if include_outlined {
        app.session.active().map_or_else(|| std::rc::Rc::new(Vec::new()), |st| cached_outlined_small(st, min_pt, pointer_held(ui.ctx())))
    } else {
        std::rc::Rc::new(Vec::new())
    };

    if small.is_empty() && outlined_small.is_empty() {
        ui.label(RichText::new(format!("{min_pt:.1} pt보다 작은 글자가 없습니다.")).color(fg));
    } else {
        let total = small.len() + outlined_small.len();
        ui.label(RichText::new(format!("기준({min_pt:.1} pt) 미만 글자 {total}곳 — 누르면 해당 위치로 이동")).color(red).strong());
        egui::Grid::new("small_text_table").striped(true).num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("크기").color(fg).strong());
            ui.label(RichText::new("레이어").color(fg).strong());
            ui.label(RichText::new("내용 (누르면 이동)").color(fg).strong());
            ui.end_row();
            for n in small {
                if let InspectableKind::LiveText { content, font_size_pt, .. } = &n.kind {
                    ui.label(RichText::new(format!("{font_size_pt:.2} pt")).color(red).strong());
                    ui.label(RichText::new(&n.layer_name).color(fg));
                    if ui.button(RichText::new(content.replace('\n', " / ")).color(red)).clicked() {
                        action = Some(Action::Focus { node_id: Some(n.node_id), bounds_pt: Some(n.bounds_pt) });
                    }
                    ui.end_row();
                }
            }
            for n in outlined_small.iter() {
                let h_mm = pt_to_mm((n.bounds_pt[3] - n.bounds_pt[1]).abs());
                let est_pt = estimated_outlined_pt(h_mm);
                ui.label(RichText::new(format!("약 {est_pt:.1} pt")).color(red).strong());
                ui.label(RichText::new(&n.layer_name).color(fg));
                if ui.button(RichText::new(format!("[윤곽선 추정 {:.1}mm]", h_mm)).color(red)).clicked() {
                    action = Some(Action::Focus { node_id: Some(n.node_id), bounds_pt: Some(n.bounds_pt) });
                }
                ui.end_row();
            }
        });
    }
    action
}

fn compare_tab(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot, uid: u64) -> Option<Action> {
    let (fg, sub, red) = high_contrast_colors(ui);
    let mut action = None;
    label_with_info(
        ui,
        KoStrings::TAB_COMPARE_REV,
        "별도로 .vectorcraft로 저장할 필요 없이, 지금 열려 있는 .ai / .pdf 문서끼리 바로 비교합니다. 표의 줄을 누르면 그 위치로 화면이 이동하고 선택됩니다.",
    );

    let others: Vec<(u64, String)> = app.session.documents().iter().filter(|d| d.uid != uid).map(|d| (d.uid, doc_label(d))).collect();
    if others.is_empty() {
        ui.label(RichText::new("비교할 다른 .ai 또는 .pdf 파일을 하나 더 열어 주세요.").color(fg));
        return None;
    }

    let mut chosen = app.ui.inspector.compare_with.filter(|u| others.iter().any(|o| o.0 == *u)).unwrap_or(others[0].0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("비교 대상 파일:").color(fg));
        let entries: Vec<Entry<u64>> = others.iter().map(|(u, label)| Entry::new(*u, label.clone())).collect();
        if let Some(picked) = Select::new("비교 대상 파일", Bind::given(Mixed::Same(chosen)), &entries).show(ui).events.committed().copied() {
            chosen = picked;
        }
        if ui.button(RichText::new("차이 찾기").color(fg).strong()).clicked() {
            let res = run_compare_in_memory(app, snap, chosen);
            app.ui.inspector.compare = Some(res);
        }
    });
    app.ui.inspector.compare_with = Some(chosen);

    match &app.ui.inspector.compare {
        Some(Ok(rep)) => {
            if rep.outline_note {
                ui.label(RichText::new("ⓘ 윤곽선 안내").color(sub)).on_hover_text(KoStrings::TEXT_DIFF_OUTLINE_WARN);
            }
            ui.separator();
            ui.label(RichText::new(format!("1) 바뀐 글자 ({}건)", rep.text_rows.len())).color(fg).strong());
            if rep.text_rows.is_empty() {
                ui.label(RichText::new("달라진 글자가 없습니다.").color(fg));
            } else {
                egui::Grid::new("compare_text_grid").striped(true).num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("현재 파일").color(fg).strong());
                    ui.label(RichText::new(format!("비교 파일 ({})", rep.other_title)).color(fg).strong());
                    ui.label(RichText::new("이동").color(fg).strong());
                    ui.end_row();
                    for row in &rep.text_rows {
                        ui.label(RichText::new(&row.before).color(fg));
                        ui.label(RichText::new(&row.after).color(red));
                        if ui.small_button("위치 보기").clicked() {
                            action = Some(Action::Focus { node_id: row.node_id, bounds_pt: row.bounds_pt });
                        }
                        ui.end_row();
                    }
                });
            }

            ui.separator();
            ui.label(RichText::new(format!("2) 위치·크기 바뀜 (mm) ({}곳)", rep.geom_rows.len())).color(fg).strong());
            if rep.geom_rows.is_empty() {
                ui.label(RichText::new("위치나 크기가 달라진 영역이 없습니다.").color(fg));
            } else {
                egui::Grid::new("compare_geom_grid").striped(true).num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("항목").color(fg).strong());
                    ui.label(RichText::new("위치 · 크기 차이 (mm)").color(fg).strong());
                    ui.label(RichText::new("이동").color(fg).strong());
                    ui.end_row();
                    for row in &rep.geom_rows {
                        ui.label(RichText::new(&row.label).color(fg));
                        ui.label(RichText::new(&row.detail_mm).color(red));
                        if ui.small_button("위치 보기").clicked() {
                            action = Some(Action::Focus { node_id: row.node_id, bounds_pt: Some(row.bounds_pt) });
                        }
                        ui.end_row();
                    }
                });
            }
        }
        Some(Err(e)) => {
            ui.label(RichText::new(e).color(red).strong());
        }
        None => {}
    }
    action
}

fn doc_label(d: &DocState) -> String {
    d.path
        .as_deref()
        .and_then(|p| std::path::Path::new(p).file_name())
        .map_or_else(|| d.title(), |n| n.to_string_lossy().into_owned())
}

/// 디스크 저장 없이 메모리에 열려 있는 두 `Document`를 직접 비교한다.
fn run_compare_in_memory(app: &VectorcraftApp, snap_a: &DocumentSnapshot, other_uid: u64) -> Result<CompareReport, String> {
    let cur = app.session.active().ok_or("현재 열린 문서가 없습니다.")?;
    let other = app.session.documents().iter().find(|d| d.uid == other_uid).ok_or("비교할 문서를 찾을 수 없습니다.")?;
    let other_title = doc_label(other);
    let snap_b = snapshot_of_doc(&other.doc, other.path.as_deref(), None);

    let texts_a: Vec<&InspectableNode> = snap_a.nodes.iter().filter(|n| matches!(n.kind, InspectableKind::LiveText { .. })).collect();
    let texts_b: Vec<&InspectableNode> = snap_b.nodes.iter().filter(|n| matches!(n.kind, InspectableKind::LiveText { .. })).collect();

    let mut text_rows = Vec::new();
    let mut geom_rows = Vec::new();
    let mut matched_b = vec![false; texts_b.len()];

    for na in &texts_a {
        let InspectableKind::LiveText { content: ca, .. } = &na.kind else { continue };
        let ca_clean = ca.replace('\n', " / ");
        if let Some((bi, nb)) = texts_b.iter().enumerate().find(|(i, nb)| {
            !matched_b[*i] && matches!(&nb.kind, InspectableKind::LiveText { content, .. } if content == ca)
        }) {
            matched_b[bi] = true;
            let dx = pt_to_mm((na.bounds_pt[0] - nb.bounds_pt[0]).abs());
            let dy = pt_to_mm((na.bounds_pt[1] - nb.bounds_pt[1]).abs());
            let dw = pt_to_mm(((na.bounds_pt[2] - na.bounds_pt[0]) - (nb.bounds_pt[2] - nb.bounds_pt[0])).abs());
            let dh = pt_to_mm(((na.bounds_pt[3] - na.bounds_pt[1]) - (nb.bounds_pt[3] - nb.bounds_pt[1])).abs());
            if dx > 0.15 || dy > 0.15 || dw > 0.15 || dh > 0.15 {
                geom_rows.push(GeomDiffRow {
                    label: format!("글자 \"{ca_clean}\""),
                    detail_mm: format!("위치 Δ({dx:.2}, {dy:.2}) mm · 크기 Δ({dw:.2}×{dh:.2}) mm"),
                    node_id: Some(na.node_id),
                    bounds_pt: na.bounds_pt,
                });
            }
            continue;
        }
        let near = texts_b.iter().enumerate().filter(|(i, _)| !matched_b[*i]).min_by(|(_, b1), (_, b2)| {
            let d1 = (na.bounds_pt[0] - b1.bounds_pt[0]).hypot(na.bounds_pt[1] - b1.bounds_pt[1]);
            let d2 = (na.bounds_pt[0] - b2.bounds_pt[0]).hypot(na.bounds_pt[1] - b2.bounds_pt[1]);
            d1.partial_cmp(&d2).unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some((bi, nb)) = near
            && (na.bounds_pt[0] - nb.bounds_pt[0]).hypot(na.bounds_pt[1] - nb.bounds_pt[1]) < 36.0
            && let InspectableKind::LiveText { content: cb, .. } = &nb.kind
        {
            matched_b[bi] = true;
            text_rows.push(TextDiffRow {
                before: ca_clean,
                after: cb.replace('\n', " / "),
                node_id: Some(na.node_id),
                bounds_pt: Some(na.bounds_pt),
            });
        } else {
            text_rows.push(TextDiffRow {
                before: ca_clean,
                after: "(비교 파일에 없음)".into(),
                node_id: Some(na.node_id),
                bounds_pt: Some(na.bounds_pt),
            });
        }
    }
    for (bi, nb) in texts_b.iter().enumerate() {
        if !matched_b[bi]
            && let InspectableKind::LiveText { content: cb, .. } = &nb.kind
        {
            text_rows.push(TextDiffRow {
                before: "(현재 파일에 없음)".into(),
                after: cb.replace('\n', " / "),
                node_id: None,
                bounds_pt: Some(nb.bounds_pt),
            });
        }
    }

    if let (Some(ra), Some(rb)) = (doc_union_artboard_rect(&cur.doc), doc_union_artboard_rect(&other.doc)) {
        if (ra.width() - rb.width()).abs() > 0.2 || (ra.height() - rb.height()).abs() > 0.2 {
            geom_rows.push(GeomDiffRow {
                label: "대지(문서) 전체 크기".into(),
                detail_mm: format!(
                    "{:.1}×{:.1} mm ↔ {:.1}×{:.1} mm",
                    pt_to_mm(ra.width()),
                    pt_to_mm(ra.height()),
                    pt_to_mm(rb.width()),
                    pt_to_mm(rb.height())
                ),
                node_id: None,
                bounds_pt: [ra.x0, ra.y0, ra.x1, ra.y1],
            });
        }
        let img_a = render_doc_region_rgba(&cur.doc, ra, 72.0)?;
        let img_b = render_doc_region_rgba(&other.doc, rb, 72.0)?;
        for reg in diff_rendered_revisions(&img_a, &img_b, 72).into_iter().take(8) {
            let x0 = ra.x0 + f64::from(reg.x_px);
            let y0 = ra.y0 + f64::from(reg.y_px);
            let x1 = x0 + f64::from(reg.width_px);
            let y1 = y0 + f64::from(reg.height_px);
            geom_rows.push(GeomDiffRow {
                label: format!("변경 구역 요약 #{}", reg.index),
                detail_mm: format!(
                    "위치 ({:.1}, {:.1}) mm · 영역 {:.1}×{:.1} mm",
                    pt_to_mm(x0 - ra.x0),
                    pt_to_mm(y0 - ra.y0),
                    pt_to_mm(f64::from(reg.width_px)),
                    pt_to_mm(f64::from(reg.height_px))
                ),
                node_id: None,
                bounds_pt: [x0, y0, x1, y1],
            });
        }
    }

    let outline_note = texts_a.is_empty() || texts_b.is_empty();
    Ok(CompareReport { other_title, text_rows, geom_rows, outline_note })
}

fn barcode_tab(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot) {
    let (fg, _, red) = high_contrast_colors(ui);
    label_with_info(
        ui,
        KoStrings::TAB_BARCODE,
        "벡터 막대(패스)로 그려진 바코드(EAN-13 등)도 고해상도 이미지로 변환해 숫자를 읽고, 라벨에 적힌 숫자와 일치하는지 대조합니다.",
    );
    if ui.button(RichText::new("바코드 숫자 읽기").color(fg).strong()).clicked() {
        let r = read_vector_or_raster_barcode(app, snap);
        app.ui.inspector.barcode = Some(r);
    }
    match &app.ui.inspector.barcode {
        Some(Ok(rep)) => {
            let num_color = if rep.mismatch { red } else { fg };
            ui.label(RichText::new(format!("읽은 바코드 숫자: {}", rep.decoded.text)).color(num_color).strong().size(15.0));
            ui.label(RichText::new(format!("종류: {}  ·  읽힌 크기: {:.1} × {:.1} mm", rep.decoded.format_name, rep.decoded.width_mm, rep.decoded.height_mm)).color(fg));
            match (&rep.printed_digits, rep.mismatch) {
                (Some(printed), true) => {
                    ui.label(
                        RichText::new(format!("⚠ 불일치: 라벨에 적힌 숫자({printed})와 바코드 막대 숫자({})가 다릅니다!", rep.decoded.text))
                            .color(red)
                            .strong(),
                    );
                }
                (Some(printed), false) => {
                    ui.label(RichText::new(format!("✓ 라벨에 적힌 숫자({printed})와 일치합니다.")).color(fg).strong());
                }
                (None, _) => {
                    ui.label(RichText::new("참고: 라벨에서 비교할 살아 있는 숫자 텍스트를 찾지 못했습니다(윤곽선 숫자는 육안 대조 필요).").color(fg));
                }
            }
        }
        Some(Err(reason_one_line)) => {
            ui.label(RichText::new(reason_one_line).color(red).strong());
        }
        None => {}
    }
}

/// 벡터 막대(EAN-13 등)도 여러 해상도(360·600 PPI)의 흰 배경 그림으로 렌더링해 읽고 라벨 숫자와 비교한다.
fn read_vector_or_raster_barcode(app: &VectorcraftApp, snap: &DocumentSnapshot) -> Result<BarcodeReport, String> {
    let st = app.session.active().ok_or_else(|| "바코드를 읽지 못했습니다 — 열린 문서가 없습니다.".to_string())?;
    let sel_rect = st
        .selection
        .objects
        .iter()
        .filter_map(|id| st.doc.node(*id).and_then(Node::visual_bounds))
        .reduce(|a, b| Rect::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1)));
    let base_rect = sel_rect
        .or_else(|| st.doc.artboards.first().map(|a| a.rect))
        .ok_or_else(|| "바코드를 읽지 못했습니다 — 문서에 대지(아트보드)나 선택 영역이 없습니다.".to_string())?;

    if base_rect.width() < 2.0 || base_rect.height() < 2.0 {
        return Err("바코드를 읽지 못했습니다 — 선택한 영역이 너무 작습니다(바코드 막대 전체를 선택해 주세요).".into());
    }

    let padded = base_rect.inflate(12.0, 12.0);
    let mut decoded_opt = None;
    for ppi in [360.0, 600.0, 216.0] {
        if let Ok(rgba) = render_doc_region_rgba(&st.doc, padded, ppi) {
            let dyn_img = image::DynamicImage::ImageRgba8(rgba);
            if let Some(res) = decode_barcode_from_render(&dyn_img, ppi) {
                decoded_opt = Some(res);
                break;
            }
        }
    }
    let Some(decoded) = decoded_opt else {
        return Err(if sel_rect.is_none() {
            "바코드를 읽지 못했습니다 — 바코드 막대 영역만 드래그해 선택한 뒤 다시 눌러 주세요.".into()
        } else {
            KoStrings::BARCODE_FAIL.into()
        });
    };

    let code_digits: String = decoded.text.chars().filter(char::is_ascii_digit).collect();
    let mut candidates: Vec<String> = Vec::new();
    for node in &snap.nodes {
        let InspectableKind::LiveText { content, .. } = &node.kind else { continue };
        for line in content.lines() {
            let digits: String = line.chars().filter(char::is_ascii_digit).collect();
            if (8..=14).contains(&digits.len()) && !candidates.contains(&digits) {
                candidates.push(digits);
            }
        }
    }
    let printed_digits = if candidates.contains(&code_digits) {
        Some(code_digits.clone())
    } else {
        candidates.into_iter().find(|c| c.len() == code_digits.len())
    };
    let mismatch = printed_digits.as_ref().is_some_and(|p| *p != code_digits);

    Ok(BarcodeReport { decoded, printed_digits, mismatch })
}
