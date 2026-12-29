//! 한국어판: 윤곽선 글자 바꾸기(`text.fromOutlines`). 문서는 모두 여기서 만든 가짜 문구다.

use kurbo::{Affine, Rect, Shape};
use serde_json::{Value, json};
use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Document, NodeId, NodeKind, TextObject};
use vectorcraft_engine::Session;
use vectorcraft_text::{FontDb, layout};

const KO: &str = "Pretendard";

fn session() -> Session {
    let db = FontDb::global();
    if !db.styles(KO).iter().any(|s| s == "SemiBold") {
        db.add_font(include_bytes!("../../../../assets/fonts/Pretendard-Regular.otf").to_vec());
        db.add_font(include_bytes!("../../../../assets/fonts/Pretendard-SemiBold.otf").to_vec());
    }
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 600, "height": 400})).unwrap();
    s.execute("file.documentColorMode", &json!({"mode": "cmyk"})).unwrap();
    s
}

fn doc(s: &Session) -> &Document {
    &s.doc().unwrap().doc
}

fn text_of(d: &Document, id: u64) -> &TextObject {
    let NodeKind::Text(t) = &d.node(NodeId(id)).unwrap().kind else { panic!("text object") };
    t
}

/// 글자를 만들어 윤곽선으로 바꾸고 그 그룹을 고른다. 돌려주는 것: 그룹 번호와, 만들었던 글자.
fn outlined(s: &mut Session, mut p: Value, h_scale: f64) -> (u64, TextObject) {
    if p.get("font").is_none() {
        p["font"] = json!(KO);
        p["style"] = json!("Regular");
    }
    let mut create = p.clone();
    create.as_object_mut().unwrap().remove("leading");
    let id = s.execute("text.create", &create).unwrap()["id"].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    if h_scale != 100.0 {
        s.execute("text.setFormat", &json!({"id": id, "hScale": h_scale})).unwrap();
        assert_eq!(text_of(doc(s), id).first_style().h_scale, h_scale);
    }
    if let Some(leading) = p.get("leading") {
        s.execute("text.setStyle", &json!({"id": id, "leading": leading})).unwrap();
    }
    let t = text_of(doc(s), id).clone();
    let g = s.execute("type.createOutlines", &json!({})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [g]})).unwrap();
    (g, t)
}

/// 글자가 찍히는 상자. `turn`(라디안)만큼 기운 글줄을 세워서 잰다.
fn ink(t: &TextObject, turn: f64) -> Rect {
    let xf = Affine::rotate(-turn) * t.xf;
    let lay = layout(FontDb::global(), t);
    lay.glyphs
        .iter()
        .filter(|g| !g.outline.elements().is_empty())
        .map(|g| (xf * g.outline.clone()).bounding_box())
        .reduce(|a, b| a.union(b))
        .expect("the type draws")
}

fn same_box(a: Rect, b: Rect, tol: f64, what: &str) {
    for (x, y) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        assert!((x - y).abs() <= tol, "{what}: {a:?} against {b:?}");
    }
}

fn replace(s: &mut Session, text: &str, style: &str, fit: &str) -> Value {
    s.execute("text.fromOutlines", &json!({"text": text, "font": KO, "style": style, "fit": fit})).unwrap()
}

/// 한글 한 줄, 영문·숫자 섞인 줄, 줄 하나가 획 하나씩 떨어진 글자: 같은 글꼴로 바꾸면 크기와 자리가 원래대로 나온다.
#[test]
fn one_line_comes_back_at_its_size_and_place() {
    for text in ["가짜 맥주 이름", "Lager 500 mL 4.5% (테스트)", "으", "글", "ABC gyp 123"] {
        let mut s = session();
        let (_, was) = outlined(&mut s, json!({"x": 40, "y": 100, "text": text, "size": 18}), 100.0);
        let r = replace(&mut s, text, "Regular", "none");
        let t = text_of(doc(&s), r["ids"][0].as_u64().unwrap());
        assert_eq!(t.plain_text(), text);
        assert!((t.first_style().size - 18.0).abs() < 0.05, "{text}: size {}", t.first_style().size);
        assert_eq!(r["angle"], json!(0.0), "{text}");
        same_box(ink(t, 0.0), ink(&was, 0.0), 0.05, text);
    }
}

/// 글꼴이 달라도 글자 높이·아랫변·왼쪽 끝은 원래 윤곽선과 같고, 가로 비율이나 자간으로 맞추면 폭도 같다.
#[test]
fn another_font_takes_the_height_and_on_request_the_width() {
    for fit in ["none", "scale", "tracking"] {
        let mut s = session();
        let text = "원재료명: 가짜맥아, 가짜홉";
        let (_, was) = outlined(&mut s, json!({"x": 40, "y": 100, "text": text, "size": 10}), 100.0);
        let was = ink(&was, 0.0);
        let r = replace(&mut s, text, "SemiBold", fit);
        let t = text_of(doc(&s), r["ids"][0].as_u64().unwrap());
        assert_eq!(t.first_style().font_style, "SemiBold");
        let now = ink(t, 0.0);
        assert!((now.height() - was.height()).abs() < 0.02 && (now.y1 - was.y1).abs() < 0.02 && (now.x0 - was.x0).abs() < 0.02, "{fit}");
        let same_width = (now.width() - was.width()).abs() < 0.05;
        assert_eq!(same_width, fit != "none", "{fit}: {} against {}", now.width(), was.width());
        assert!((r["lines"][0]["widthRatio"].as_f64().unwrap() - 1.0).abs() > 0.003, "the font is wider or narrower: {r}");
    }
}

/// 가로 비율 90%로 만든 글자는 가로 비율로 맞추면 90%로 돌아온다.
#[test]
fn condensed_type_comes_back_condensed() {
    let mut s = session();
    let (_, was) = outlined(&mut s, json!({"x": 40, "y": 100, "text": "가로 비율 시험 90", "size": 20}), 90.0);
    let r = replace(&mut s, "가로 비율 시험 90", "Regular", "scale");
    let t = text_of(doc(&s), r["ids"][0].as_u64().unwrap());
    assert!((t.first_style().h_scale - 90.0).abs() < 0.1, "{r}");
    same_box(ink(t, 0.0), ink(&was, 0.0), 0.05, "condensed");
}

/// 두 줄은 줄마다 글자 하나씩: 줄 간격이 넉넉하든 줄끼리 닿을 만큼 좁든 윗줄 글은 윗줄 자리에 간다.
#[test]
fn two_lines_become_two_objects_in_their_places() {
    for leading in [30.0, 21.0, 16.0] {
        let mut s = session();
        let (g, was) =
            outlined(&mut s, json!({"x": 40, "y": 100, "text": "첫째 줄 gyp 시험\n둘째 줄 (bdf) 시험", "size": 18, "leading": leading}), 100.0);
        let whole = ink(&was, 0.0);
        let r = replace(&mut s, "첫째 줄 gyp 시험\n\n 둘째 줄 (bdf) 시험 \n", "Regular", "none");
        let d = doc(&s);
        let ids: Vec<u64> = r["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
        assert_eq!(ids.len(), 2, "leading {leading}: {r}");
        let (a, b) = (ink(text_of(d, ids[0]), 0.0), ink(text_of(d, ids[1]), 0.0));
        assert_eq!(text_of(d, ids[0]).plain_text(), "첫째 줄 gyp 시험");
        assert!((b.y0 - a.y0 - leading).abs() < 1.0, "leading {leading}: {a:?} {b:?}");
        same_box(a.union(b), whole, 0.1, "both lines");
        for id in ids {
            assert!((text_of(d, id).first_style().size - 18.0).abs() < 0.1, "leading {leading}: {r}");
        }
        assert!(!d.node(NodeId(g)).unwrap().visible);
    }
}

/// 글을 입력하기 전에 세는 줄 수: 보통 줄 간격(120%)의 두 줄은 두 줄로, 획이 위아래로 떨어진 한 글자는 한 줄로 센다.
#[test]
fn lines_are_counted_before_any_text_is_given() {
    let two = "원재료명: 가짜맥아, 가짜홉\n보관방법: 시원한 곳에";
    for (text, leading, lines) in
        [(two, 14.4, 2), ("Barrel aged 12%\nkeep cold", 14.4, 2), ("글", 14.4, 1), ("으", 14.4, 1), ("그으르", 14.4, 1), ("가짜 홉", 14.4, 1)]
    {
        let mut s = session();
        outlined(&mut s, json!({"x": 40, "y": 100, "text": text, "size": 12, "leading": leading}), 100.0);
        let r = s.execute("text.readOutlines", &json!({})).unwrap();
        assert_eq!(r["lines"].as_array().unwrap().len(), lines, "{text}: {r}");
    }
}

/// 줄 수가 윤곽선으로 나눌 수 있는 것보다 많으면 아무것도 바꾸지 않고 알린다.
#[test]
fn more_lines_than_the_outlines_have_is_an_error() {
    let mut s = session();
    outlined(&mut s, json!({"x": 40, "y": 100, "text": "ㅣ", "size": 18}), 100.0);
    let before = doc(&s).clone();
    assert!(s.execute("text.fromOutlines", &json!({"text": "가\n나\n다", "font": KO})).is_err());
    assert!(s.execute("text.fromOutlines", &json!({"text": "가", "font": "없는 글꼴 이름"})).is_err());
    assert!(s.execute("text.fromOutlines", &json!({"text": " \n ", "font": KO})).is_err());
    assert!(*doc(&s) == before);
}

/// 기울어진 줄과 옆으로 선 줄: 각도를 재어 같은 기울기로 놓는다.
#[test]
fn tilted_lines_keep_their_tilt() {
    for (degrees, text) in [
        (12.0, "기울어진 가짜 문구 ABC"),
        (-7.3, "기울어진 줄 123"),
        (33.0, "Tilted line"),
        (-90.0, "옆으로 선 글자 330"),
        (4.0, "첫 줄 시험\n둘째 줄도"),
        (1.0, "조금 기운 문구 시험"),
        (-2.5, "Sac oec 8"),
        (21.0, "가나"),
    ] {
        let mut s = session();
        let (_, was) = outlined(&mut s, json!({"x": 200, "y": 200, "text": text, "size": 16, "rotation": degrees}), 100.0);
        let r = replace(&mut s, text, "Regular", "none");
        assert!((r["angle"].as_f64().unwrap() - degrees).abs() < 0.1, "{text}: {}", r["angle"]);
        let (d, turn) = (doc(&s), f64::to_radians(degrees));
        let now = r["ids"].as_array().unwrap().iter().map(|v| ink(text_of(d, v.as_u64().unwrap()), turn));
        same_box(now.reduce(|a, b| a.union(b)).unwrap(), ink(&was, turn), 0.3, text);
    }
}

/// 글꼴 모양(명조, 이탤릭, 굵기)이 달라도 바로 선 글은 0도로, 기운 글은 그 각도로 잰다.
#[test]
fn the_angle_does_not_depend_on_the_typeface() {
    for (font, style) in [("Source Serif 4", "Regular"), ("Source Sans 3", "Italic"), ("Source Sans 3", "Bold"), ("Inter", "Regular")] {
        for degrees in [0.0, -9.0, 27.0] {
            let mut s = session();
            outlined(
                &mut s,
                json!({"x": 200, "y": 200, "text": "Fake label 5% ABV", "size": 16, "font": font, "style": style, "rotation": degrees}),
                100.0,
            );
            let r = s.execute("text.readOutlines", &json!({})).unwrap();
            assert!((r["angle"].as_f64().unwrap() - degrees).abs() < 0.06, "{font} {style} at {degrees}: {}", r["angle"]);
        }
    }
}

/// 짧은 줄이 여러 개 쌓인 것은 옆으로 선 글줄이 아니고, 방향을 잘못 재면 사용자가 90도씩 돌릴 수 있다.
#[test]
fn short_stacked_lines_stay_upright_and_a_turn_adds_to_the_angle() {
    let mut s = session();
    outlined(&mut s, json!({"x": 40, "y": 60, "text": "물\n맥아\n홉\n효모\n쌀\n귀리", "size": 14, "leading": 20}), 100.0);
    let r = s.execute("text.readOutlines", &json!({})).unwrap();
    assert_eq!((r["angle"].as_f64().unwrap(), r["lines"].as_array().unwrap().len()), (0.0, 6), "{r}");
    let turned = s.execute("text.readOutlines", &json!({"turn": 90})).unwrap();
    assert_eq!(turned["angle"].as_f64().unwrap(), 90.0);
}

/// 낱글자로 나뉜 것과 한 패스로 합쳐진 것이 같은 결과를 낸다. 숨기는 것은 고른 그룹이나 합쳐진 패스 하나다.
#[test]
fn letters_apart_and_joined_as_one_path_give_the_same_type() {
    let text = "합쳐진 글자 Bo8";
    let mut boxes = vec![];
    for joined in [false, true] {
        let mut s = session();
        let (g, _) = outlined(&mut s, json!({"x": 40, "y": 100, "text": text, "size": 24}), 100.0);
        let source = if joined {
            s.execute("object.ungroup", &json!({})).unwrap();
            s.execute("object.compoundPath.make", &json!({})).unwrap()["id"].as_u64().unwrap()
        } else {
            g
        };
        let r = replace(&mut s, text, "SemiBold", "scale");
        assert_eq!(r["hidden"], json!([source]), "joined {joined}");
        boxes.push(ink(text_of(doc(&s), r["ids"][0].as_u64().unwrap()), 0.0));
    }
    same_box(boxes[0], boxes[1], 0.01, "apart against joined");
}

/// CMYK 값·겹쳐찍기·불투명도는 글자 그대로 넘어가고, 윤곽선은 숨겨진 채 남으며, 실행 취소 한 번에 모두 돌아온다.
#[test]
fn ink_values_stay_and_one_undo_brings_everything_back() {
    let mut s = session();
    let (g, _) = outlined(&mut s, json!({"x": 40, "y": 100, "text": "가짜 경고 문구", "size": 14}), 100.0);
    let ink = Paint::solid(Color::cmyk(0.13, 0.87, 0.42, 0.05));
    s.edit("ink", |d, _| {
        let NodeKind::Group { children, .. } = &d.node(NodeId(g)).unwrap().kind else { panic!("the outlines are a group") };
        for id in children.iter().map(|c| c.id).collect::<Vec<_>>() {
            let ap = &mut d.node_mut(id).unwrap().appearance;
            ap.set_fill(ink.clone());
            ap.fill_mut().unwrap().overprint = true;
        }
        Ok(())
    })
    .unwrap();
    let before = doc(&s).clone();
    let r = replace(&mut s, "가짜 경고 문구", "SemiBold", "none");
    let d = doc(&s);
    let style = text_of(d, r["ids"][0].as_u64().unwrap()).first_style().clone();
    assert_eq!(style.fill, ink, "the very same ink values");
    assert!(style.overprint_fill);
    let hidden = d.node(NodeId(g)).unwrap();
    assert!(!hidden.visible && hidden.name.is_some());
    assert_eq!(r["lines"][0]["mixedColors"], json!(false));
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(*doc(&s) == before, "one undo step");
}

/// 글자를 둘러싼 바탕 사각형을 같이 골라도 바탕은 그대로 두고 글자만 바꾼다.
#[test]
fn a_background_selected_with_the_letters_stays() {
    let mut s = session();
    let (g, was) = outlined(&mut s, json!({"x": 40, "y": 100, "text": "바탕 위 글자", "size": 20}), 100.0);
    let r = s.execute("shape.rectangle", &json!({"x": 20, "y": 60, "width": 300, "height": 70})).unwrap();
    let back = r["id"].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [g, back]})).unwrap();
    let r = replace(&mut s, "바탕 위 글자", "Regular", "none");
    assert_eq!(r["leftOut"], json!([back]));
    assert!(doc(&s).node(NodeId(back)).unwrap().visible);
    same_box(ink(text_of(doc(&s), r["ids"][0].as_u64().unwrap()), 0.0), ink(&was, 0.0), 0.05, "over a background");
}
