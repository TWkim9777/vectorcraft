//! 라벨 검수 패널 › 글자 고치기의 "윤곽선 글자 바꾸기" 칸.
//!
//! 고른 윤곽선을 읽어(가능하면 윈도우 글자 인식으로) 입력칸을 채우고, PC에 있는 글꼴을 골라 원래 모양과 새 글자를 나란히 본 뒤
//! `text.fromOutlines`로 바꾼다. 글자 인식은 도와줄 뿐이다: 없거나 틀려도 직접 입력해서 끝까지 할 수 있다.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

use craft::ui::contract::{Bind, Entry, Show as _};
use craft::ui::pickers::Select;
use craft::ui::primitives::{ColorRange, RangeInk};
use craft_geom::Rect;
use egui::{Color32, RichText, Ui};
use serde_json::json;
use vectorcraft_doc::{Document, NodeId, NodeKind};
use vectorcraft_engine::cmd::outline_text::{OutlineError, Outlines, WidthFit, text_lines};
use vectorcraft_text::FontDb;

use super::reading::{Mark, combine, keep_marks};
use super::{high_contrast_colors, label_with_info, pointer_held, render_doc_region_rgba, wide_field};
use crate::VectorcraftApp;
use crate::services::{InkPicture, ReadLine, ReadTextError};

/// 이보다 많은 조각을 고르면 글자가 아니라 라벨 전체를 고른 것으로 보고 읽지 않는다.
const MAX_SHAPES: usize = 3000;
/// 글자 인식에 넘기는 그림에서 글자 한 줄의 높이(픽셀)와, 그림 한 변의 상한. 같은 글자도 크기에 따라 다르게 읽히므로 여러 크기로
/// 읽어 견준다. 첫 크기가 기준이다.
const READ_LINES_PX: [f64; 3] = [64.0, 44.0, 92.0];
const READ_SIDE_PX: u32 = 5000;
/// 미리 보기 그림 한 장의 최대 높이(화면 점).
const PREVIEW_HEIGHT: f32 = 170.0;
/// 처음 쓸 때 고르는 글꼴: 앞에서부터 PC에 있는 것.
const FIRST_FONTS: &[&str] = &["Pretendard", "맑은 고딕", "Malgun Gothic", "Noto Sans KR", "Noto Sans CJK KR", "나눔고딕", "NanumGothic"];

#[derive(Clone, Debug, Default)]
pub struct State {
    /// 고른 것이 바뀌었는지 가르는 열쇠: 문서와 고른 개체.
    picked: Option<(u64, Vec<NodeId>)>,
    /// `read`를 만든 문서 내용(Arc 주소)과 방향.
    read_of: Option<(usize, u16)>,
    read: Option<Arc<Result<Outlines, OutlineError>>>,
    /// 사용자가 더 돌린 각도: 0, 90, 180, 270.
    turn: u16,
    text: String,
    /// 글자 인식이 고쳤거나 의심스러운 자리.
    marks: Vec<Mark>,
    /// 사용자가 입력칸을 건드렸다: 늦게 끝난 글자 인식이 덮어쓰지 않는다.
    typed: bool,
    reading: Option<Reading>,
    note: Option<Note>,
    font: Option<(String, String)>,
    fit: WidthFit,
    preview: Option<Preview>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// 글자 인식이 채웠다.
    Read,
    /// 읽은 글자가 없다.
    Nothing,
    /// 한국어 글자 인식이 이 PC에 없다.
    NoKorean,
    Failed,
}

#[derive(Clone, Debug)]
struct Reading(Arc<Mutex<Receiver<Result<(String, Vec<Mark>), ReadTextError>>>>);

#[derive(Clone, PartialEq, Debug)]
struct PreviewKey {
    lines: Vec<String>,
    font: (String, String),
    fit: WidthFit,
    read_of: Option<(usize, u16)>,
    width_px: u32,
}

/// 화면에 올린 그림 한 장.
#[derive(Clone)]
struct Shown(egui::TextureHandle);

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Shown").field(&self.0.size()).finish()
    }
}

#[derive(Clone, Debug)]
struct Preview {
    key: PreviewKey,
    before: Option<Shown>,
    after: Result<After, String>,
}

#[derive(Clone, Debug)]
struct After {
    picture: Option<Shown>,
    /// 글꼴이 주는 폭 ÷ 원래 폭, 줄마다.
    width_ratios: Vec<f64>,
    mixed_colors: bool,
    /// 고른 글꼴에 없는 글자.
    missing: Vec<char>,
}

/// 고른 윤곽선이 있을 때 그리는 칸. 바꾸면 (새 글자의 첫 번호, 바꾼 글)을 돌려준다.
pub fn show(app: &mut VectorcraftApp, ui: &mut Ui) -> Option<(u64, String)> {
    let (fg, sub, red) = high_contrast_colors(ui);
    label_with_info(
        ui,
        "윤곽선 글자 바꾸기",
        "원래 글꼴이 PC에 없어도 됩니다. 글자를 확인하고 글꼴을 고르면 같은 자리·기울기·글자 높이·색으로 바꿉니다. 원래 윤곽선은 지우지 않고 숨겨 두며, 실행 취소 한 번으로 돌아갑니다. 세로쓰기는 지원하지 않습니다.",
    );
    refresh(app, ui.ctx());
    poll(app);
    let Some(read) = app.ui.inspector.edit.outline.read.clone() else { return None };
    let outlines = match &*read {
        Ok(o) if o.contour_count() <= MAX_SHAPES => o,
        Ok(_) | Err(OutlineError::TooMany) => {
            ui.label(RichText::new("너무 많이 골랐습니다. 바꿀 글자만 골라 주세요.").color(red).strong());
            return None;
        }
        Err(_) => {
            ui.label(RichText::new("고른 것 가운데 윤곽선 글자가 없습니다.").color(sub));
            return None;
        }
    };

    text_field(app, ui, outlines);
    let (family, style) = font_fields(app, ui)?;
    width_fields(app, ui);

    let lines = text_lines(&app.ui.inspector.edit.outline.text);
    let width_px = (ui.available_width() * ui.ctx().pixels_per_point()).round().clamp(120.0, 1600.0) as u32;
    let state = &app.ui.inspector.edit.outline;
    let key = PreviewKey { lines: lines.clone(), font: (family.clone(), style.clone()), fit: state.fit, read_of: state.read_of, width_px };
    if state.preview.as_ref().is_none_or(|p| p.key != key) {
        let system_layout = app.session.active().is_some_and(|st| st.doc.setup.system_layout);
        let made = preview(ui.ctx(), outlines, key, system_layout);
        app.ui.inspector.edit.outline.preview = Some(made);
    }
    let shown = app.ui.inspector.edit.outline.preview.clone()?;
    picture(ui, "원래 모양", shown.before.as_ref());
    let mut ready = false;
    match &shown.after {
        Ok(after) => {
            picture(ui, "새 글자", after.picture.as_ref());
            ready = true;
            if let Some(line) = width_note(&after.width_ratios, shown.key.fit) {
                ui.label(RichText::new(line).color(fg));
            }
            if !after.missing.is_empty() {
                let list = after.missing.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(" ");
                ui.label(RichText::new(format!("⚠ {list} — 고른 글꼴에 없는 글자라 다른 글꼴로 그려집니다.")).color(red).strong());
            }
            if after.mixed_colors {
                ui.label(RichText::new("⚠ 한 줄에 색이 둘 이상입니다. 가장 넓은 색 하나로 들어갑니다.").color(red).strong());
            }
        }
        Err(why) if !lines.is_empty() => {
            ui.label(RichText::new(format!("⚠ {why}")).color(red).strong());
        }
        Err(_) => {}
    }
    if outlines.left_out() > 0 {
        ui.label(RichText::new(format!("글자를 둘러싼 바탕·테두리 {}개는 그대로 둡니다.", outlines.left_out())).color(sub));
    }
    ui.label(RichText::new("글꼴이 원래와 다를 수 있습니다. 법정 문구는 위 두 모양을 글자마다 비교하세요.").color(fg));

    let busy = app.ui.inspector.edit.outline.reading.is_some() && !app.ui.inspector.edit.outline.typed;
    if ui.add_enabled(ready && !busy, egui::Button::new(RichText::new("글자로 바꾸기").strong())).clicked() {
        return replace(app, &lines, &family, &style);
    }
    None
}

/// 고른 것·문서·방향이 바뀌었으면 윤곽선을 다시 읽는다. 고른 것이 바뀌었으면 입력칸을 비우고 글자 인식을 시작한다.
fn refresh(app: &mut VectorcraftApp, ctx: &egui::Context) {
    let Some(st) = app.session.active() else { return };
    let picked = (st.uid, st.selection.objects.clone());
    let state = &mut app.ui.inspector.edit.outline;
    let same = state.picked.as_ref() == Some(&picked);
    // 끌어서 옮기거나 고르는 동안에는 이전 결과를 그대로 쓴다.
    if state.read.is_some() && pointer_held(ctx) {
        return;
    }
    let read_of = (Arc::as_ptr(&st.doc) as usize, state.turn);
    if !same {
        *state = State { picked: Some(picked), font: state.font.take(), fit: state.fit, ..Default::default() };
    } else if state.read_of == Some(read_of) {
        return;
    }
    state.read_of = Some((read_of.0, state.turn));
    state.read = Some(Arc::new(Outlines::of(&st.doc, &vectorcraft_engine::cmd::outline_text::selected(st), f64::from(state.turn))));
    if !same {
        start_reading(app, ctx);
    }
}

/// 글자 인식을 따로 만든 스레드에서 시작한다. 글자 인식이 없는 곳(윈도우가 아닌 곳)이면 아무것도 하지 않는다.
fn start_reading(app: &mut VectorcraftApp, ctx: &egui::Context) {
    let Some(read_text) = app.services.read_text.clone() else { return };
    let state = &mut app.ui.inspector.edit.outline;
    let Some(Ok(outlines)) = state.read.as_deref() else { return };
    if outlines.contour_count() > MAX_SHAPES {
        return;
    }
    let (doc, boxes) = (outlines.picture(), outlines.line_boxes());
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new().name("vectorcraft-read-text".into()).spawn(move || {
        let region = read_region(&boxes);
        let read_at = |line_px: f64| {
            let scale = std::cell::Cell::new(1.0);
            let draw = |max: u32| {
                let s = read_scale(&boxes, region, line_px, max.min(READ_SIDE_PX));
                scale.set(s);
                ink_picture(&doc, region, s)
            };
            let found = vectorcraft_engine::guard::catch_panic(|| read_text(&draw)).unwrap_or_else(|e| Err(ReadTextError::Failed(e)));
            found.map(|lines| {
                let bands: Vec<(f64, f64)> =
                    boxes.iter().map(|b| ((b.y0 - region.y0) * scale.get(), (b.y1 - region.y0) * scale.get())).collect();
                join_lines(&bands, lines)
            })
        };
        let [first, others @ ..] = READ_LINES_PX;
        let text = read_at(first).map(|lines| {
            // 견주어 볼 나머지 읽기는 실패해도 첫 읽기로 간다. 줄 수가 다르면 같은 줄끼리 견줄 수 없으므로 뺀다.
            let rows = lines.len();
            let mut readings = vec![lines];
            readings.extend(others.iter().filter_map(|px| read_at(*px).ok()).filter(|l| l.len() == rows));
            combine(&readings)
        });
        // 그사이 앱이 끝났으면 받을 곳이 없다.
        let _ = tx.send(text);
        ctx.request_repaint();
    });
    if spawned.is_ok() {
        state.reading = Some(Reading(Arc::new(Mutex::new(rx))));
        state.typed = false;
        state.note = None;
    }
}

/// 끝난 글자 인식의 결과를 입력칸에 넣는다.
fn poll(app: &mut VectorcraftApp) {
    let state = &mut app.ui.inspector.edit.outline;
    let Some(reading) = &state.reading else { return };
    let done = match reading.0.lock().unwrap_or_else(PoisonError::into_inner).try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(ReadTextError::Failed(String::new())),
        Ok(done) => done,
    };
    state.reading = None;
    if state.typed {
        return;
    }
    state.note = Some(match done {
        Ok((text, _)) if text.trim().is_empty() => Note::Nothing,
        Ok((text, marks)) => {
            state.text = text;
            state.marks = marks;
            Note::Read
        }
        Err(ReadTextError::NoKorean) => Note::NoKorean,
        Err(ReadTextError::Failed(_)) => Note::Failed,
    });
}

fn text_field(app: &mut VectorcraftApp, ui: &mut Ui, outlines: &Outlines) {
    let (_, sub, red) = high_contrast_colors(ui);
    let can_read = app.services.read_text.is_some();
    let state = &mut app.ui.inspector.edit.outline;
    let rows = outlines.line_count().clamp(1, 6);
    let hint = if rows > 1 { format!("보이는 글자를 {rows}줄로 입력하세요") } else { "보이는 글자를 입력하세요".into() };
    let before = state.text.clone();
    let inks: Vec<ColorRange> =
        state.marks.iter().map(|m| ColorRange::new(m.range.clone(), if m.was.is_some() { RangeInk::Warn } else { RangeInk::Bad })).collect();
    let shown = before.clone();
    wide_field("윤곽선에서 읽은 글자", &mut state.text, rows)
        .edit_target(state.picked.clone())
        .placeholder(hint)
        // 한 번 치면 그 글에 맞춘 색은 다음 화면에 다시 맞춘다.
        .color_ranges(move |text| if text == shown { inks.clone() } else { Vec::new() })
        .show(ui);
    if state.text != before {
        state.typed = true;
        keep_marks(&mut state.marks, &before, &state.text);
        ui.ctx().request_repaint();
    }
    marks_line(ui, &state.text, &state.marks);
    let mut again = false;
    let mut turned = false;
    ui.horizontal_wrapped(|ui| {
        if state.reading.is_some() {
            ui.add(egui::Spinner::new().size(14.0));
            ui.label(RichText::new("글자를 읽는 중…").color(sub));
        } else if can_read {
            again = ui.button("다시 읽기").on_hover_text("윈도우 글자 인식으로 다시 읽어 입력칸을 새로 채웁니다.").clicked();
        }
        turned = ui.button("90° 돌리기").on_hover_text("아래 '원래 모양'이 눕거나 뒤집혀 보이면 바로 설 때까지 누르세요.").clicked();
        match state.note {
            Some(Note::Read) if !state.typed => {
                ui.label(RichText::new("자동으로 읽은 글자입니다. 틀린 곳이 없는지 보세요.").color(red).strong());
            }
            Some(Note::Nothing | Note::Failed) => {
                ui.label(RichText::new("글자를 읽지 못했습니다. 직접 입력하세요.").color(red).strong());
            }
            Some(Note::NoKorean) => {
                ui.label(RichText::new("이 PC에 한국어 글자 인식이 없습니다. 직접 입력하세요.").color(red).strong());
                ui.label(RichText::new("ⓘ").color(sub)).on_hover_text(
                    "윈도우 설정 › 시간 및 언어 › 언어 및 지역 › 한국어 › 언어 옵션에서 '광학 문자 인식'을 설치하면 다음부터 자동으로 읽습니다.",
                );
            }
            _ => {}
        }
    });
    if turned {
        state.turn = (state.turn + 90) % 360;
        state.read_of = None;
        ui.ctx().request_repaint();
    }
    if again || (turned && !state.typed && can_read) {
        state.typed = false;
        state.text.clear();
        state.marks.clear();
        if turned {
            refresh(app, ui.ctx());
        }
        start_reading(app, ui.ctx());
    }
}

/// 고친 글자와 의심스러운 글자가 몇 곳인지 한 줄로 알리고, 하나하나는 ⓘ에 올리면 보인다.
fn marks_line(ui: &mut Ui, text: &str, marks: &[Mark]) {
    if marks.is_empty() {
        return;
    }
    let (_, sub, red) = high_contrast_colors(ui);
    let fixed = marks.iter().filter(|m| m.was.is_some()).count();
    let list = marks
        .iter()
        .filter_map(|m| {
            let now = text.get(m.range.clone())?;
            Some(match (&m.was, m.like) {
                (Some(was), _) => format!("고침: {was} → {now}"),
                (None, Some(like)) => format!("의심: {now} (혹시 {like}?)"),
                (None, None) => format!("의심: {now}"),
            })
        })
        .collect::<Vec<_>>()
        .join("\n");
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("고친 글자 {fixed}곳(주황), 의심 글자 {}곳(빨강)", marks.len() - fixed)).color(red).strong());
        ui.label(RichText::new("ⓘ").color(sub)).on_hover_text(list);
    });
}

/// 글꼴과 굵기. 고르면 다음에도 쓰도록 환경 설정에 남긴다. PC에 쓸 글꼴이 하나도 없으면 None.
fn font_fields(app: &mut VectorcraftApp, ui: &mut Ui) -> Option<(String, String)> {
    let db = FontDb::global();
    if app.ui.inspector.edit.outline.font.is_none() {
        app.ui.inspector.edit.outline.font = first_font(app, db);
    }
    let (mut family, mut style) = app.ui.inspector.edit.outline.font.clone()?;
    let before = (family.clone(), style.clone());
    if let Some((picked, picked_style)) = crate::font_menu::pick_family(app, ui, "글꼴", &family, app_text(app).as_deref()) {
        style = picked_style.or_else(|| same_style(db, &picked, &style)).unwrap_or_else(|| "Regular".into());
        family = picked;
    }
    let entries: Vec<Entry<String>> = db.styles(&family).iter().map(|s| Entry::new(s.clone(), s.clone())).collect();
    if let Some(picked) = Select::new("굵기", Bind::given(style.clone()), &entries).show(ui).events.committed().cloned() {
        style = picked;
    }
    let now = (family, style);
    if now != before {
        for (key, value) in [("inspectorOutlineFont", &now.0), ("inspectorOutlineStyle", &now.1)] {
            if let Err(e) = app.run("prefs.set", json!({ "key": key, "value": value })) {
                app.status(e);
            }
        }
        app.prefs_changed = true;
        app.ui.inspector.edit.outline.font = Some(now.clone());
    }
    Some(now)
}

/// 글꼴 목록의 견본으로 보일 글: 입력칸의 첫 줄.
fn app_text(app: &VectorcraftApp) -> Option<String> {
    text_lines(&app.ui.inspector.edit.outline.text).into_iter().next().map(|l| l.chars().take(24).collect())
}

/// `family`에 `style`이 있으면 그것, 없으면 가장 가까운 것.
fn same_style(db: &FontDb, family: &str, style: &str) -> Option<String> {
    let styles = db.styles(family);
    styles.iter().find(|s| *s == style).cloned().or_else(|| db.closest_style(family)).or_else(|| styles.first().cloned())
}

/// 마지막에 쓴 글꼴, 문서의 살아 있는 한글이 쓰는 글꼴, 흔한 한글 글꼴 차례로 이 PC에 있는 것.
fn first_font(app: &VectorcraftApp, db: &FontDb) -> Option<(String, String)> {
    let prefs = &app.session.prefs;
    let mut wanted = vec![(prefs.inspector_outline_font.clone(), prefs.inspector_outline_style.clone())];
    if let Some(st) = app.session.active() {
        st.doc.walk(|n| {
            if let NodeKind::Text(t) = &n.kind {
                let hangul = t.runs.iter().filter(|r| r.text.chars().any(|c| ('가'..='힣').contains(&c)));
                wanted.extend(hangul.take(1).map(|r| (r.style.font_family.clone(), r.style.font_style.clone())));
            }
        });
    }
    wanted.extend(FIRST_FONTS.iter().map(|f| ((*f).to_owned(), "Regular".to_owned())));
    wanted
        .into_iter()
        .filter(|(f, _)| !f.is_empty())
        .find_map(|(f, s)| {
            let family = db.find_family(&f)?;
            let style = same_style(db, &family, &s)?;
            Some((family, style))
        })
        .or_else(|| {
            let family = db.families().into_iter().next()?;
            let style = same_style(db, &family, "Regular")?;
            Some((family, style))
        })
}

fn width_fields(app: &mut VectorcraftApp, ui: &mut Ui) {
    let (fg, _, _) = high_contrast_colors(ui);
    let fit = &mut app.ui.inspector.edit.outline.fit;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("폭:").color(fg));
        for (value, label, tip) in [
            (WidthFit::Natural, "글꼴 그대로", "글자 높이만 맞추고 폭은 글꼴이 주는 대로 둡니다."),
            (WidthFit::Scale, "가로 비율로 맞추기", "원래 폭과 같아지도록 글자를 좁히거나 넓힙니다."),
            (WidthFit::Tracking, "자간으로 맞추기", "글자 모양은 그대로 두고 글자 사이를 좁히거나 넓혀 원래 폭에 맞춥니다."),
        ] {
            ui.radio_value(fit, value, RichText::new(label).color(fg)).on_hover_text(tip);
        }
    });
}

/// 폭이 원래와 2% 넘게 다르면 알리는 한 줄.
fn width_note(ratios: &[f64], fit: WidthFit) -> Option<String> {
    let far = ratios.iter().copied().max_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs())).filter(|r| (r - 1.0).abs() > 0.02)?;
    let by = ((far - 1.0).abs() * 100.0).round();
    let than = if far > 1.0 { "넓습니다" } else { "좁습니다" };
    Some(match fit {
        WidthFit::Natural => format!("새 글자가 원래보다 {by}% {than}."),
        WidthFit::Scale => format!("고른 글꼴은 원래보다 {by}% {than}. 가로 비율로 맞췄습니다."),
        WidthFit::Tracking => format!("고른 글꼴은 원래보다 {by}% {than}. 자간으로 맞췄습니다."),
    })
}

fn replace(app: &mut VectorcraftApp, lines: &[String], family: &str, style: &str) -> Option<(u64, String)> {
    let state = &app.ui.inspector.edit.outline;
    let text = lines.join("\n");
    let params = json!({
        "text": text,
        "font": family,
        "style": style,
        "fit": state.fit.key(),
        "turn": state.turn,
        "hiddenName": "원래 윤곽선(숨김)",
    });
    match app.run("text.fromOutlines", params) {
        Ok(done) => {
            // 새 글자가 골라졌다: 다음에 윤곽선을 고르면 처음부터.
            let state = &mut app.ui.inspector.edit.outline;
            *state = State { font: state.font.take(), fit: state.fit, ..Default::default() };
            Some((done.pointer("/ids/0").and_then(serde_json::Value::as_u64).unwrap_or_default(), text))
        }
        Err(e) => {
            app.ui.inspector.edit.message = Some((true, format!("글자로 바꾸지 못했습니다: {e}")));
            None
        }
    }
}

// ---------------------------------------------------------------- 그림

/// 흰 바탕에 놓은 그림 한 장과 그 이름.
fn picture(ui: &mut Ui, title: &str, tex: Option<&Shown>) {
    let (_, sub, _) = high_contrast_colors(ui);
    let Some(Shown(tex)) = tex else { return };
    ui.label(RichText::new(title).color(sub).strong());
    let size = tex.size_vec2() / ui.ctx().pixels_per_point();
    let by = (ui.available_width() / size.x).min(PREVIEW_HEIGHT / size.y).min(1.0);
    let image = egui::Image::new((tex.id(), size * by)).alt_text(title.to_owned());
    egui::Frame::new().fill(Color32::WHITE).stroke((1.0, sub)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(image);
    });
}

fn preview(ctx: &egui::Context, outlines: &Outlines, key: PreviewKey, system_layout: bool) -> Preview {
    let made = if key.lines.is_empty() {
        Err(String::new())
    } else {
        outlines.set(&key.lines, &key.font.0, &key.font.1, key.fit, system_layout).map_err(|e| explain(&e))
    };
    // 두 그림은 같은 자리를 같은 배율로 그려야 글자끼리 견줄 수 있다.
    let was = outlines.bounds();
    let drawn = made.as_ref().ok().map(|lines| outlines.picture_of(lines));
    let now = drawn.as_ref().and_then(|d| d.layers.iter().filter_map(|l| l.visual_bounds()).reduce(|a, b| a.union(b)));
    let all = now.map_or(was, |n| was.union(n));
    let line = was.height() / outlines.line_count().max(1) as f64;
    let region = all.inflate(line * 0.15, line * 0.15);
    let high = f64::from(PREVIEW_HEIGHT * ctx.pixels_per_point());
    let scale = (f64::from(key.width_px) / region.width()).min(high / region.height());
    let texture = |name: &str, doc: &Document| {
        let img = render_doc_region_rgba(doc, region, scale * 72.0).ok()?;
        let size = [img.width() as usize, img.height() as usize];
        Some(Shown(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)))
    };
    let db = FontDb::global();
    let face = db.face(&key.font.0, &key.font.1);
    let after = made.map(|lines| {
        let mut missing: Vec<char> =
            key.lines.iter().flat_map(|l| l.chars()).filter(|c| face.as_ref().is_some_and(|f| !c.is_whitespace() && !f.covers(*c))).collect();
        missing.sort_unstable();
        missing.dedup();
        After {
            picture: drawn.as_ref().and_then(|d| texture("inspector-outline-after", d)),
            width_ratios: lines.iter().map(|l| l.width_ratio).collect(),
            mixed_colors: lines.iter().any(|l| l.mixed_colors),
            missing,
        }
    });
    Preview { before: texture("inspector-outline-before", &outlines.picture()), after, key }
}

fn explain(e: &OutlineError) -> String {
    match e {
        OutlineError::NoOutlines => "고른 것 가운데 윤곽선 글자가 없습니다.".into(),
        OutlineError::TooMany => "너무 많이 골랐습니다. 바꿀 글자만 골라 주세요.".into(),
        OutlineError::Lines { outlines, text } => format!("윤곽선은 {outlines}줄인데 입력은 {text}줄입니다. 줄을 맞춰 주세요."),
        OutlineError::NoInk { text, .. } => format!("고른 글꼴로는 '{text}'이(가) 그려지지 않습니다. 다른 글꼴을 골라 주세요."),
    }
}

/// 글자 인식에 넘길 자리: 윤곽선 둘레에 여백을 둔다(가장자리에 붙은 글자는 잘 못 읽는다).
fn read_region(boxes: &[Rect]) -> Rect {
    let all = boxes.iter().copied().reduce(|a, b| a.union(b)).unwrap_or_default();
    let line = line_height(boxes);
    all.inflate(line, line)
}

fn line_height(boxes: &[Rect]) -> f64 {
    boxes.iter().map(Rect::height).fold(0.0, f64::max).max(1e-3)
}

/// 문서 1pt가 그림 몇 픽셀인지: 한 줄이 `line_px` 픽셀이 되게 하되 그림이 `max`를 넘지 않게.
fn read_scale(boxes: &[Rect], region: Rect, line_px: f64, max: u32) -> f64 {
    (line_px / line_height(boxes)).min(f64::from(max.max(64) - 2) / region.width().max(region.height()).max(1e-6))
}

fn ink_picture(doc: &Document, region: Rect, scale: f64) -> Option<InkPicture> {
    let img = render_doc_region_rgba(doc, region, scale * 72.0).ok()?;
    let gray = image::DynamicImage::ImageRgba8(img).to_luma8();
    Some(InkPicture { width: gray.width(), height: gray.height(), gray: gray.into_raw() })
}

/// 글자 인식이 준 줄들을 윤곽선의 줄(`bands`: 위·아래 픽셀)에 맞춰 잇는다. 글자 인식은 낱말 사이가 넓으면 한 줄을 둘로 나누므로,
/// 세로로 같은 줄에 놓인 것은 왼쪽부터 빈칸으로 붙인다. 윤곽선의 줄마다 하나씩 돌려주고, 읽지 못한 줄은 빈 글이다.
fn join_lines(bands: &[(f64, f64)], lines: Vec<ReadLine>) -> Vec<String> {
    let mut rows: Vec<Vec<ReadLine>> = vec![Vec::new(); bands.len().max(1)];
    let single = bands.len() <= 1;
    for l in lines {
        let middle = f64::from(l.rect[1] + l.rect[3]) * 0.5;
        let away = |(top, bottom): &(f64, f64)| (top - middle).max(middle - bottom).max(0.0);
        let row = bands.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1))).map_or(0, |(k, _)| k);
        if let Some(r) = rows.get_mut(row) {
            r.push(l);
        }
    }
    // 윤곽선 쪽에서 줄을 못 나눴는데(줄끼리 닿은 글) 글자 인식은 위아래로 나눴으면 그 줄 나눔을 따른다.
    if single && let Some(all) = rows.pop() {
        rows = stacked(all);
    }
    rows.into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
            row.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// 세로로 절반 넘게 겹치는 것끼리 한 줄로 묶는다, 위에서 아래로.
fn stacked(mut lines: Vec<ReadLine>) -> Vec<Vec<ReadLine>> {
    lines.sort_by(|a, b| (a.rect[1] + a.rect[3]).total_cmp(&(b.rect[1] + b.rect[3])));
    let mut rows: Vec<Vec<ReadLine>> = Vec::new();
    for l in lines {
        let height = |r: &[f32; 4]| r[3] - r[1];
        let same = rows.last().and_then(|r| r.first()).is_some_and(|f| {
            let over = f.rect[3].min(l.rect[3]) - f.rect[1].max(l.rect[1]);
            over > 0.5 * height(&f.rect).min(height(&l.rect))
        });
        match rows.last_mut() {
            Some(row) if same => row.push(l),
            _ => rows.push(vec![l]),
        }
    }
    rows
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
