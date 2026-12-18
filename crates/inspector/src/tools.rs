use crate::{i18n_ko::KoStrings, pt_to_mm, DocumentSnapshot, InspectableKind, InspectableNode};

#[derive(Debug, Clone, Default)]
pub struct RulerTool {
    pub start_pt: Option<[f64; 2]>,
    pub end_pt: Option<[f64; 2]>,
}

impl RulerTool {
    pub fn distance_mm(&self) -> Option<f64> {
        let s = self.start_pt?;
        let e = self.end_pt?;
        let dx = e[0] - s[0];
        let dy = e[1] - s[1];
        Some(pt_to_mm((dx * dx + dy * dy).sqrt()))
    }
}

#[derive(Debug, Clone)]
pub struct ObjectInspectionInfo {
    pub width_mm: f64,
    pub height_mm: f64,
    pub text_status: TextInspectionStatus,
}

#[derive(Debug, Clone)]
pub enum TextInspectionStatus {
    Live {
        font_family: String,
        size_pt: f64,
        glyph_height_mm: f64,
    },
    OutlinedLabel(&'static str),
    NonText,
}

pub fn inspect_node(node: &InspectableNode) -> ObjectInspectionInfo {
    let w_pt = (node.bounds_pt[2] - node.bounds_pt[0]).abs();
    let h_pt = (node.bounds_pt[3] - node.bounds_pt[1]).abs();

    let text_status = match &node.kind {
        InspectableKind::LiveText {
            font_family,
            font_size_pt,
            glyph_height_pt,
            ..
        } => TextInspectionStatus::Live {
            font_family: font_family.clone(),
            size_pt: *font_size_pt,
            glyph_height_mm: pt_to_mm(*glyph_height_pt),
        },
        InspectableKind::OutlinedOrVectorPath => {
            TextInspectionStatus::OutlinedLabel(KoStrings::TEXT_OUTLINED)
        }
        InspectableKind::RasterImage => TextInspectionStatus::NonText,
    };

    ObjectInspectionInfo {
        width_mm: pt_to_mm(w_pt),
        height_mm: pt_to_mm(h_pt),
        text_status,
    }
}

pub fn find_small_text_nodes(
    snapshot: &DocumentSnapshot,
    threshold_pt: f64,
) -> Vec<&InspectableNode> {
    snapshot
        .nodes
        .iter()
        .filter(|n| match &n.kind {
            InspectableKind::LiveText { font_size_pt, .. } => *font_size_pt < threshold_pt,
            _ => false,
        })
        .collect()
}
