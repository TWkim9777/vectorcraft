//! 라벨 검수 패널의 "글자 고치기" 탭.
//! - 큰 글씨 입력칸, "전 → 후" 수정 목록 표, .vectorcraft에서 연 문서도 _수정.ai 또는 _수정.pdf 새 파일로 저장.

use std::collections::HashMap;
use std::path::Path;

use egui::{FontId, RichText, TextStyle, Ui};
use serde_json::json;
use vectorcraft_doc::{Node, NodeId, NodeKind};
use vectorcraft_inspector::edit::{Fingerprint, FoundMatch, chars_outside, edited_path_as, find_matches, uncovered_chars, verify_saved};
use vectorcraft_inspector::{ChangeLog, DocumentSnapshot, InspectableKind};

use super::outline;
use super::{high_contrast_colors, label_with_info, open_scratch, selected_node_ids, snapshot};
use crate::VectorcraftApp;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveExtChoice {
    #[default]
    Ai,
    Pdf,
}

impl SaveExtChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Pdf => "pdf",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    find: String,
    replace: String,
    case_sensitive: bool,
    found: Option<Vec<Hit>>,
    draft: Option<(u64, String)>,
    pending: Option<Pending>,
    docs: HashMap<u64, DocEdits>,
    preferred_ext: SaveExtChoice,
    pub(super) message: Option<(bool, String)>,
    pub(super) outline: outline::State,
}

#[cfg(test)]
impl State {
    /// 모든 문서의 수정 목록에 남은 건수.
    pub(super) fn edits(&self) -> usize {
        self.docs.values().map(|d| d.log.records().len()).sum()
    }
}

#[derive(Clone, Debug)]
struct Hit {
    m: FoundMatch,
    on: bool,
}

#[derive(Clone, Debug, Default)]
struct DocEdits {
    log: ChangeLog,
    warns: Vec<(usize, String)>,
    save_confirmed: bool,
    saved: Option<Saved>,
}

#[derive(Clone, Debug)]
struct Saved {
    path: String,
    problems: Vec<String>,
    verify_error: Option<String>,
}

#[derive(Clone, Debug)]
struct Pending {
    edits: Vec<Planned>,
    warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct Planned {
    node_id: u64,
    ranges: Vec<(usize, usize, String)>,
    before_full: String,
    after_full: String,
    warnings: Vec<String>,
}

fn now_utc_label() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string()
    }
    #[cfg(target_arch = "wasm32")]
    {
        String::from("UTC")
    }
}

pub fn show(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot) {
    let (fg, _, red) = high_contrast_colors(ui);
    let Some(st) = app.session.active() else { return };
    let uid = st.uid;
    let doc_path = st.path.clone();

    if let Some((is_err, msg)) = app.ui.inspector.edit.message.clone() {
        let color = if is_err { red } else { fg };
        ui.label(RichText::new(msg).color(color).strong());
    }

    selected_text_section(app, ui, snap);
    ui.separator();
    find_section(app, ui, snap);
    ui.separator();
    pending_section(app, ui);
    log_table_section(app, ui, uid);
    ui.separator();
    save_section(app, ui, uid, doc_path.as_deref());
}

fn selection_kinds<'a>(app: &VectorcraftApp, snap: &'a DocumentSnapshot) -> (Vec<(&'a vectorcraft_inspector::InspectableNode, &'a str)>, usize) {
    let Some(st) = app.session.active() else { return (Vec::new(), 0) };
    let ids = selected_node_ids(&st.doc, st);
    let mut live = Vec::new();
    let mut other = 0;
    for n in snap.nodes.iter().filter(|n| ids.contains(&n.node_id)) {
        match &n.kind {
            InspectableKind::LiveText { content, .. } => live.push((n, content.as_str())),
            _ => other += 1,
        }
    }
    (live, other)
}

fn selected_text_section(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot) {
    let (fg, sub, _) = high_contrast_colors(ui);
    let (live, other) = selection_kinds(app, snap);
    // 윤곽선만 골랐으면 이 칸 대신 윤곽선 글자 바꾸기 칸을 보인다.
    if live.is_empty() && other > 0 {
        app.ui.inspector.edit.draft = None;
        if let Some((node_id, text)) = outline::show(app, ui) {
            note_outline_text(app, node_id, text);
        }
        return;
    }
    label_with_info(
        ui,
        "선택한 글자 고치기",
        "바뀐 글자 구간만 교체하므로 원래 글꼴·크기·자간·색상은 그대로 유지됩니다.",
    );
    if live.is_empty() {
        ui.label(RichText::new("캔버스에서 고칠 글자를 하나 클릭하세요.").color(sub));
        app.ui.inspector.edit.draft = None;
        return;
    }
    if live.len() > 1 {
        ui.label(RichText::new("글자 객체를 하나만 선택해 주세요.").color(fg));
        return;
    }
    let (node, content) = live[0];
    let (node_id, content) = (node.node_id, content.to_string());
    let state = &mut app.ui.inspector.edit;
    if state.draft.as_ref().is_none_or(|(id, _)| *id != node_id) {
        state.draft = Some((node_id, content.clone()));
    }
    let Some((_, draft)) = state.draft.as_mut() else { return };

    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(TextStyle::Body, FontId::proportional(15.5));
        ui.add(egui::TextEdit::multiline(draft).desired_rows(3).desired_width(f32::INFINITY).text_color(fg));
    });

    let changed = *draft != content;
    let draft_text = draft.clone();
    ui.horizontal(|ui| {
        if ui.add_enabled(changed, egui::Button::new(RichText::new("이대로 고치기").strong())).clicked() {
            let planned = plan_whole(app, node_id, &content, &draft_text);
            begin(app, vec![planned]);
        }
        if ui.add_enabled(changed, egui::Button::new("되돌려 놓기")).clicked() {
            app.ui.inspector.edit.draft = Some((node_id, content.clone()));
        }
    });
}

/// 윤곽선을 글자로 바꾼 것을 수정 목록에 남긴다(줄이 여럿이어도 한 건: 실행 취소도 한 번이다).
fn note_outline_text(app: &mut VectorcraftApp, node_id: u64, text: String) {
    let Some(uid) = app.session.active().map(|s| s.uid) else { return };
    let docs = app.ui.inspector.edit.docs.entry(uid).or_default();
    docs.log.push_replace(now_utc_label(), node_id, "(윤곽선)".into(), text);
    docs.save_confirmed = false;
    docs.saved = None;
    app.ui.inspector.edit.message = Some((false, "글자로 바꿨습니다. 원래 윤곽선은 숨겨 두었습니다(.ai로 저장하면 파일에 남습니다).".into()));
}

fn plan_whole(app: &VectorcraftApp, node_id: u64, before: &str, after: &str) -> Planned {
    let prefix = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (b_rest, a_rest) = (&before[prefix..], &after[prefix..]);
    let suffix = b_rest.chars().rev().zip(a_rest.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (start, end) = (prefix, before.len() - suffix);
    let insert = after[prefix..after.len() - suffix].to_string();
    let warnings = check_insert(app, node_id, start, before, &insert);
    Planned { node_id, ranges: vec![(start, end, insert)], before_full: before.to_string(), after_full: after.to_string(), warnings }
}

fn style_at(t: &vectorcraft_doc::TextObject, at: usize) -> Option<(String, String)> {
    let mut pos = 0;
    let mut last = None;
    for r in &t.runs {
        last = Some((r.style.font_family.clone(), r.style.font_style.clone()));
        if at < pos + r.text.len() {
            break;
        }
        pos += r.text.len();
    }
    last
}

fn check_insert(app: &VectorcraftApp, node_id: u64, start: usize, before_full: &str, insert: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(st) = app.session.active() else { return out };
    let Some(Node { kind: NodeKind::Text(t), .. }) = st.doc.node(NodeId(node_id)) else { return out };
    let Some((family, style)) = style_at(t, start) else { return out };
    let db = vectorcraft_text::FontDb::global();
    let resolved = db.resolve(&family, &style);
    let installed = resolved.as_ref().is_some_and(|(_, m)| *m == vectorcraft_text::FontMatch::Exact);
    let name = format!("{family} {style}");
    if !installed {
        out.push(format!("글꼴 '{name}'이(가) 이 PC에 없어 대체 글꼴로 그려질 수 있습니다."));
    }
    let bad: Vec<char> = match (&resolved, installed, t.file_fonts.is_some()) {
        (_, false, true) => chars_outside(insert, before_full),
        (Some((face, _)), _, _) => uncovered_chars(insert, &|c| face.covers(c)),
        (None, _, _) => Vec::new(),
    };
    if !bad.is_empty() {
        let list = bad.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(" ");
        let reason = if !installed && t.file_fonts.is_some() { "파일 내장 글꼴 조각에" } else { "글꼴에" };
        out.push(format!("{list} — {name} {reason} 없는 글자입니다."));
    }
    out
}

fn find_section(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot) {
    let (fg, _, _) = high_contrast_colors(ui);
    label_with_info(ui, "찾아 바꾸기", "파일 전체의 살아 있는 글자에서 원하는 단어를 한꺼번에 찾아 바꿉니다(윤곽선 제외).");
    let state = &mut app.ui.inspector.edit;
    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        ui.horizontal(|ui| {
            ui.label(RichText::new("찾을 글자").color(fg));
            ui.add(egui::TextEdit::singleline(&mut state.find).text_color(fg));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("바꿀 글자").color(fg));
            ui.add(egui::TextEdit::singleline(&mut state.replace).text_color(fg));
        });
    });
    ui.checkbox(&mut state.case_sensitive, RichText::new("대소문자 구분").color(fg));
    let (query, case) = (state.find.clone(), state.case_sensitive);
    if ui.add_enabled(!query.is_empty(), egui::Button::new("모두 찾기")).clicked() {
        let hits = find_matches(snap, &query, case).into_iter().map(|m| Hit { m, on: true }).collect();
        app.ui.inspector.edit.found = Some(hits);
        app.ui.inspector.edit.message = None;
    }
    let Some(hits) = app.ui.inspector.edit.found.as_mut() else { return };
    if hits.is_empty() {
        ui.label(RichText::new("찾은 곳이 없습니다.").color(fg));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}곳 발견:", hits.len())).color(fg).strong());
        if ui.small_button("모두 선택").clicked() {
            hits.iter_mut().for_each(|h| h.on = true);
        }
        if ui.small_button("모두 해제").clicked() {
            hits.iter_mut().for_each(|h| h.on = false);
        }
    });
    egui::ScrollArea::vertical().id_salt("inspector-hits").max_height(180.0).show(ui, |ui| {
        for (i, h) in hits.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut h.on, "");
                ui.label(RichText::new(format!("{}.", i + 1)).color(fg));
                ui.label(RichText::new(h.m.before.replace('\n', " ")).color(fg));
                ui.label(RichText::new(h.m.matched.replace('\n', " ")).strong().background_color(egui::Color32::from_rgb(255, 235, 120)).color(egui::Color32::BLACK));
                ui.label(RichText::new(h.m.after.replace('\n', " ")).color(fg));
            });
        }
    });
    let chosen: Vec<FoundMatch> = hits.iter().filter(|h| h.on).map(|h| h.m.clone()).collect();
    let replace = app.ui.inspector.edit.replace.clone();
    if ui.add_enabled(!chosen.is_empty(), egui::Button::new(format!("선택한 {}곳 바꾸기", chosen.len()))).clicked() {
        let planned = plan_matches(app, snap, &chosen, &replace);
        begin(app, planned);
    }
}

fn plan_matches(app: &VectorcraftApp, snap: &DocumentSnapshot, chosen: &[FoundMatch], replace: &str) -> Vec<Planned> {
    let mut by_node: Vec<(u64, Vec<&FoundMatch>)> = Vec::new();
    for m in chosen {
        match by_node.iter_mut().find(|(id, _)| *id == m.node_id) {
            Some((_, v)) => v.push(m),
            None => by_node.push((m.node_id, vec![m])),
        }
    }
    by_node
        .into_iter()
        .filter_map(|(node_id, mut ms)| {
            let before = snap.nodes.iter().find(|n| n.node_id == node_id).and_then(|n| match &n.kind {
                InspectableKind::LiveText { content, .. } => Some(content.clone()),
                _ => None,
            })?;
            ms.sort_by_key(|m| std::cmp::Reverse(m.start));
            let mut after = before.clone();
            let mut warnings = Vec::new();
            let mut ranges = Vec::new();
            for m in ms {
                after.replace_range(m.start..m.end, replace);
                for w in check_insert(app, node_id, m.start, &before, replace) {
                    if !warnings.contains(&w) {
                        warnings.push(w);
                    }
                }
                ranges.push((m.start, m.end, replace.to_string()));
            }
            Some(Planned { node_id, ranges, before_full: before, after_full: after, warnings })
        })
        .collect()
}

fn begin(app: &mut VectorcraftApp, edits: Vec<Planned>) {
    let warnings: Vec<String> = edits.iter().flat_map(|e| e.warnings.clone()).fold(Vec::new(), |mut acc, w| {
        if !acc.contains(&w) {
            acc.push(w);
        }
        acc
    });
    if warnings.is_empty() {
        apply(app, edits);
    } else {
        app.ui.inspector.edit.pending = Some(Pending { edits, warnings });
    }
}

fn pending_section(app: &mut VectorcraftApp, ui: &mut Ui) {
    let (_, _, red) = high_contrast_colors(ui);
    let Some(p) = app.ui.inspector.edit.pending.clone() else { return };
    ui.group(|ui| {
        ui.label(RichText::new("⚠ 글꼴 확인이 필요합니다").color(red).strong());
        for w in &p.warnings {
            ui.label(RichText::new(w).color(red));
        }
        ui.horizontal(|ui| {
            if ui.button("그래도 고치기").clicked() {
                app.ui.inspector.edit.pending = None;
                apply(app, p.edits.clone());
            }
            if ui.button("취소").clicked() {
                app.ui.inspector.edit.pending = None;
            }
        });
    });
}

fn apply(app: &mut VectorcraftApp, edits: Vec<Planned>) {
    let Some(uid) = app.session.active().map(|s| s.uid) else { return };
    let mut done = 0;
    for e in edits {
        let mut ok = true;
        for (start, end, insert) in &e.ranges {
            if let Err(err) = app.run("text.editRange", json!({ "id": e.node_id, "start": start, "end": end, "insert": insert })) {
                app.ui.inspector.edit.message = Some((true, format!("글자를 고치지 못했습니다: {err}")));
                ok = false;
                break;
            }
        }
        if !ok {
            return;
        }
        let docs = app.ui.inspector.edit.docs.entry(uid).or_default();
        docs.log.push_replace(now_utc_label(), e.node_id, e.before_full, e.after_full);
        let n = docs.log.records().len();
        for w in e.warnings {
            docs.warns.push((n, w));
        }
        docs.save_confirmed = false;
        docs.saved = None;
        done += 1;
    }
    let st = &mut app.ui.inspector.edit;
    st.draft = None;
    st.found = None;
    st.message = Some((false, format!("{done}곳을 고쳤습니다.")));
}

fn log_table_section(app: &mut VectorcraftApp, ui: &mut Ui, uid: u64) {
    let (fg, sub, red) = high_contrast_colors(ui);
    label_with_info(ui, "수정 목록 (전 → 후)", "지금까지 바꾼 모든 글자 내역입니다.");
    let Some(docs) = app.ui.inspector.edit.docs.get(&uid) else {
        ui.label(RichText::new("아직 고친 글자가 없습니다.").color(sub));
        return;
    };
    let records = docs.log.records();
    if records.is_empty() {
        ui.label(RichText::new("아직 고친 글자가 없습니다.").color(sub));
        return;
    }
    // 긴 글은 칸 안에서 줄을 바꾼다: 패널보다 넓어져 글자가 잘리지 않게.
    let column = ((ui.available_width() - 70.0) * 0.5).max(60.0);
    egui::Grid::new("edit_history_table").striped(true).num_columns(4).max_col_width(column).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new("#").color(fg).strong());
        ui.label(RichText::new("고치기 전").color(fg).strong());
        ui.label(RichText::new("→").color(sub).strong());
        ui.label(RichText::new("고친 후").color(fg).strong());
        ui.end_row();
        for (i, rec) in records.iter().enumerate() {
            let warned = docs.warns.iter().any(|(n, _)| *n == i + 1);
            let vectorcraft_inspector::EditCommand::ReplaceText { before_text, after_text, .. } = &rec.command;
            ui.label(RichText::new(format!("{}", i + 1)).color(fg));
            ui.add(egui::Label::new(RichText::new(before_text.replace('\n', " / ")).color(fg)).wrap());
            ui.label(RichText::new("→").color(sub));
            let after_str = if warned {
                format!("{} ⚠", after_text.replace('\n', " / "))
            } else {
                after_text.replace('\n', " / ")
            };
            ui.add(egui::Label::new(RichText::new(after_str).color(if warned { red } else { fg }).strong()).wrap());
            ui.end_row();
        }
    });

    if ui.button("마지막 수정 되돌리기").clicked() {
        match app.run("edit.undo", json!({})) {
            Ok(_) => {
                if let Some(d) = app.ui.inspector.edit.docs.get_mut(&uid) {
                    let n = d.log.records().len();
                    d.log.pop();
                    d.warns.retain(|(i, _)| *i != n);
                    d.saved = None;
                }
                app.ui.inspector.edit.found = None;
            }
            Err(e) => app.status(e),
        }
    }
}

fn save_section(app: &mut VectorcraftApp, ui: &mut Ui, uid: u64, doc_path: Option<&str>) {
    let (fg, sub, red) = high_contrast_colors(ui);
    label_with_info(
        ui,
        "_수정 새 파일로 저장",
        "원본 파일은 절대 건드리지 않고 원래 폴더에 '_수정.ai' 또는 '_수정.pdf'로 저장합니다(.vectorcraft 파일에서도 저장 가능).",
    );
    let Some(path) = doc_path else {
        ui.label(RichText::new("파일에서 연 문서만 '_수정' 새 파일로 바로 저장할 수 있습니다.").color(sub));
        return;
    };
    let is_vc = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "vectorcraft" | "drawcraft" | "vctemplate" | "svg"));
    if is_vc {
        ui.horizontal(|ui| {
            ui.label(RichText::new("저장 형식:").color(fg));
            ui.radio_value(&mut app.ui.inspector.edit.preferred_ext, SaveExtChoice::Ai, RichText::new(".ai").color(fg));
            ui.radio_value(&mut app.ui.inspector.edit.preferred_ext, SaveExtChoice::Pdf, RichText::new(".pdf").color(fg));
        });
    }
    let pref_ext = app.ui.inspector.edit.preferred_ext.as_str();
    let target = match edited_path_as(Path::new(path), pref_ext, &|p| p.exists()) {
        Ok(t) => t,
        Err(e) => {
            ui.label(RichText::new(e).color(red));
            return;
        }
    };
    let target_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let edits = app.ui.inspector.edit.docs.get(&uid).cloned().unwrap_or_default();
    let has_edits = !edits.log.is_empty();
    let blocked = !edits.warns.is_empty() && !edits.save_confirmed;
    if !edits.warns.is_empty() {
        ui.label(RichText::new("⚠ 경고가 있는 수정이 있습니다:").color(red).strong());
        for (n, w) in &edits.warns {
            ui.label(RichText::new(format!("  {n}번 수정: {w}")).color(red));
        }
        if !edits.save_confirmed
            && ui.button("경고를 확인했습니다").clicked()
            && let Some(d) = app.ui.inspector.edit.docs.get_mut(&uid)
        {
            d.save_confirmed = true;
        }
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has_edits && !blocked, egui::Button::new(RichText::new(format!("새 파일로 저장: {target_name}")).strong()))
            .clicked()
        {
            save_new(app, uid, path, &target);
        }
        if ui.add_enabled(has_edits, egui::Button::new("수정 목록 PDF 내보내기")).clicked() {
            let r = export_log_pdf(app, uid, Path::new(path));
            app.ui.inspector.edit.message = Some(match r {
                Ok(p) => (false, format!("수정 목록을 내보냈습니다: {p}")),
                Err(e) => (true, e),
            });
        }
    });
    if let Some(s) = &edits.saved {
        ui.label(RichText::new(format!("저장 완료: {}", s.path)).color(fg).strong());
        if let Some(e) = &s.verify_error {
            ui.label(RichText::new(format!("저장 후 자동 대조 생략/실패: {e}")).color(red));
        } else if s.problems.is_empty() {
            ui.label(RichText::new("✓ 검사 통과: 레이어·색상 모드·문서 크기가 원본과 같습니다.").color(fg));
        } else {
            for p in &s.problems {
                ui.label(RichText::new(format!("⚠ {p}")).color(red));
            }
        }
    }
}

fn save_new(app: &mut VectorcraftApp, uid: u64, original: &str, target: &Path) {
    if target == Path::new(original) {
        app.ui.inspector.edit.message = Some((true, "원본을 덮어쓸 수 없습니다.".into()));
        return;
    }
    let format = target.extension().and_then(|e| e.to_str()).unwrap_or("pdf").to_lowercase();
    let target_str = target.to_string_lossy().into_owned();
    if let Err(e) = app.run("document.export", json!({ "path": target_str, "format": format })) {
        app.ui.inspector.edit.message = Some((true, format!("저장하지 못했습니다: {e}")));
        return;
    }
    let (problems, verify_error) = match verify(original, &target_str) {
        Ok(p) => (p, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let saved = Saved { path: target_str, problems, verify_error };
    app.ui.inspector.edit.message = Some((false, "새 파일로 저장했습니다.".into()));
    if let Some(d) = app.ui.inspector.edit.docs.get_mut(&uid) {
        d.saved = Some(saved);
    }
}

fn verify(original: &str, saved: &str) -> Result<Vec<String>, String> {
    let a = open_scratch(original)?;
    let b = open_scratch(saved)?;
    let fa = Fingerprint::of(&snapshot(a.doc().map_err(|e| e.to_string())?));
    let fb = Fingerprint::of(&snapshot(b.doc().map_err(|e| e.to_string())?));
    Ok(verify_saved(&fa, &fb))
}

fn export_log_pdf(app: &mut VectorcraftApp, uid: u64, original: &Path) -> Result<String, String> {
    let docs = app.ui.inspector.edit.docs.get(&uid).ok_or("수정 목록이 비어 있습니다.")?;
    let name = original.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut text = format!("수정 목록 — {name}\n\n");
    for (i, l) in docs.log.lines().iter().enumerate() {
        text.push_str(l);
        text.push('\n');
        for (n, w) in &docs.warns {
            if *n == i + 1 {
                text.push_str(&format!("   ⚠ {w}\n"));
            }
        }
    }
    let when = docs.log.records().last().map(|r| r.timestamp_utc.clone()).unwrap_or_default();
    text.push_str(&format!("\n마지막 수정: {when}\n"));
    let stem = original.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let out = original.with_file_name(format!("{stem}_수정목록.pdf"));
    let lines = text.lines().count() as f64;
    let mut s = vectorcraft_engine::Session::new();
    s.execute("file.new", &json!({ "width": 595, "height": (60.0 + lines * 16.0).max(842.0) })).map_err(|e| e.to_string())?;
    let db = vectorcraft_text::FontDb::global();
    let font = ["Pretendard", "Malgun Gothic", "맑은 고딕", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic"].iter().find_map(|f| db.find_family(f));
    let mut p = json!({ "x": 40, "y": 50, "text": text, "size": 10, "area": { "width": 515, "height": lines * 16.0 + 20.0 } });
    if let (Some(o), Some(f)) = (p.as_object_mut(), font) {
        o.insert("font".into(), json!(f));
    }
    s.execute("text.create", &p).map_err(|e| e.to_string())?;
    let out_str = out.to_string_lossy().into_owned();
    s.execute("document.export", &json!({ "path": out_str, "format": "pdf" })).map_err(|e| e.to_string())?;
    Ok(out_str)
}