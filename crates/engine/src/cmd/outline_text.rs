//! 한국어판: 윤곽선 글자 바꾸기 (`text.fromOutlines`).
//!
//! `type.retype`은 윤곽선이 가진 글꼴의 글자 모양과 똑같아야만 바꾼다. 이 명령은 글꼴이 달라도 된다: 무슨 글자인지는
//! 사용자가 알려 주고(입력하거나 글자 인식으로 채우고), 고른 글꼴로 그 글자를 원래 윤곽선의 자리·기울기·글자 높이·색에 맞춰
//! 놓는다. 원래 윤곽선은 지우지 않고 숨긴다.
//!
//! - [`Outlines::read`]: 고른 윤곽선을 모으고, 글줄이 기운 각도를 재고, 그 각도로 세운 자리에서 조각(닫힌 선 하나하나)을
//!   줄로 묶는다. 낱글자로 나뉜 윤곽선이든 하나로 합쳐진 윤곽선이든 조각 단위로 보므로 같다.
//! - [`Outlines::set`]: 줄마다 새 글자를 놓아 본다. 글자 높이는 글꼴 크기 숫자가 아니라 실제로 찍히는 모양의 높이를 맞춘다.
//! - `text.fromOutlines`: 그 결과를 문서에 넣고 원래 윤곽선을 숨긴다(실행 취소 한 번).

use std::sync::Arc;

use craft_geom::{FillRule, PathData};
use kurbo::{Affine, BezPath, ParamCurve, PathEl, PathSeg, Point, Rect, Shape, Vec2};
use serde_json::{Value, json};
use vectorcraft_color::BlendMode;
use vectorcraft_doc::{Appearance, CharStyle, ColorMode, Document, Node, NodeExtras, NodeId, NodeKind, TextObject};
use vectorcraft_text::FontDb;

use super::edit::selected_roots;
use super::{CommandSpec, EngineError, Result, Session, bad, cmd, f64_or, has_selected_path};

/// 한 번에 다루는 조각(닫힌 선) 수. 라벨 전체를 잘못 고른 것까지 재느라 멈추지 않게 한다.
const MAX_CONTOURS: usize = 20_000;
/// 이보다 깊은 그룹 안은 보지 않는다.
const MAX_DEPTH: usize = 32;
/// 기울기를 잴 때 쓰는 점의 최대 개수.
const MAX_ANGLE_POINTS: usize = 12_000;
/// 이보다 작은 기울기(도)는 없는 것으로 본다: 명조체처럼 가로획이 살짝 들린 글꼴의 바로 선 글을 기울이지 않게.
const LEVEL: f64 = 0.4;
/// 숨긴 윤곽선에 붙이는 이름(이름이 없던 것만).
const HIDDEN_NAME: &str = "Original Outlines";

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "text.fromOutlines",
            "Replace Outlines with Text",
            [],
            None,
            "{text (one line of it per line of the outlines, separated by \\n; blank lines are left out), font (an installed family), style? (default the family's closest to Regular), fit?: none|scale|tracking (default none: the width the font gives; scale: horizontal scale, tracking: tracking, so that each line is as wide as its outlines), turn?: 0|90|180|270 (degrees added to the measured reading direction, default 0), hiddenName? (the name the hidden outlines take when they have none, default Original Outlines)} set text you give in place of the selected outlined text, in any installed font: each line takes the place, tilt and inked height of the outlines' line, and its widest color (fill and stroke values as they are, overprint, opacity and blend mode); the outlines stay in the document, hidden, in one undo step. A shape around all the others (a background or a frame) is not taken as a letter and stays as it is → {ids (the new type, one object per line), hidden: [id…], leftOut: [id…], angle (degrees, clockwise on the page), lines: [{text, size, hScale, tracking, widthRatio (the font's own width / the outlines'), mixedColors (the line's outlines had more colors than one)}]}; an error when nothing outlined is selected, when the outlines cannot be split into as many lines as the text has, or when the font is not installed",
            has_selected_path,
            from_outlines
        ),
        cmd!(
            query "text.readOutlines",
            "Measure Outlined Text",
            [],
            None,
            "{turn?: 0|90|180|270 (as text.fromOutlines)} the lines the selected outlined text stands in, without changing the document → {angle (degrees, clockwise on the page), lines: [{width, height} in points along and across the line], leftOut: [id…]}; an error when nothing outlined is selected",
            has_selected_path,
            read_outlines
        ),
    ]
}

/// 윤곽선을 글자로 바꿀 수 없는 까닭.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum OutlineError {
    #[error("Select outlined text (paths or compound paths)")]
    NoOutlines,
    #[error("Too many shapes are selected: select only the text")]
    TooMany,
    /// 글의 줄 수(`text`)만큼 윤곽선을 나눌 수 없다.
    #[error("The outlines stand in {outlines} lines and cannot be split into {text}")]
    Lines { outlines: usize, text: usize },
    #[error("The font \"{font}\" draws nothing for \"{text}\"")]
    NoInk { font: String, text: String },
}

impl From<OutlineError> for EngineError {
    fn from(e: OutlineError) -> Self {
        Self::Other(e.to_string())
    }
}

/// 새 글자의 폭을 원래 윤곽선에 맞추는 방법.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidthFit {
    /// 맞추지 않는다: 글꼴이 주는 폭 그대로.
    #[default]
    Natural,
    /// 가로 비율로 맞춘다.
    Scale,
    /// 자간으로 맞춘다.
    Tracking,
}

impl WidthFit {
    pub fn key(self) -> &'static str {
        match self {
            Self::Natural => "none",
            Self::Scale => "scale",
            Self::Tracking => "tracking",
        }
    }
}

/// 고른 윤곽선 하나: 문서 자리의 패스와 색.
#[derive(Clone, Debug)]
struct Part {
    id: NodeId,
    path: BezPath,
    rule: FillRule,
    paint: LinePaint,
}

#[derive(Clone, Debug, PartialEq)]
struct LinePaint {
    appearance: Appearance,
    opacity: f32,
    blend: BlendMode,
}

/// 닫힌 선 하나: 어느 [`Part`]의 것인지와, 세운 자리에서의 상자·넓이(구멍은 음수일 수 있다).
#[derive(Clone, Debug)]
struct Contour {
    part: usize,
    bounds: Rect,
    area: f64,
}

/// 글줄 하나: 조각 번호들과 그 상자(세운 자리).
#[derive(Clone, Debug)]
struct Band {
    contours: Vec<usize>,
    bounds: Rect,
}

/// 고른 윤곽선을 읽은 것.
#[derive(Clone, Debug)]
pub struct Outlines {
    parts: Vec<Part>,
    contours: Vec<Contour>,
    bands: Vec<Band>,
    /// 글줄의 각도(라디안, 화면에서 시계 방향이 +).
    angle: f64,
    /// 모든 것을 둘러싼 바탕·테두리라 글자로 보지 않은 것.
    left_out: Vec<NodeId>,
}

/// 새 글자 한 줄.
#[derive(Clone, Debug)]
pub struct SetLine {
    /// 문서에 놓을 글자.
    pub text: TextObject,
    pub size: f64,
    pub h_scale: f64,
    pub tracking: f64,
    /// 폭을 맞추지 않았을 때의 폭 ÷ 원래 폭.
    pub width_ratio: f64,
    /// 이 줄의 윤곽선에 색이 둘 이상 있어 가장 넓은 색만 썼다.
    pub mixed_colors: bool,
    band: usize,
    opacity: f32,
    blend: BlendMode,
}

/// 고른 것들의 맨 위 개체: [`Outlines::of`]에 준다.
pub fn selected(st: &crate::DocState) -> Vec<NodeId> {
    super::edit::selection_roots(st)
}

/// `text`의 줄들: 앞뒤 빈칸을 떼고 빈 줄은 뺀다.
pub fn text_lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

fn other(msg: impl Into<String>) -> EngineError {
    EngineError::Other(msg.into())
}

impl Outlines {
    /// `s`에서 고른 윤곽선을 읽는다. `turn`은 잰 방향에 더할 각도(도): 옆으로 눕거나 뒤집힌 글자를 사용자가 바로 세울 때.
    pub fn read(s: &Session, turn: f64) -> Result<Self> {
        let roots = selected_roots(s)?;
        Ok(Self::of(&s.doc()?.doc, &roots, turn)?)
    }

    pub fn of(d: &Document, roots: &[NodeId], turn: f64) -> std::result::Result<Self, OutlineError> {
        let mut parts = Vec::new();
        for r in roots {
            if let Some(n) = d.node(*r) {
                collect(n, 0, &mut parts);
            }
        }
        if parts.is_empty() {
            return Err(OutlineError::NoOutlines);
        }
        let mut left_out = Vec::new();
        drop_surrounding(&mut parts, &mut left_out);
        let paths: Vec<Vec<BezPath>> = parts.iter().map(|p| subpaths(&p.path)).collect();
        if paths.iter().map(Vec::len).sum::<usize>() > MAX_CONTOURS {
            return Err(OutlineError::TooMany);
        }
        let angle = measure_angle(&paths) + turn.to_radians();
        let straight = Affine::rotate(-angle);
        let mut contours = Vec::new();
        for (part, subs) in paths.iter().enumerate() {
            for sub in subs {
                let sub = straight * sub.clone();
                let bounds = sub.bounding_box();
                // 점이나 한 줄로 눌린 조각은 자리를 재는 데 쓰지 않는다.
                if bounds.is_finite() && (bounds.width() > 1e-6 || bounds.height() > 1e-6) {
                    contours.push(Contour { part, bounds, area: sub.area() });
                }
            }
        }
        if contours.is_empty() {
            return Err(OutlineError::NoOutlines);
        }
        let bands = natural_bands(&contours);
        Ok(Self { parts, contours, bands, angle, left_out })
    }

    /// 글줄 각도(도, 화면에서 시계 방향이 +, -180 초과 180 이하).
    pub fn degrees(&self) -> f64 {
        let d = self.angle.to_degrees().rem_euclid(360.0);
        if d > 180.0 { d - 360.0 } else { d }
    }

    /// 조각(닫힌 선) 수.
    pub fn contour_count(&self) -> usize {
        self.contours.len()
    }

    /// 재어 본 줄 수.
    pub fn line_count(&self) -> usize {
        self.bands.len()
    }

    /// 글자로 보지 않고 남겨 둔 바탕·테두리 수.
    pub fn left_out(&self) -> usize {
        self.left_out.len()
    }

    /// 줄 상자들(세운 자리, 위에서 아래로).
    pub fn line_boxes(&self) -> Vec<Rect> {
        self.bands.iter().map(|b| b.bounds).collect()
    }

    /// 세운 자리에서 모든 윤곽선의 상자.
    pub fn bounds(&self) -> Rect {
        self.bands.iter().map(|b| b.bounds).reduce(|a, b| a.union(b)).unwrap_or_default()
    }

    /// 문서 자리 → 세운 자리.
    fn straight(&self) -> Affine {
        Affine::rotate(-self.angle)
    }

    /// 윤곽선만 똑바로 세워 검게 그린 문서: 글자 인식과 미리 보기에 쓴다. 좌표는 [`Self::line_boxes`]와 같다.
    pub fn picture(&self) -> Document {
        let mut d = scratch();
        let layer = d.layers.first().map(|l| l.id);
        for p in &self.parts {
            let mut n = Node::path(d.alloc_id(), PathData::from_bezpath(&(self.straight() * p.path.clone())), black());
            if let NodeKind::Path { rule, .. } = &mut n.kind {
                *rule = p.rule;
            }
            let _ = d.insert(layer, usize::MAX, n);
        }
        d
    }

    /// 새 글자만 똑바로 세워 검게 그린 문서. 좌표는 [`Self::picture`]와 같다.
    pub fn picture_of(&self, lines: &[SetLine]) -> Document {
        let mut d = scratch();
        let layer = d.layers.first().map(|l| l.id);
        for l in lines {
            let mut t = l.text.clone();
            t.xf = self.straight() * t.xf;
            for r in &mut t.runs {
                r.style.fill = vectorcraft_color::Paint::solid(vectorcraft_color::Color::BLACK);
                r.style.stroke = vectorcraft_color::Paint::None;
            }
            let n = Node::new(d.alloc_id(), NodeKind::Text(Box::new(t)));
            let _ = d.insert(layer, usize::MAX, n);
        }
        d
    }

    /// `lines`를 `font` `style`로 한 줄씩 놓아 본다.
    pub fn set(
        &self,
        lines: &[String],
        font: &str,
        style: &str,
        fit: WidthFit,
        system_layout: bool,
    ) -> std::result::Result<Vec<SetLine>, OutlineError> {
        let bands =
            bands_for(&self.contours, &self.bands, lines.len()).ok_or(OutlineError::Lines { outlines: self.bands.len(), text: lines.len() })?;
        let place = Affine::rotate(self.angle);
        lines
            .iter()
            .zip(&bands)
            .enumerate()
            .map(|(k, (text, band))| {
                let (paint, mixed_colors) = self.paint_of(band);
                let (style, opacity, blend) = char_style(&paint, font, style);
                let made = fit_line(text, style, band.bounds, fit, system_layout)
                    .ok_or_else(|| OutlineError::NoInk { font: font.to_owned(), text: text.clone() })?;
                let mut t = made.text;
                t.xf = place * t.xf;
                super::typecmd::refresh_bounds(&mut t);
                let s = t.first_style();
                Ok(SetLine {
                    size: s.size,
                    h_scale: s.h_scale,
                    tracking: s.tracking,
                    text: t,
                    width_ratio: made.width_ratio,
                    mixed_colors,
                    band: k,
                    opacity,
                    blend,
                })
            })
            .collect()
    }

    /// 줄에서 가장 넓게 칠한 색과, 다른 색도 눈에 띄게 있는지.
    fn paint_of(&self, band: &Band) -> (LinePaint, bool) {
        // 구멍의 넓이는 바깥과 부호가 반대라, 윤곽선 하나 안에서 먼저 더하고 크기를 본다.
        let mut by_part: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        for c in band.contours.iter().filter_map(|i| self.contours.get(*i)) {
            *by_part.entry(c.part).or_default() += c.area;
        }
        let mut colors: Vec<(&LinePaint, f64)> = Vec::new();
        for (p, area) in by_part.iter().filter_map(|(p, a)| Some((&self.parts.get(*p)?.paint, a.abs()))) {
            match colors.iter_mut().find(|(q, _)| *q == p) {
                Some((_, sum)) => *sum += area,
                None => colors.push((p, area)),
            }
        }
        let total: f64 = colors.iter().map(|(_, a)| a).sum();
        let top = colors.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        let mixed = top.is_some_and(|(_, a)| total - a > total * 0.01);
        let paint = top.map_or_else(|| LinePaint { appearance: black(), opacity: 1.0, blend: BlendMode::Normal }, |(p, _)| (*p).clone());
        (paint, mixed)
    }
}

fn scratch() -> Document {
    Document::new_with_mode(100.0, 100.0, ColorMode::Rgb)
}

fn black() -> Appearance {
    Appearance::basic(vectorcraft_color::Paint::solid(vectorcraft_color::Color::BLACK), vectorcraft_color::Paint::None, 0.0)
}

/// 보이고 잠기지 않은 패스·복합 패스를 그리는 차례로 모은다. 자르기 그룹 안도 보되 자르는 패스는 뺀다.
fn collect(n: &Node, depth: usize, out: &mut Vec<Part>) {
    if !n.visible || n.locked || depth > MAX_DEPTH || out.len() > MAX_CONTOURS {
        return;
    }
    let paint = || LinePaint { appearance: (*n.appearance).clone().without_pressure(), opacity: n.opacity, blend: n.blend };
    match &n.kind {
        NodeKind::Layer { children, clip, .. } | NodeKind::Group { children, clip } => {
            for c in children.iter().skip(usize::from(*clip)) {
                collect(c, depth + 1, out);
            }
        }
        NodeKind::Path { path, rule, clipping: false, guide: false, .. } if path.is_closed() || n.appearance.has_visible_fill() => {
            out.push(Part { id: n.id, path: path.to_bezpath(), rule: *rule, paint: paint() });
        }
        NodeKind::Compound { children, rule } => {
            let mut path = BezPath::new();
            for c in children.iter().filter(|c| c.visible) {
                if let NodeKind::Path { path: p, .. } = &c.kind {
                    path.extend(p.to_bezpath());
                }
            }
            if !path.elements().is_empty() {
                out.push(Part { id: n.id, path, rule: *rule, paint: paint() });
            }
        }
        _ => {}
    }
}

fn subpaths(path: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = Vec::new();
    for el in path.elements() {
        if matches!(el, PathEl::MoveTo(_)) || out.is_empty() {
            out.push(BezPath::new());
        }
        if let Some(p) = out.last_mut() {
            p.push(*el);
        }
    }
    out.retain(|p| p.elements().len() > 1);
    out
}

/// 나머지를 모두 둘러싼 단순한 모양(바탕 사각형, 테두리)은 글자가 아니므로 `parts`에서 `left_out`으로 옮긴다.
fn drop_surrounding(parts: &mut Vec<Part>, left_out: &mut Vec<NodeId>) {
    while parts.len() > 1 {
        let sizes: Vec<(Rect, usize)> = parts.iter().map(|p| (p.path.bounding_box(), subpaths(&p.path).len())).collect();
        let around = sizes.iter().enumerate().position(|(k, (b, n))| {
            let rest = sizes.iter().enumerate().filter(|(j, _)| *j != k);
            // 안쪽 조각이 4개는 되어야 한다: ®처럼 글자 자체가 고리와 안쪽 글자로 된 것을 바탕으로 보지 않게.
            *n <= 2
                && rest.clone().map(|(_, (_, n))| n).sum::<usize>() >= 4
                && rest.clone().all(|(_, (r, _))| b.x0 < r.x0 && b.y0 < r.y0 && r.x1 < b.x1 && r.y1 < b.y1)
        });
        let Some(k) = around else { break };
        left_out.push(parts.remove(k).id);
    }
}

// ---------------------------------------------------------------- 기울기

/// 두 각도를 90도 단위로 겹쳐 본 차이(도, -45 이상 45 미만).
fn quarter_diff(a: f64, b: f64) -> f64 {
    (a - b + 45.0).rem_euclid(90.0) - 45.0
}

/// 글줄이 기운 각도(라디안). 글자의 가로획·세로획은 글줄과 나란하거나 수직이므로 곧은 선의 방향을 모아 후보를 뽑고,
/// 그 가운데 글줄이 가장 얇게 눕는 각도를 고른다. 옆으로 선 글줄은 아래에서 위로 읽는 것으로 본다.
fn measure_angle(paths: &[Vec<BezPath>]) -> f64 {
    let subs: Vec<&BezPath> = paths.iter().flatten().collect();
    // (방향(도), 무게): 곧은 선은 길이대로, 휜 선은 접선을 나눠 약하게.
    let mut dirs: Vec<(f64, f64)> = Vec::new();
    let mut add = |v: Vec2, w: f64| {
        if v.hypot() > 1e-9 {
            dirs.push((v.atan2().to_degrees(), w));
        }
    };
    let stride = (subs.len() / 4000).max(1);
    for sub in subs.iter().step_by(stride) {
        for seg in sub.segments() {
            match seg {
                PathSeg::Line(l) => add(l.p1 - l.p0, (l.p1 - l.p0).hypot()),
                curve => {
                    let mut last = curve.eval(0.0);
                    for k in 1..=8 {
                        let p = curve.eval(f64::from(k) / 8.0);
                        add(p - last, (p - last).hypot() * 0.25);
                        last = p;
                    }
                }
            }
        }
    }
    // 0.25도 칸, 90도로 접은 분포를 앞뒤 0.5도로 고르게.
    const BINS: usize = 360;
    let mut hist = vec![0.0f64; BINS];
    for (a, w) in &dirs {
        let bin = (a.rem_euclid(90.0) * 4.0).round() as usize % BINS;
        if let Some(h) = hist.get_mut(bin) {
            *h += w;
        }
    }
    let at = |h: &[f64], k: usize| h.get(k % BINS).copied().unwrap_or(0.0);
    let smooth: Vec<f64> = (0..BINS)
        .map(|k| at(&hist, k) + 0.7 * (at(&hist, k + 1) + at(&hist, k + BINS - 1)) + 0.3 * (at(&hist, k + 2) + at(&hist, k + BINS - 2)))
        .collect();
    let mut order: Vec<usize> = (0..BINS).collect();
    order.sort_by(|a, b| at(&smooth, *b).total_cmp(&at(&smooth, *a)));
    let peak = order.first().map_or(0.0, |k| at(&smooth, *k));
    let mut found: Vec<(f64, f64)> = Vec::new();
    for k in order {
        let (a, w) = (k as f64 / 4.0, at(&smooth, k));
        if found.len() >= 6 || w <= peak * 0.1 {
            break;
        }
        if found.iter().all(|(b, _)| quarter_diff(a, *b).abs() > 3.0) {
            found.push((a, w));
        }
    }
    // 봉우리 가까이 있는 방향의 평균으로 칸보다 잘게 맞춘다. 창을 좁혀 가며 곡선의 접선 같은 이웃 방향이 끄는 것을 줄인다.
    let refine = |from: f64| {
        [0.75, 0.4, 0.2, 0.1].iter().fold(from, |a, window| {
            let near = dirs.iter().map(|(d, w)| (quarter_diff(*d, a), *w)).filter(|(d, _)| d.abs() <= *window);
            let (sum, weight) = near.fold((0.0, 0.0), |(s, t), (d, w)| (s + d * w, t + w));
            if weight > 0.0 { a + sum / weight } else { a }
        })
    };
    let mut cands: Vec<(f64, f64)> = found.iter().map(|(a, w)| (quarter_diff(refine(*a), 0.0), w / peak.max(1e-12))).collect();
    let points = sample_points(&subs);
    // 곧은 획이 없는 글꼴: 글줄이 가장 얇게 눕는 각도도 후보로.
    let thin = |a: f64| occupied(&points, a);
    if let Some(best) = (-44..=45).map(f64::from).min_by(|a, b| thin(*a).total_cmp(&thin(*b))) {
        let fine = (-10..=10).map(|k| best + f64::from(k) / 10.0).min_by(|a, b| thin(*a).total_cmp(&thin(*b))).unwrap_or(best);
        // 획 방향으로 잰 각도가 가까이 있으면 그쪽이 더 정확하다: 얇기는 받침이나 꼬리 하나에도 조금 흔들린다.
        if cands.iter().all(|(a, _)| (a - fine).abs() > 1.5) {
            let weight = at(&smooth, (fine.rem_euclid(90.0) * 4.0).round() as usize) / peak.max(1e-12);
            cands.push((fine, weight));
        }
    }
    cands.push((0.0, at(&smooth, 0) / peak.max(1e-12)));
    let score = |(a, w): &(f64, f64)| thin(*a) * (1.2 - 0.2 * w.min(1.0)) * (1.0 + a.abs() * 1e-5);
    let level = cands.iter().min_by(|a, b| score(a).total_cmp(&score(b))).map_or(0.0, |c| c.0);
    let level = if level.abs() < LEVEL { 0.0 } else { level };
    if sideways(&points, level) { (level - 90.0).to_radians() } else { level.to_radians() }
}

/// 조각마다 테두리 위의 점들.
fn sample_points(subs: &[&BezPath]) -> Vec<Vec<Point>> {
    let segs: usize = subs.iter().map(|s| s.elements().len()).sum();
    let skip = (subs.len() / 3000).max(1);
    let steps = if segs * 4 > MAX_ANGLE_POINTS { 1 } else { 4 };
    subs.iter()
        .step_by(skip)
        .map(|s| s.segments().flat_map(|g| (0..steps).map(move |k| g.eval(f64::from(k) / f64::from(steps)))).collect::<Vec<_>>())
        .filter(|p: &Vec<Point>| !p.is_empty())
        .collect()
}

/// `points`의 조각들을 `degrees`로 세웠을 때 세로로 차지하는 구간들(위에서 아래로, 겹치는 것은 합쳐서).
fn spans(points: &[Vec<Point>], degrees: f64) -> Vec<(f64, f64)> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut all: Vec<(f64, f64)> = points
        .iter()
        .map(|c| c.iter().map(|p| p.y * cos - p.x * sin).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y))))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (lo, hi) in all {
        match out.last_mut() {
            Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
            _ => out.push((lo, hi)),
        }
    }
    out
}

fn occupied(points: &[Vec<Point>], degrees: f64) -> f64 {
    spans(points, degrees).iter().map(|(lo, hi)| hi - lo).sum()
}

/// 글줄이 옆으로 섰는가: 옆에서 보면 한 줄이고, 길이가 높이의 3배를 넘고, 글자 사이가 줄 사이보다 훨씬 좁다.
fn sideways(points: &[Vec<Point>], level: f64) -> bool {
    let across = spans(points, level + 90.0);
    let ([(left, right)], true) = (across.as_slice(), points.len() >= 3) else { return false };
    let along = spans(points, level);
    let (Some(first), Some(last)) = (along.first(), along.last()) else { return false };
    let mut gaps: Vec<f64> = along.windows(2).filter_map(|w| Some(w.get(1)?.0 - w.first()?.1)).collect();
    gaps.sort_by(f64::total_cmp);
    let gap = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    last.1 - first.0 > 3.0 * (right - left) && gap < 0.15 * (right - left)
}

// ---------------------------------------------------------------- 줄 나누기

fn band_of(contours: &[Contour], members: Vec<usize>) -> Option<Band> {
    let bounds = members.iter().filter_map(|i| contours.get(*i)).map(|c| c.bounds).reduce(|a, b| a.union(b))?;
    Some(Band { contours: members, bounds })
}

fn merged(contours: &[Contour], a: &Band, b: &Band) -> Option<Band> {
    band_of(contours, a.contours.iter().chain(&b.contours).copied().collect())
}

/// 이어진 두 줄 `k`, `k + 1`을 하나로.
fn merge_at(contours: &[Contour], bands: &mut Vec<Band>, k: usize) -> bool {
    let Some(m) = bands.get(k).zip(bands.get(k + 1)).and_then(|(a, b)| merged(contours, a, b)) else { return false };
    bands.remove(k + 1);
    if let Some(b) = bands.get_mut(k) {
        *b = m;
    }
    true
}

fn gap_after(bands: &[Band], k: usize) -> Option<f64> {
    Some(bands.get(k + 1)?.bounds.y0 - bands.get(k)?.bounds.y1)
}

/// 줄 하나에서 글자 한 자의 폭: 가로로 겹치는 조각을 묶은 덩어리들의 가운데 값.
fn letter_width(contours: &[Contour], band: &Band) -> f64 {
    let mut sides: Vec<(f64, f64)> = band.contours.iter().filter_map(|i| contours.get(*i)).map(|c| (c.bounds.x0, c.bounds.x1)).collect();
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut letters: Vec<(f64, f64)> = Vec::new();
    for (lo, hi) in sides {
        match letters.last_mut() {
            Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
            _ => letters.push((lo, hi)),
        }
    }
    let mut widths: Vec<f64> = letters.iter().map(|(lo, hi)| hi - lo).collect();
    widths.sort_by(f64::total_cmp);
    widths.get(widths.len() / 2).copied().unwrap_or(0.0)
}

/// 세로로 겹치는 조각끼리 묶은 줄들. 한글은 한 글자 안에서도 획이 위아래로 떨어지므로(으, 글), 글자 폭보다 훨씬 낮은 띠는
/// 글자의 한 부분으로 보고 틈이 좁은 이웃에 붙인다. 온전한 줄끼리는 줄 간격이 좁아도 붙이지 않는다.
fn natural_bands(contours: &[Contour]) -> Vec<Band> {
    let mut order: Vec<usize> = (0..contours.len()).collect();
    let top = |i: &usize| contours.get(*i).map_or(0.0, |c| c.bounds.y0);
    order.sort_by(|a, b| top(a).total_cmp(&top(b)));
    let mut bands: Vec<Band> = Vec::new();
    for i in order {
        let Some(c) = contours.get(i) else { continue };
        match bands.last_mut() {
            Some(b) if c.bounds.y0 <= b.bounds.y1 => {
                b.contours.push(i);
                b.bounds = b.bounds.union(c.bounds);
            }
            _ => bands.push(Band { contours: vec![i], bounds: c.bounds }),
        }
    }
    loop {
        let tallest = bands.iter().map(|b| b.bounds.height()).fold(0.0, f64::max);
        let near = (0..bands.len().saturating_sub(1))
            .filter_map(|k| {
                let (a, b) = (bands.get(k)?, bands.get(k + 1)?);
                let gap = gap_after(&bands, k)?;
                let part = |b: &Band| b.bounds.height() < 0.6 * letter_width(contours, b) || b.bounds.height() < 0.4 * tallest;
                let close = gap < 0.05 * tallest || ((part(a) || part(b)) && gap < 0.35 * tallest);
                close.then_some((k, gap))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((k, _)) if merge_at(contours, &mut bands, k) => {}
            _ => return bands,
        }
    }
}

/// `n`줄로 맞춘 줄들: 많으면 틈이 가장 좁은 곳을 붙이고, 모자라면 가장 높은 줄을 획이 가장 적게 지나는 높이에서 가른다.
fn bands_for(contours: &[Contour], natural: &[Band], n: usize) -> Option<Vec<Band>> {
    let mut bands = natural.to_vec();
    if n == 0 {
        return None;
    }
    while bands.len() > n {
        let k = (0..bands.len() - 1).min_by(|a, b| {
            let gap = |k: usize| gap_after(&bands, k).unwrap_or(f64::INFINITY);
            gap(*a).total_cmp(&gap(*b))
        })?;
        if !merge_at(contours, &mut bands, k) {
            return None;
        }
    }
    while bands.len() < n {
        let missing = n - bands.len();
        let k = (0..bands.len()).max_by(|a, b| {
            let h = |k: usize| bands.get(k).map_or(0.0, |b| b.bounds.height());
            h(*a).total_cmp(&h(*b))
        })?;
        let (upper, lower) = split_band(contours, bands.get(k)?, missing + 1)?;
        bands.splice(k..=k, [upper, lower]);
    }
    Some(bands)
}

/// `band`를 맨 윗줄과 나머지로 가른다. 그 안에 많아야 `lines`줄이 있다고 본다.
fn split_band(contours: &[Contour], band: &Band, lines: usize) -> Option<(Band, Band)> {
    let members: Vec<(usize, Rect, f64)> = band.contours.iter().filter_map(|i| contours.get(*i).map(|c| (*i, c.bounds, c.area.abs()))).collect();
    let (top, height) = (band.bounds.y0, band.bounds.height());
    let pitch = height / lines as f64;
    // 첫 줄의 끝은 고르게 나눈 자리 앞뒤 40% 안에서 찾는다.
    let at = (0..=80)
        .map(|k| top + pitch * (0.6 + 0.01 * f64::from(k)))
        .filter(|y| *y < band.bounds.y1)
        .map(|y| {
            let crossed: f64 = members.iter().filter(|(_, b, _)| b.y0 < y && y < b.y1).map(|(_, b, _)| b.width() * (y - b.y0).min(b.y1 - y)).sum();
            (y, crossed, (y - top - pitch).abs())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)))?
        .0;
    let (upper, lower): (Vec<_>, Vec<_>) = members.iter().partition(|(_, b, _)| b.center().y < at);
    let ids = |v: Vec<&(usize, Rect, f64)>| v.into_iter().map(|m| m.0).collect::<Vec<_>>();
    Some((band_of(contours, ids(upper))?, band_of(contours, ids(lower))?))
}

// ---------------------------------------------------------------- 새 글자 놓기

/// 줄의 색으로 칠하는 글자 모양과, 글자 객체가 따로 가질 불투명도·혼합 모드.
fn char_style(paint: &LinePaint, font: &str, style: &str) -> (CharStyle, f32, BlendMode) {
    let ap = &paint.appearance;
    let mut out = CharStyle {
        font_family: font.to_owned(),
        font_style: style.to_owned(),
        size: 100.0,
        fill: ap.fill().filter(|f| f.visible).map_or(vectorcraft_color::Paint::None, |f| f.paint.clone()),
        ..Default::default()
    };
    let (mut opacity, mut blend) = (paint.opacity, paint.blend);
    if let Some(f) = ap.fill() {
        out.overprint_fill = f.overprint;
    }
    match ap.stroke().filter(|s| s.visible && !s.paint.is_none()) {
        Some(s) => {
            out.stroke = s.paint.clone();
            out.stroke_width = s.width;
            out.stroke_cap = s.cap;
            out.stroke_join = s.join;
            out.stroke_miter_limit = s.miter_limit;
            out.stroke_dash = s.dash.clone();
            out.stroke_align = s.align;
            out.overprint_stroke = s.overprint;
        }
        None => {
            out.stroke = vectorcraft_color::Paint::None;
            out.stroke_width = 0.0;
            // 칠에 걸린 불투명도·혼합 모드는 칠만 있으면 객체에 걸어도 같다.
            if let Some(f) = ap.fill() {
                opacity *= f.opacity;
                if blend == BlendMode::Normal {
                    blend = f.blend;
                }
            }
        }
    }
    (out, opacity, blend)
}

struct Fitted {
    text: TextObject,
    width_ratio: f64,
}

/// 글자가 실제로 찍히는 상자(글자 자리). 빈칸뿐이거나 그릴 모양이 없으면 None.
fn ink(t: &TextObject) -> Option<Rect> {
    let lay = vectorcraft_text::layout(FontDb::global(), t);
    let boxes = lay.glyphs.iter().filter(|g| !g.outline.elements().is_empty()).map(|g| g.outline.bounding_box());
    boxes.reduce(|a, b| a.union(b)).filter(|r| r.is_finite() && r.height() > 1e-6 && r.width() > 1e-6)
}

/// `text`를 `target`(세운 자리) 안에 놓는다: 찍히는 높이와 아랫변·왼쪽 끝이 같다.
fn fit_line(text: &str, style: CharStyle, target: Rect, fit: WidthFit, system_layout: bool) -> Option<Fitted> {
    let mut t = TextObject::point(Point::ORIGIN, text, style);
    t.para = super::create::new_type_para();
    t.para.justify = vectorcraft_doc::Justify::Left;
    t.system_layout = system_layout;
    let gaps = text.chars().count().saturating_sub(1) as f64;
    let set = |t: &mut TextObject, f: &dyn Fn(&mut CharStyle)| t.runs.iter_mut().for_each(|r| f(&mut r.style));
    let mut width_ratio = 1.0;
    // 크기를 맞춘 뒤 폭을 맞춘다. 글꼴 힌트나 폰트 치환으로 조금 어긋난 것은 다시 재어 줄인다.
    for round in 0..4 {
        let i = ink(&t)?;
        let by = target.height() / i.height();
        set(&mut t, &|s| s.size = (s.size * by).clamp(0.1, 10_000.0));
        let w = ink(&t)?.width();
        if round == 0 {
            width_ratio = w / target.width().max(1e-6);
        }
        match fit {
            WidthFit::Natural => {}
            WidthFit::Scale => {
                let by = target.width() / w;
                set(&mut t, &|s| s.h_scale = (s.h_scale * by).clamp(1.0, 1000.0));
            }
            WidthFit::Tracking if gaps > 0.0 => {
                set(&mut t, &|s| s.tracking = (s.tracking + (target.width() - w) / gaps / s.size * 1000.0).clamp(-300.0, 2000.0));
            }
            WidthFit::Tracking => {}
        }
    }
    let i = ink(&t)?;
    t.xf = Affine::translate((target.x0 - i.x0, target.y1 - i.y1));
    Some(Fitted { text: t, width_ratio })
}

// ---------------------------------------------------------------- 명령

fn turn_param(cmd: &str, p: &Value) -> Result<f64> {
    let turn = f64_or(p, "turn", 0.0);
    if [0.0, 90.0, 180.0, 270.0].contains(&turn) { Ok(turn) } else { Err(bad(cmd, "turn must be 0, 90, 180 or 270")) }
}

fn read_outlines(s: &mut Session, p: &Value) -> Result<Value> {
    let o = Outlines::read(s, turn_param("text.readOutlines", p)?)?;
    Ok(json!({
        "angle": o.degrees(),
        "lines": o.bands.iter().map(|b| json!({ "width": b.bounds.width(), "height": b.bounds.height() })).collect::<Vec<_>>(),
        "leftOut": o.left_out.iter().map(|i| i.0).collect::<Vec<_>>(),
    }))
}

/// 그룹 `n` 안에 보이는 것이 모두 `parts`이고, 그룹들이 안의 것을 있는 그대로 그리는가: 그러면 그룹째 숨기고 새 글자를
/// 그 위에 놓아도 같다.
fn holds_only(n: &Node, parts: &std::collections::HashSet<NodeId>) -> bool {
    if parts.contains(&n.id) || !n.visible {
        return true;
    }
    let NodeKind::Group { children, clip } = &n.kind else { return false };
    let mut extras = n.extras().clone();
    extras.type_outlines = false;
    n.opacity == 1.0
        && n.blend == BlendMode::Normal
        && *n.appearance == Appearance::default()
        && extras == NodeExtras::default()
        && children.iter().skip(usize::from(*clip)).all(|c| holds_only(c, parts))
}

fn from_outlines(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "text.fromOutlines";
    let text = p.get("text").and_then(Value::as_str).ok_or_else(|| bad(C, "text must be a string"))?;
    let lines = text_lines(text);
    if lines.is_empty() {
        return Err(bad(C, "text must not be empty"));
    }
    let font = p.get("font").and_then(Value::as_str).ok_or_else(|| bad(C, "font must be a font family"))?;
    let db = FontDb::global();
    let family = db.find_family(font).ok_or_else(|| other(format!("The font \"{font}\" is not installed")))?;
    let style = match p.get("style").and_then(Value::as_str) {
        Some(st) if db.styles(&family).iter().any(|k| k == st) => st.to_owned(),
        Some(st) => return Err(other(format!("The font \"{family}\" has no style \"{st}\""))),
        None => db.closest_style(&family).unwrap_or_else(|| "Regular".into()),
    };
    let fit = match p.get("fit").and_then(Value::as_str) {
        None | Some("none") => WidthFit::Natural,
        Some("scale") => WidthFit::Scale,
        Some("tracking") => WidthFit::Tracking,
        Some(_) => return Err(bad(C, "fit must be none, scale or tracking")),
    };
    let hidden_name = p.get("hiddenName").and_then(Value::as_str).unwrap_or(HIDDEN_NAME).to_owned();
    let roots = selected_roots(s)?;
    let doc = Arc::clone(&s.doc()?.doc);
    let read = Outlines::of(&doc, &roots, turn_param(C, p)?)?;
    let set = read.set(&lines, &family, &style, fit, doc.setup.system_layout)?;
    let bands = bands_for(&read.contours, &read.bands, lines.len()).unwrap_or_default();

    let ids: std::collections::HashSet<NodeId> = read.parts.iter().map(|p| p.id).collect();
    // 통째로 숨길 그룹: 고른 것(root) 가운데 안에 글자 윤곽선만 있는 그룹.
    let whole: Vec<NodeId> = roots.iter().copied().filter(|r| !ids.contains(r) && doc.node(*r).is_some_and(|n| holds_only(n, &ids))).collect();
    let holder = |part: NodeId| {
        let above = doc.ancestry(part).unwrap_or_default();
        whole.iter().copied().find(|w| above.contains(w)).unwrap_or(part)
    };
    let mut hidden: Vec<NodeId> = Vec::new();
    for part in &read.parts {
        let h = holder(part.id);
        if hidden.last() != Some(&h) && !hidden.contains(&h) {
            hidden.push(h);
        }
    }
    // 줄마다 그 줄의 윤곽선 가운데 맨 위에 그려지는 것 바로 위에 놓는다.
    let anchors: Vec<Option<NodeId>> = set
        .iter()
        .map(|l| {
            let band = bands.get(l.band)?;
            let last = band.contours.iter().filter_map(|i| read.contours.get(*i)).map(|c| c.part).max()?;
            read.parts.get(last).map(|p| holder(p.id))
        })
        .collect();
    let made = s.edit("Replace Outlines with Text", |d, sel| {
        let mut made = Vec::new();
        // 아랫줄부터 넣으면 같은 자리에 들어가는 줄들이 위에서 아래 차례로 남는다.
        for (l, anchor) in set.iter().zip(&anchors).rev() {
            let Some(anchor) = anchor else { return Err(other("The outlines are gone")) };
            let (parent, at, _) = d.position(*anchor).ok_or(EngineError::NoNode(*anchor))?;
            let id = d.alloc_id();
            let mut n = Node::new(id, NodeKind::Text(Box::new(l.text.clone())));
            n.opacity = l.opacity;
            n.blend = l.blend;
            d.insert(parent, at + 1, n)?;
            made.push(id);
        }
        made.reverse();
        for h in &hidden {
            let n = d.node_mut(*h).ok_or(EngineError::NoNode(*h))?;
            n.visible = false;
            if n.name.is_none() {
                n.name = Some(hidden_name.clone());
            }
        }
        sel.set(made.clone());
        Ok(made)
    })?;
    Ok(json!({
        "ids": made.iter().map(|i| i.0).collect::<Vec<_>>(),
        "hidden": hidden.iter().map(|i| i.0).collect::<Vec<_>>(),
        "leftOut": read.left_out.iter().map(|i| i.0).collect::<Vec<_>>(),
        "angle": read.degrees(),
        "lines": set
            .iter()
            .zip(&lines)
            .map(|(l, text)| json!({
                "text": text,
                "size": l.size,
                "hScale": l.h_scale,
                "tracking": l.tracking,
                "widthRatio": l.width_ratio,
                "mixedColors": l.mixed_colors,
            }))
            .collect::<Vec<_>>(),
    }))
}
