use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;

use craft::ui::testing::Fixture;
use egui::vec2;
use vectorcraft_engine::Session;

use super::*;

fn line(text: &str, rect: [f32; 4]) -> ReadLine {
    ReadLine { text: text.into(), rect }
}

/// 한 줄을 둘로 나눠 읽은 것은 왼쪽부터 잇고, 윤곽선 쪽에서 줄을 못 나눴으면 글자 인식이 나눈 줄을 따른다.
#[test]
fn read_lines_follow_the_outlines_lines() {
    let bands = [(10.0, 50.0), (80.0, 120.0)];
    let read = vec![line("정제수", [200.0, 82.0, 300.0, 118.0]), line("원재료", [10.0, 12.0, 90.0, 48.0]), line("맥아,", [10.0, 80.0, 90.0, 121.0])];
    assert_eq!(join_lines(&bands, read), ["원재료", "맥아, 정제수"]);
    let touching = vec![line("둘째", [10.0, 52.0, 90.0, 95.0]), line("첫째", [10.0, 10.0, 90.0, 50.0]), line("줄", [100.0, 14.0, 130.0, 49.0])];
    assert_eq!(join_lines(&[(10.0, 95.0)], touching), ["첫째 줄", "둘째"]);
    assert_eq!(join_lines(&bands, vec![]), ["", ""], "읽지 못한 줄도 자리를 지킨다");
}

/// 가짜 문구를 윤곽선으로 바꿔 고른 앱.
fn app(text: &str) -> VectorcraftApp {
    crate::i18n::set_current(crate::i18n::Lang::EN);
    let mut app = VectorcraftApp::new(Session::new(), Default::default());
    app.session.execute("file.new", &json!({"width": 600, "height": 400})).unwrap();
    let made = json!({"x": 40, "y": 100, "text": text, "size": 30, "font": "Source Sans 3"});
    let id = app.session.execute("text.create", &made).unwrap()["id"].as_u64().unwrap();
    app.session.execute("select.set", &json!({"ids": [id]})).unwrap();
    let g = app.session.execute("type.createOutlines", &json!({})).unwrap()["ids"][0].as_u64().unwrap();
    app.session.execute("select.set", &json!({"ids": [g]})).unwrap();
    app.session.prefs.inspector_outline_font = "Source Sans 3".into();
    app.session.prefs.inspector_outline_style = "Bold".into();
    app.ui.inspector.tab = super::super::Tab::Edit;
    app
}

fn shown(app: VectorcraftApp) -> (Rc<RefCell<VectorcraftApp>>, Fixture) {
    let app = Rc::new(RefCell::new(app));
    let drawn = Rc::clone(&app);
    let mut fixture = Fixture::new(move |ui| super::super::show(&mut drawn.borrow_mut(), ui));
    fixture.room(vec2(420.0, 1400.0));
    fixture.settle();
    (app, fixture)
}

fn live_text(app: &VectorcraftApp) -> Vec<String> {
    let mut out = vec![];
    app.session.doc().unwrap().doc.walk(|n| {
        if let NodeKind::Text(t) = &n.kind {
            out.push(t.plain_text());
        }
    });
    out
}

/// 글자 인식이 읽은 글이 입력칸에 들어가고, 단추 한 번으로 바뀌며, 실행 취소 한 번에 돌아온다. 수정 목록에도 한 건 남는다.
#[test]
fn read_text_fills_the_field_and_one_press_replaces_the_outlines() {
    let mut app = app("Fake 330");
    let seen: Arc<Mutex<Option<InkPicture>>> = Arc::default();
    let put = Arc::clone(&seen);
    app.services.read_text = Some(Arc::new(move |draw| {
        let picture = draw(2600).expect("a picture to read");
        let (w, h) = (picture.width as f32, picture.height as f32);
        *put.lock().unwrap() = Some(picture);
        Ok(vec![line("Fake 330", [0.0, h * 0.3, w, h * 0.7])])
    }));
    let before = app.session.doc().unwrap().doc.clone();
    let (app, mut fixture) = shown(app);
    for _ in 0..200 {
        if app.borrow().ui.inspector.edit.outline.note.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        fixture.idle(1);
    }
    let picture = seen.lock().unwrap().clone().expect("the outlines were drawn to be read");
    assert_eq!(picture.gray.len(), (picture.width * picture.height) as usize);
    assert!(picture.gray.contains(&0) && picture.gray.first() == Some(&255), "black letters on white, clear of the edge");
    assert_eq!(app.borrow().ui.inspector.edit.outline.text, "Fake 330");
    fixture.settle();
    let button = fixture.by_label("글자로 바꾸기").expect("the button that replaces");
    fixture.click(&button).settle();
    assert_eq!(live_text(&app.borrow()), ["Fake 330"], "{:?}", app.borrow().ui.inspector.edit.message);
    let mut app = app.borrow_mut();
    assert_eq!(app.ui.inspector.edit.edits(), 1);
    app.session.execute("edit.undo", &json!({})).unwrap();
    assert!(app.session.doc().unwrap().doc == before, "one undo step");
}

/// 글자 인식이 없어도, 한국어가 없다고 해도 직접 입력해서 끝까지 된다. 줄 수가 안 맞으면 까닭을 보이고 단추를 누를 수 없다.
#[test]
fn typing_alone_is_enough() {
    for no_korean in [false, true] {
        let mut app = app("Typed 5");
        if no_korean {
            app.services.read_text = Some(Arc::new(|_| Err(ReadTextError::NoKorean)));
        }
        let (app, mut fixture) = shown(app);
        for _ in 0..100 {
            if app.borrow().ui.inspector.edit.outline.reading.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            fixture.idle(1);
        }
        assert_eq!(app.borrow().ui.inspector.edit.outline.text, "");
        assert_eq!(app.borrow().ui.inspector.edit.outline.note, no_korean.then_some(Note::NoKorean));
        let type_in = |text: &str| {
            let mut app = app.borrow_mut();
            app.ui.inspector.edit.outline.text = text.into();
            app.ui.inspector.edit.outline.typed = true;
        };
        type_in("a\nb\nc\nd\ne\nf\ng\nh\ni");
        fixture.settle();
        assert!(app.borrow().ui.inspector.edit.outline.preview.as_ref().unwrap().after.is_err(), "nine lines in one line of outlines");
        let button = fixture.by_label("글자로 바꾸기").unwrap();
        fixture.click(&button).settle();
        assert!(live_text(&app.borrow()).is_empty());
        type_in("Typed 5");
        fixture.settle();
        let button = fixture.by_label("글자로 바꾸기").unwrap();
        fixture.click(&button).settle();
        assert_eq!(live_text(&app.borrow()), ["Typed 5"]);
    }
}

/// 맞는 글꼴이 없는 되돌리기는 창으로 알리고, 그 단추가 이 칸을 연다.
#[test]
fn a_retype_without_a_matching_font_leads_here() {
    let mut app = crate::testing::windowed(app("x"));
    app.ui.inspector.tab = Default::default();
    crate::retype_runs::refused(&mut app, "Retype: no selected shape matches a glyph of an available font (1 checked)".into());
    assert!(app.dialogs().unwrap().with(|h| h.is_open::<crate::dialogs::confirm::Question>()), "a dialog, not the status bar alone");
    super::super::open_outline_text(&mut app);
    assert_eq!(app.ui.inspector.tab, super::super::Tab::Edit);
    assert!(crate::panel_docking::visible(&app, super::super::ID));
}

/// 앱 화면 전체를 실제 이벤트로 그려 보는 틀.
struct Window {
    app: VectorcraftApp,
    ctx: egui::Context,
    time: f64,
    nodes: Vec<(egui::accesskit::NodeId, egui::accesskit::Node)>,
    copied: Vec<String>,
}

impl Window {
    fn new(app: VectorcraftApp) -> Self {
        let ctx = crate::testing::ui_context();
        ctx.enable_accesskit();
        let mut w = Self { app, ctx, time: 0.0, nodes: vec![], copied: vec![] };
        w.frames(4);
        super::super::open_outline_text(&mut w.app);
        w.frames(6);
        w
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.05;
        let screen = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1600.0, 900.0));
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
        let out = crate::testing::app_frame(&mut self.app, &self.ctx, input);
        self.copied.extend(out.platform_output.commands.iter().filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        }));
        if let Some(u) = out.platform_output.accesskit_update {
            self.nodes = u.nodes;
        }
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }
    fn rect(&self, find: impl Fn(&egui::accesskit::Node) -> bool) -> Option<egui::Rect> {
        let b = self.nodes.iter().find(|(_, n)| find(n)).and_then(|(_, n)| n.bounds())?;
        Some(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
    }
    fn labelled(&self, label: &str) -> egui::Rect {
        self.rect(|n| n.label() == Some(label)).unwrap_or_else(|| panic!("{label} is drawn"))
    }
    fn click(&mut self, at: egui::Pos2) {
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![b(true)]);
        self.frame(vec![b(false)]);
        self.frames(2);
    }
    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
    }
    fn wheel(&mut self, lines: f32) {
        let (unit, phase, source) = (egui::MouseWheelUnit::Line, egui::TouchPhase::Move, egui::MouseWheelSource::Wheel);
        self.frame(vec![egui::Event::MouseWheel { unit, delta: egui::vec2(0.0, lines), phase, modifiers: Default::default(), source }]);
        self.frames(14);
    }
    fn text(&self) -> String {
        self.app.ui.inspector.edit.outline.text.clone()
    }
}

/// 앱 화면 전체에서 입력칸을 누르고 글쇠를 치면 칸이 받는다: 캔버스의 전체 선택·복사·붙여넣기·도구 단축키가 가로채지 않는다.
#[test]
fn keys_typed_in_the_field_stay_in_it_and_the_wheel_scrolls_the_panel() {
    let lines: Vec<String> = (0..15).map(|k| format!("Line {k} of fake words")).collect();
    let mut w = Window::new(app(&lines.join("\n")));
    w.app.ui.inspector.edit.outline.text = lines.join("\n");
    w.app.ui.inspector.edit.outline.typed = true;
    w.frames(4);
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let tool = w.app.session.tool_id().to_owned();
    let field = w.labelled("윤곽선에서 읽은 글자");
    let at = egui::pos2(field.center().x, field.top() + 14.0);
    w.click(at);
    let q = egui::Event::Key { key: egui::Key::Q, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    w.frame(vec![q, egui::Event::Text("q".into())]);
    w.frames(2);
    assert!(w.text().contains('q'), "{:?}", w.text());
    assert_eq!(w.app.session.tool_id(), tool, "q is typed, not the Lasso tool's key");
    let typed = w.text();
    w.key(egui::Key::A, ctrl);
    w.frame(vec![egui::Event::Copy]);
    w.frames(2);
    assert_eq!(w.copied.last(), Some(&typed), "copy takes the whole field");
    let art = w.app.session.doc().unwrap().doc.clone();
    w.frame(vec![egui::Event::Paste("Pasted 7".into())]);
    w.frames(2);
    assert_eq!(w.text(), "Pasted 7");
    assert!(w.app.session.doc().unwrap().doc == art, "nothing is pasted on the canvas");
    // 입력칸 위에서도, 그 위의 탭 단추에서도 휠이 패널을 내린다.
    for (over, up) in [("윤곽선에서 읽은 글자", false), ("글자 고치기", true)] {
        let place = w.labelled(over);
        let button = w.labelled("글자로 바꾸기").top();
        w.frame(vec![egui::Event::PointerMoved(egui::pos2(place.center().x, place.top() + 8.0))]);
        w.wheel(-1.0);
        assert!(w.labelled("글자로 바꾸기").top() < button - 10.0, "the wheel over {over} scrolls the panel");
        if !up {
            w.wheel(40.0);
        }
    }
}

/// 글자 인식이 고치거나 의심한 자리는 색으로 남고, 여러 크기로 읽어 견준다.
#[test]
fn doubtful_letters_are_marked_and_the_outlines_are_read_at_several_sizes() {
    let mut app = app("Fake 330");
    let heights: Arc<Mutex<Vec<u32>>> = Arc::default();
    let put = Arc::clone(&heights);
    app.services.read_text = Some(Arc::new(move |draw| {
        let picture = draw(2600).expect("a picture to read");
        let (w, h) = (picture.width as f32, picture.height as f32);
        put.lock().unwrap().push(picture.height);
        Ok(vec![line("보리맥0ㅏ' 품질유지7 한", [0.0, h * 0.3, w, h * 0.7])])
    }));
    let (app, mut fixture) = shown(app);
    for _ in 0..200 {
        if app.borrow().ui.inspector.edit.outline.note.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        fixture.idle(1);
    }
    let sizes: std::collections::BTreeSet<u32> = heights.lock().unwrap().iter().copied().collect();
    assert_eq!(sizes.len(), READ_LINES_PX.len(), "{sizes:?}");
    let app = app.borrow();
    let state = &app.ui.inspector.edit.outline;
    assert_eq!(state.text, "보리맥아, 품질유지기한");
    assert_eq!(state.marks.iter().filter(|m| m.was.is_some()).count(), 3, "{:?}", state.marks);
}
