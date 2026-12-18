//! 라벨 검수 패널의 "글자 수정" 탭.
//!
//! - 살아 있는(아웃라인 안 된) 글자만 고친다. 윤곽선·도형을 고르면 `윤곽선이라 수정 불가`를 알린다.
//! - 고치는 일은 엔진 명령 `text.editRange`가 한다. 바뀐 부분만 바꿔 넣으므로 나머지 글자의
//!   글꼴·크기·자간·색은 그대로다.
//! - 글꼴이 이 PC에 없거나 글꼴에 없는 글자를 넣으면, 고치기 전에 어떤 글자인지 보여 주고 확인을 받는다.
//! - 저장은 언제나 `원래이름_수정.ai/.pdf` 새 파일이다 (`document.export`). 원본 경로로는 쓰지 않는다.
//! - 저장한 파일을 다시 열어 레이어·색상 모드·문서 크기가 원본과 같은지 검사한다.

use std::collections::HashMap;
use std::path::Path;

use egui::{RichText, Ui};
use serde_json::json;
use vectorcraft_doc::{Node, NodeId, NodeKind};
use vectorcraft_inspector::edit::{Fingerprint, FoundMatch, chars_outside, edited_path, find_matches, uncovered_chars, verify_saved};
use vectorcraft_inspector::i18n_ko::KoStrings;
use vectorcraft_inspector::{ChangeLog, DocumentSnapshot, InspectableKind};

use super::{RED, open_scratch, selected_node_ids, snapshot};
use crate::VectorcraftApp;

#[derive(Clone, Debug, Default)]
pub struct State {
    find: String,
    replace: String,
    case_sensitive: bool,
    /// 찾기를 한 결과. `None`이면 아직 찾지 않은 것.
    found: Option<Vec<Hit>>,
    /// 선택한 글자를 고치는 칸의 초안 (글자 객체 번호, 내용).
    draft: Option<(u64, String)>,
    /// 경고가 있어 확인을 기다리는 수정.
    pending: Option<Pending>,
    docs: HashMap<u64, DocEdits>,
    message: Option<(bool, String)>,
}

#[derive(Clone, Debug)]
struct Hit {
    m: FoundMatch,
    on: bool,
}

#[derive(Clone, Debug, Default)]
struct DocEdits {
    log: ChangeLog,
    /// 수정 목록 번호(1부터)와 그 수정의 경고.
    warns: Vec<(usize, String)>,
    /// 경고가 있는 채로 저장해도 된다고 확인했는가.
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
    /// 바꿀 자리(바이트)와 넣을 글자, 뒤에서부터.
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
    let Some(st) = app.session.active() else { return };
    let uid = st.uid;
    let doc_path = st.path.clone();

    if let Some((is_err, msg)) = app.ui.inspector.edit.message.clone() {
        if is_err {
            ui.colored_label(RED, msg);
        } else {
            ui.label(msg);
        }
    }

    selected_text_section(app, ui, snap);
    ui.separator();
    find_section(app, ui, snap);
    ui.separator();
    pending_section(app, ui);
    log_section(app, ui, uid);
    ui.separator();
    save_section(app, ui, uid, doc_path.as_deref());
}

/// 지금 선택한 것 가운데 살아 있는 글자와, 글자가 아닌 것(윤곽선·도형)을 나눈다.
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
    ui.label(RichText::new("선택한 글자 고치기").strong());
    let (live, other) = selection_kinds(app, snap);
    if live.is_empty() {
        if other > 0 {
            ui.colored_label(RED, KoStrings::EDIT_OUTLINED);
        } else {
            ui.label("캔버스에서 고칠 글자를 하나 선택하세요.");
        }
        app.ui.inspector.edit.draft = None;
        return;
    }
    if other > 0 {
        ui.label(RichText::new("글자가 아닌 선택은 건너뜁니다 (윤곽선이라 수정 불가).").weak());
    }
    if live.len() > 1 {
        ui.label("글자를 하나만 선택하세요.");
        return;
    }
    let (node, content) = live[0];
    let (node_id, content) = (node.node_id, content.to_string());
    let state = &mut app.ui.inspector.edit;
    if state.draft.as_ref().is_none_or(|(id, _)| *id != node_id) {
        state.draft = Some((node_id, content.clone()));
    }
    let Some((_, draft)) = state.draft.as_mut() else { return };
    ui.add(egui::TextEdit::multiline(draft).desired_rows(3).desired_width(f32::INFINITY));
    let changed = *draft != content;
    let draft_text = draft.clone();
    ui.horizontal(|ui| {
        if ui.add_enabled(changed, egui::Button::new("이대로 고치기")).clicked() {
            let planned = plan_whole(app, node_id, &content, &draft_text);
            begin(app, vec![planned]);
        }
        if ui.add_enabled(changed, egui::Button::new("되돌려 놓기")).clicked() {
            app.ui.inspector.edit.draft = Some((node_id, content.clone()));
        }
    });
    ui.label(RichText::new("바뀐 부분만 고치므로 글꼴·크기·자간·색은 그대로 남습니다.").weak());
}

/// `before`에서 `after`로 바뀐 가운데 부분만 바꾸는 계획. 앞뒤로 같은 글자는 건드리지 않는다.
fn plan_whole(app: &VectorcraftApp, node_id: u64, before: &str, after: &str) -> Planned {
    let prefix = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (b_rest, a_rest) = (&before[prefix..], &after[prefix..]);
    let suffix = b_rest.chars().rev().zip(a_rest.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (start, end) = (prefix, before.len() - suffix);
    let insert = after[prefix..after.len() - suffix].to_string();
    let warnings = check_insert(app, node_id, start, before, &insert);
    Planned { node_id, ranges: vec![(start, end, insert)], before_full: before.to_string(), after_full: after.to_string(), warnings }
}

/// 글자 객체에서 `at` 바이트 자리의 글꼴.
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

/// `insert`를 `start` 자리에 넣을 때의 경고: 이 PC에 없는 글꼴, 글꼴에 없는 글자.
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
        out.push(format!("글꼴 '{name}'이(가) 이 PC에 없어 수정한 글자는 대체 글꼴로 그려질 수 있습니다."));
    }
    let bad: Vec<char> = match (&resolved, installed, t.file_fonts.is_some()) {
        // 글꼴이 없고 파일이 글꼴 조각을 들고 있으면, 파일에 이미 있던 글자만 쓸 수 있다.
        (_, false, true) => chars_outside(insert, before_full),
        (Some((face, _)), _, _) => uncovered_chars(insert, &|c| face.covers(c)),
        (None, _, _) => Vec::new(),
    };
    if !bad.is_empty() {
        let list = bad.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(" ");
        let reason = if !installed && t.file_fonts.is_some() { "파일에 들어 있는 글꼴 조각에" } else { "글꼴에" };
        out.push(format!("{list} — {name} {reason} 없는 글자입니다."));
    }
    out
}

fn find_section(app: &mut VectorcraftApp, ui: &mut Ui, snap: &DocumentSnapshot) {
    ui.label(RichText::new("찾아 바꾸기 (파일 전체)").strong());
    let state = &mut app.ui.inspector.edit;
    ui.horizontal(|ui| {
        ui.label("찾을 글자");
        ui.text_edit_singleline(&mut state.find);
    });
    ui.horizontal(|ui| {
        ui.label("바꿀 글자");
        ui.text_edit_singleline(&mut state.replace);
    });
    ui.checkbox(&mut state.case_sensitive, "대소문자 구분");
    let (query, case) = (state.find.clone(), state.case_sensitive);
    if ui.add_enabled(!query.is_empty(), egui::Button::new("모두 찾기")).clicked() {
        let hits = find_matches(snap, &query, case).into_iter().map(|m| Hit { m, on: true }).collect();
        app.ui.inspector.edit.found = Some(hits);
        app.ui.inspector.edit.message = None;
    }
    let Some(hits) = app.ui.inspector.edit.found.as_mut() else { return };
    if hits.is_empty() {
        ui.label("찾은 곳이 없습니다. (윤곽선 처리된 글자는 찾을 수 없습니다.)");
        return;
    }
    ui.label(format!("{}곳을 찾았습니다. 바꿀 곳에 체크하세요.", hits.len()));
    ui.horizontal(|ui| {
        if ui.small_button("모두 선택").clicked() {
            hits.iter_mut().for_each(|h| h.on = true);
        }
        if ui.small_button("모두 해제").clicked() {
            hits.iter_mut().for_each(|h| h.on = false);
        }
    });
    egui::ScrollArea::vertical().id_salt("inspector-hits").max_height(220.0).show(ui, |ui| {
        for (i, h) in hits.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut h.on, "");
                ui.label(RichText::new(format!("{}.", i + 1)).weak());
                ui.label(h.m.before.replace('\n', " "));
                ui.label(RichText::new(h.m.matched.replace('\n', " ")).strong().background_color(egui::Color32::from_rgb(255, 235, 120)).color(egui::Color32::BLACK));
                ui.label(h.m.after.replace('\n', " "));
                ui.label(RichText::new(format!("({} · 대지 {})", h.m.layer_name, h.m.artboard_index + 1)).weak());
            });
        }
    });
    let chosen: Vec<FoundMatch> = hits.iter().filter(|h| h.on).map(|h| h.m.clone()).collect();
    let replace = app.ui.inspector.edit.replace.clone();
    if ui.add_enabled(!chosen.is_empty(), egui::Button::new(format!("고른 {}곳 바꾸기", chosen.len()))).clicked() {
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

/// 경고가 없으면 바로 고치고, 있으면 어떤 글자인지 보여 주고 확인을 기다린다.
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
    let Some(p) = app.ui.inspector.edit.pending.clone() else { return };
    ui.group(|ui| {
        ui.colored_label(RED, "저장 전에 확인하세요 — 아래 글자는 제대로 나오지 않을 수 있습니다.");
        for w in &p.warnings {
            ui.label(RichText::new(w).color(RED));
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
    st.message = Some((false, format!("{done}곳을 고쳤습니다. 수정 목록에 남겼습니다.")));
}

fn log_section(app: &mut VectorcraftApp, ui: &mut Ui, uid: u64) {
    ui.label(RichText::new("수정 목록 (바꾸기 전 → 후)").strong());
    let Some(docs) = app.ui.inspector.edit.docs.get(&uid) else {
        ui.label("아직 고친 곳이 없습니다.");
        return;
    };
    let lines = docs.log.lines();
    if lines.is_empty() {
        ui.label("아직 고친 곳이 없습니다.");
        return;
    }
    for (i, l) in lines.iter().enumerate() {
        let warned = docs.warns.iter().any(|(n, _)| *n == i + 1);
        if warned {
            ui.label(RichText::new(format!("{l}   ⚠ 경고 있음")).color(RED));
        } else {
            ui.label(l);
        }
    }
    let mut undo = false;
    ui.horizontal(|ui| {
        undo = ui.button("마지막 수정 되돌리기").clicked();
    });
    if undo {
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
    ui.label(RichText::new("저장").strong());
    ui.label(RichText::new("원본은 건드리지 않고, 원래 형식의 새 파일로만 저장합니다.").weak());
    let Some(path) = doc_path else {
        ui.label("저장된 파일에서 연 문서만 새 파일로 저장할 수 있습니다.");
        return;
    };
    let target = match edited_path(Path::new(path), &|p| p.exists()) {
        Ok(t) => t,
        Err(e) => {
            ui.colored_label(RED, e);
            return;
        }
    };
    let target_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let edits = app.ui.inspector.edit.docs.get(&uid).cloned().unwrap_or_default();
    let has_edits = !edits.log.is_empty();
    let blocked = !edits.warns.is_empty() && !edits.save_confirmed;
    if !edits.warns.is_empty() {
        ui.colored_label(RED, "경고가 있는 수정이 있습니다. 저장 전에 확인하세요:");
        for (n, w) in &edits.warns {
            ui.label(RichText::new(format!("  {n}번 수정: {w}")).color(RED));
        }
        if !edits.save_confirmed
            && ui.button("경고를 확인했습니다").clicked()
            && let Some(d) = app.ui.inspector.edit.docs.get_mut(&uid)
        {
            d.save_confirmed = true;
        }
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(has_edits && !blocked, egui::Button::new(format!("새 파일로 저장: {target_name}"))).clicked() {
            save_new(app, uid, path, &target);
        }
    });
    if let Some(s) = &edits.saved {
        ui.label(format!("저장했습니다: {}", s.path));
        if let Some(e) = &s.verify_error {
            ui.colored_label(RED, format!("저장한 파일을 다시 열어 검사하지 못했습니다: {e}"));
        } else if s.problems.is_empty() {
            ui.label(RichText::new("검사 결과: 레이어·색상 모드·문서 크기가 원본과 같습니다.").strong());
        } else {
            ui.colored_label(RED, "검사 결과: 원본과 다른 점이 있습니다");
            for p in &s.problems {
                ui.label(RichText::new(format!("  {p}")).color(RED));
            }
        }
    }
    let has_log = !edits.log.is_empty();
    if ui.add_enabled(has_log, egui::Button::new("수정 목록 PDF로 내보내기")).clicked() {
        let r = export_log_pdf(app, uid, Path::new(path));
        app.ui.inspector.edit.message = Some(match r {
            Ok(p) => (false, format!("수정 목록을 내보냈습니다: {p}")),
            Err(e) => (true, e),
        });
    }
}

fn save_new(app: &mut VectorcraftApp, uid: u64, original: &str, target: &Path) {
    // 원본 경로로는 어떤 경우에도 쓰지 않는다.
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

/// 원본과 저장한 파일을 각각 새 작업 공간에서 열어 레이어·색상 모드·문서 크기를 견준다.
fn verify(original: &str, saved: &str) -> Result<Vec<String>, String> {
    let a = open_scratch(original)?;
    let b = open_scratch(saved)?;
    let fa = Fingerprint::of(&snapshot(a.doc().map_err(|e| e.to_string())?));
    let fb = Fingerprint::of(&snapshot(b.doc().map_err(|e| e.to_string())?));
    Ok(verify_saved(&fa, &fb))
}

/// 수정 목록을 한 쪽짜리 PDF로 만든다 (`원래이름_수정목록.pdf`, 원본 옆).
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
    let font = ["Malgun Gothic", "맑은 고딕", "Noto Sans CJK KR", "Noto Sans KR", "Apple SD Gothic Neo", "NanumGothic"].iter().find_map(|f| db.find_family(f));
    let mut p = json!({ "x": 40, "y": 50, "text": text, "size": 10, "area": { "width": 515, "height": lines * 16.0 + 20.0 } });
    if let (Some(o), Some(f)) = (p.as_object_mut(), font) {
        o.insert("font".into(), json!(f));
    }
    s.execute("text.create", &p).map_err(|e| e.to_string())?;
    let out_str = out.to_string_lossy().into_owned();
    s.execute("document.export", &json!({ "path": out_str, "format": "pdf" })).map_err(|e| e.to_string())?;
    Ok(out_str)
}