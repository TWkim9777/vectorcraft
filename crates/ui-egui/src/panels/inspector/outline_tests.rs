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
    assert_eq!(join_lines(&bands, read), "원재료\n맥아, 정제수");
    let touching = vec![line("둘째", [10.0, 52.0, 90.0, 95.0]), line("첫째", [10.0, 10.0, 90.0, 50.0]), line("줄", [100.0, 14.0, 130.0, 49.0])];
    assert_eq!(join_lines(&[(10.0, 95.0)], touching), "첫째 줄\n둘째");
    assert_eq!(join_lines(&bands, vec![]), "");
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
