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
