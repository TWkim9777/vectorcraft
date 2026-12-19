#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]
pub mod compare;
pub mod edit;
pub mod i18n_ko;
pub mod markup;
pub mod tools;

use serde::{Deserialize, Serialize};

pub const PT_TO_MM: f64 = 25.4 / 72.0;

#[inline]
pub fn pt_to_mm(pt: f64) -> f64 {
    pt * PT_TO_MM
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocColorMode {
    Cmyk,
    Rgb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectableNode {
    pub node_id: u64,
    pub artboard_index: usize,
    pub layer_name: String,
    pub bounds_pt: [f64; 4],
    pub kind: InspectableKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InspectableKind {
    LiveText {
        content: String,
        font_family: String,
        font_size_pt: f64,
        glyph_height_pt: f64,
        font_installed: bool,
    },
    OutlinedOrVectorPath,
    RasterImage,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentSnapshot {
    pub source_path: Option<std::path::PathBuf>,
    pub width_mm: f64,
    pub height_mm: f64,
    pub color_mode: Option<DocColorMode>,
    pub missing_fonts: Vec<String>,
    pub nodes: Vec<InspectableNode>,
    pub layer_names: Vec<String>,
}

// 2단계 예비 구조 (1단계에서는 원본 변경 비활성)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EditCommand {
    ReplaceText {
        node_id: u64,
        before_text: String,
        after_text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditRecord {
    pub timestamp_utc: String,
    pub command: EditCommand,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangeLog {
    pub(crate) records: Vec<EditRecord>,
}

impl ChangeLog {
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn records(&self) -> &[EditRecord] {
        &self.records
    }
}

/// 윤곽선(아웃라인) 영역 높이(mm)로부터 예상 글자 크기(pt)를 계산한다.
/// 라벨 인쇄 기준 대략적인 캡/한글 높이 비율(0.72)을 반영한 추정치다.
pub fn estimated_outlined_pt(height_mm: f64) -> f64 {
    let pt = height_mm * 2.8346456692913385;
    (pt / 0.72).max(0.0)
}

/// 추후 OCR 엔진 연결을 위한 보조 구조체(현재는 로컬 크레이트 의존성 없이 자리만 마련).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcrCandidate {
    pub text: String,
    pub confidence_pct: u8,
}

pub fn ocr_candidate_stub() -> Option<OcrCandidate> {
    None
}
