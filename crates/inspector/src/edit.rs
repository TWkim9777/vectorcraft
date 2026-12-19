//! 글자 수정(2단계)의 순수 규칙: 찾기, 저장 파일 이름, 글꼴에 없는 글자 확인, 저장 후 검사.
//! 문서를 실제로 바꾸는 일은 엔진 명령(`text.editRange`)이 하고, 여기서는 판단만 한다.

use crate::{ChangeLog, DocColorMode, DocumentSnapshot, EditCommand, EditRecord, InspectableKind, pt_to_mm};
use std::path::{Path, PathBuf};

/// 찾은 곳 하나. `start..end`는 글자 내용 안의 바이트 위치.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundMatch {
    pub node_id: u64,
    pub layer_name: String,
    pub artboard_index: usize,
    pub start: usize,
    pub end: usize,
    pub before: String,
    pub matched: String,
    pub after: String,
}

/// 파일 전체의 살아 있는(아웃라인 아닌) 글자에서 `query`를 모두 찾는다.
/// 같은 글자 객체 안에서는 뒤에서부터 바꿀 수 있도록 앞 위치부터 순서대로 돌려준다.
pub fn find_matches(snapshot: &DocumentSnapshot, query: &str, case_sensitive: bool) -> Vec<FoundMatch> {
    let q: Vec<char> = query.chars().collect();
    if q.is_empty() {
        return Vec::new();
    }
    let same = |a: char, b: char| a == b || (!case_sensitive && a.to_lowercase().eq(b.to_lowercase()));
    let mut out = Vec::new();
    for node in &snapshot.nodes {
        let InspectableKind::LiveText { content, .. } = &node.kind else { continue };
        let chars: Vec<(usize, char)> = content.char_indices().collect();
        let mut i = 0;
        while i + q.len() <= chars.len() {
            if q.iter().enumerate().all(|(k, qc)| same(chars[i + k].1, *qc)) {
                let start = chars[i].0;
                let end = chars.get(i + q.len()).map_or(content.len(), |c| c.0);
                let ctx_start = chars[i.saturating_sub(8)].0;
                let ctx_end = chars.get(i + q.len() + 8).map_or(content.len(), |c| c.0);
                out.push(FoundMatch {
                    node_id: node.node_id,
                    layer_name: node.layer_name.clone(),
                    artboard_index: node.artboard_index,
                    start,
                    end,
                    before: content[ctx_start..start].to_string(),
                    matched: content[start..end].to_string(),
                    after: content[end..ctx_end].to_string(),
                });
                i += q.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

/// 글꼴이 그릴 수 없는 글자(공백·제어 문자 제외, 중복 제거). `covers`는 글꼴에 그 글자가 있는지 알려 준다.
pub fn uncovered_chars(new_text: &str, covers: &dyn Fn(char) -> bool) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for c in new_text.chars() {
        if !c.is_whitespace() && !c.is_control() && !covers(c) && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// 새로 넣은 글자 중 `allowed`(파일이 글꼴 조각으로 들고 있는 글자)에 없는 것.
pub fn chars_outside(new_text: &str, allowed: &str) -> Vec<char> {
    uncovered_chars(new_text, &|c| allowed.contains(c))
}

/// 원본 파일 옆에 둘 새 파일 이름: `원래이름_수정.ai` / `원래이름_수정.pdf`.
/// 이미 있으면 `_수정2`, `_수정3`… 로 피한다. .ai와 .pdf만 받고, 원본과 같은 경로는 절대 돌려주지 않는다.
pub fn edited_path(original: &Path, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf, &'static str> {
    let ext = original.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    let ext = match ext.as_deref() {
        Some("ai") => "ai",
        Some("pdf") => "pdf",
        _ => return Err(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT),
    };
    let stem = original.file_stem().and_then(|s| s.to_str()).ok_or(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT)?;
    let dir = original.parent().unwrap_or_else(|| Path::new(""));
    for n in 1..1000u32 {
        let tag = if n == 1 { String::new() } else { n.to_string() };
        let candidate = dir.join(format!("{stem}_수정{tag}.{ext}"));
        if candidate != original && !exists(&candidate) {
            return Ok(candidate);
        }
    }
    Err(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT)
}


/// `.vectorcraft`를 비롯해 어떤 원본 파일에서 열었든 지정한 형식(`"ai"` 또는 `"pdf"`)의 `_수정` 새 파일 경로를 돌려준다.
/// 원본이 `.ai`나 `.pdf`이면 기본적으로 원래 확장자를 따르고, `.vectorcraft`이면 `preferred_ext`(`"ai"` 또는 `"pdf"`)로 저장한다.
pub fn edited_path_as(original: &Path, preferred_ext: &str, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf, &'static str> {
    let orig_ext = original.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    let ext = match orig_ext.as_deref() {
        Some("ai") => "ai",
        Some("pdf") => "pdf",
        Some("vectorcraft" | "drawcraft" | "vctemplate" | "svg") => {
            if preferred_ext.eq_ignore_ascii_case("ai") { "ai" } else { "pdf" }
        }
        _ => return Err(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT),
    };
    let stem = original.file_stem().and_then(|s| s.to_str()).ok_or(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT)?;
    let dir = original.parent().unwrap_or_else(|| Path::new(""));
    for n in 1..1000u32 {
        let tag = if n == 1 { String::new() } else { n.to_string() };
        let candidate = dir.join(format!("{stem}_수정{tag}.{ext}"));
        if candidate != original && !exists(&candidate) {
            return Ok(candidate);
        }
    }
    Err(crate::i18n_ko::KoStrings::ERR_SAVE_FORMAT)
}

impl ChangeLog {
    /// 수정 한 건을 목록 끝에 남긴다.
    pub fn push_replace(&mut self, timestamp: String, node_id: u64, before: String, after: String) {
        self.records.push(EditRecord { timestamp_utc: timestamp, command: EditCommand::ReplaceText { node_id, before_text: before, after_text: after } });
    }

    /// 마지막 수정 한 건을 목록에서 뺀다(되돌리기용).
    pub fn pop(&mut self) -> Option<EditRecord> {
        self.records.pop()
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }

    /// `바꾸기 전 → 후` 한 줄씩.
    pub fn lines(&self) -> Vec<String> {
        self.records
            .iter()
            .enumerate()
            .map(|(i, r)| match &r.command {
                EditCommand::ReplaceText { before_text, after_text, .. } => format!("{}. {} → {}", i + 1, before_text.replace('\n', " / "), after_text.replace('\n', " / ")),
            })
            .collect()
    }
}

/// 저장한 파일과 원본을 견줄 때 보는 값.
#[derive(Debug, Clone, PartialEq)]
pub struct Fingerprint {
    pub layer_names: Vec<String>,
    pub color_mode: Option<DocColorMode>,
    pub width_mm: f64,
    pub height_mm: f64,
}

impl Fingerprint {
    pub fn of(snapshot: &DocumentSnapshot) -> Self {
        Self { layer_names: snapshot.layer_names.clone(), color_mode: snapshot.color_mode, width_mm: snapshot.width_mm, height_mm: snapshot.height_mm }
    }
}

/// 원본과 달라진 점을 한국어 문장으로. 비어 있으면 같은 것이다.
pub fn verify_saved(original: &Fingerprint, saved: &Fingerprint) -> Vec<String> {
    let mut out = Vec::new();
    if original.layer_names != saved.layer_names {
        out.push(format!("레이어가 다릅니다 (원본 {}개 → 저장본 {}개)", original.layer_names.len(), saved.layer_names.len()));
    }
    if original.color_mode != saved.color_mode {
        let name = |m: Option<DocColorMode>| match m {
            Some(DocColorMode::Cmyk) => "CMYK",
            Some(DocColorMode::Rgb) => "RGB",
            None => "알 수 없음",
        };
        out.push(format!("색상 모드가 다릅니다 (원본 {} → 저장본 {})", name(original.color_mode), name(saved.color_mode)));
    }
    let (dw, dh) = ((original.width_mm - saved.width_mm).abs(), (original.height_mm - saved.height_mm).abs());
    if dw > 0.1 || dh > 0.1 {
        out.push(format!(
            "문서 크기가 다릅니다 (원본 {:.1}×{:.1} mm → 저장본 {:.1}×{:.1} mm)",
            original.width_mm, original.height_mm, saved.width_mm, saved.height_mm
        ));
    }
    out
}

/// pt 단위 면적 크기를 mm로 (패널 표시용).
pub fn size_mm(width_pt: f64, height_pt: f64) -> (f64, f64) {
    (pt_to_mm(width_pt), pt_to_mm(height_pt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InspectableNode;

    fn snap(texts: &[&str]) -> DocumentSnapshot {
        DocumentSnapshot {
            nodes: texts
                .iter()
                .enumerate()
                .map(|(i, t)| InspectableNode {
                    node_id: i as u64,
                    artboard_index: 0,
                    layer_name: "레이어 1".into(),
                    bounds_pt: [0.0; 4],
                    kind: InspectableKind::LiveText { content: (*t).into(), font_family: "F".into(), font_size_pt: 8.0, glyph_height_pt: 6.0, font_installed: true },
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn finds_every_place_in_every_text_with_byte_ranges_that_slice_back() {
        let s = snap(&["알코올 4.5% 알코올", "없음", "ABC abc"]);
        let m = find_matches(&s, "알코올", true);
        assert_eq!(m.len(), 2);
        assert!(m.iter().all(|f| f.matched == "알코올"));
        assert_eq!(find_matches(&s, "abc", false).len(), 2);
        assert_eq!(find_matches(&s, "abc", true).len(), 1);
    }

    #[test]
    fn edited_name_never_hits_the_original_or_an_existing_file() {
        let orig = Path::new("C:/a/라벨.ai");
        assert_eq!(edited_path(orig, &|_| false).unwrap(), Path::new("C:/a/라벨_수정.ai"));
        let taken = Path::new("C:/a/라벨_수정.ai");
        assert_ne!(edited_path(orig, &|p| p == taken).unwrap(), taken);
        assert!(edited_path(Path::new("x.svg"), &|_| false).is_err());
    }

    #[test]
    fn verify_names_each_difference() {
        let a = Fingerprint { layer_names: vec!["a".into()], color_mode: Some(DocColorMode::Cmyk), width_mm: 100.0, height_mm: 50.0 };
        assert!(verify_saved(&a, &a.clone()).is_empty());
        let b = Fingerprint { layer_names: vec![], color_mode: Some(DocColorMode::Rgb), width_mm: 101.0, ..a.clone() };
        assert_eq!(verify_saved(&a, &b).len(), 3);
    }
    #[test]
    fn vectorcraft_file_exports_to_chosen_edited_format() {
        let vc = Path::new("C:/a/샘플.vectorcraft");
        assert_eq!(edited_path_as(vc, "ai", &|_| false).unwrap(), Path::new("C:/a/샘플_수정.ai"));
        assert_eq!(edited_path_as(vc, "pdf", &|_| false).unwrap(), Path::new("C:/a/샘플_수정.pdf"));
    }
}