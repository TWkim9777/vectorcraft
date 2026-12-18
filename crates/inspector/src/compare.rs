use crate::{pt_to_mm, DocumentSnapshot, InspectableKind};
use image::RgbaImage;
use rxing::{
    common::HybridBinarizer, BinaryBitmap, BufferedImageLuminanceSource, MultiFormatReader, Reader,
};
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone)]
pub struct VisualDiffRegion {
    pub index: usize,
    pub x_px: u32,
    pub y_px: u32,
    pub width_px: u32,
    pub height_px: u32,
}

pub fn diff_rendered_revisions(
    old_img: &RgbaImage,
    new_img: &RgbaImage,
    tile_size: u32,
) -> Vec<VisualDiffRegion> {
    let w = old_img.width().min(new_img.width());
    let h = old_img.height().min(new_img.height());
    let step = tile_size.max(16);
    let mut regions = Vec::new();

    let mut ty = 0;
    while ty < h {
        let mut tx = 0;
        while tx < w {
            let max_y = (ty + step).min(h);
            let max_x = (tx + step).min(w);
            let mut changed = false;

            'tile: for y in ty..max_y {
                for x in tx..max_x {
                    let p1 = old_img.get_pixel(x, y).0;
                    let p2 = new_img.get_pixel(x, y).0;
                    if p1 != p2 {
                        changed = true;
                        break 'tile;
                    }
                }
            }

            if changed {
                let idx = regions.len() + 1;
                regions.push(VisualDiffRegion {
                    index: idx,
                    x_px: tx,
                    y_px: ty,
                    width_px: max_x - tx,
                    height_px: max_y - ty,
                });
            }
            tx += step;
        }
        ty += step;
    }
    regions
}

#[derive(Debug, Clone)]
pub enum CharDiffKind {
    MissingInLabel(String),
    ExtraInLabel(String),
    WhitespaceMismatch { expected: String, actual: String },
}

#[derive(Debug, Clone)]
pub struct SpecTextCheckReport {
    pub has_outlined_paths: bool,
    pub extracted_text_empty: bool,
    pub diffs: Vec<CharDiffKind>,
}

pub fn compare_label_text_with_spec(
    snapshot: &DocumentSnapshot,
    reference_spec: &str,
) -> SpecTextCheckReport {
    let mut label_buf = String::new();
    let mut has_outlined_paths = false;

    for node in &snapshot.nodes {
        match &node.kind {
            InspectableKind::LiveText { content, .. } => {
                if !label_buf.is_empty() {
                    label_buf.push('\n');
                }
                label_buf.push_str(content);
            }
            InspectableKind::OutlinedOrVectorPath => {
                has_outlined_paths = true;
            }
            InspectableKind::RasterImage => {}
        }
    }

    let norm_ref = reference_spec.replace('\t', " ").replace("\r\n", "\n");
    let norm_lbl = label_buf.replace('\t', " ").replace("\r\n", "\n");

    if norm_lbl.trim().is_empty() {
        return SpecTextCheckReport {
            has_outlined_paths,
            extracted_text_empty: true,
            diffs: Vec::new(),
        };
    }

    let diff = TextDiff::from_chars(&norm_ref, &norm_lbl);
    let mut diffs = Vec::new();

    for change in diff.iter_all_changes() {
        let val = change.value().to_string();
        match change.tag() {
            ChangeTag::Equal => {}
            ChangeTag::Delete => {
                if val.chars().all(char::is_whitespace) {
                    diffs.push(CharDiffKind::WhitespaceMismatch {
                        expected: val,
                        actual: String::new(),
                    });
                } else {
                    diffs.push(CharDiffKind::MissingInLabel(val));
                }
            }
            ChangeTag::Insert => {
                if val.chars().all(char::is_whitespace) {
                    diffs.push(CharDiffKind::WhitespaceMismatch {
                        expected: String::new(),
                        actual: val,
                    });
                } else {
                    diffs.push(CharDiffKind::ExtraInLabel(val));
                }
            }
        }
    }

    SpecTextCheckReport {
        has_outlined_paths,
        extracted_text_empty: false,
        diffs,
    }
}

#[derive(Debug, Clone)]
pub struct BarcodeCheckResult {
    pub text: String,
    pub format_name: String,
    pub width_mm: f64,
    pub height_mm: f64,
}

pub fn decode_barcode_from_render(
    rendered: &image::DynamicImage,
    render_dpi: f64,
) -> Option<BarcodeCheckResult> {
    let lum = BufferedImageLuminanceSource::new(rendered.clone());
    let mut bitmap = BinaryBitmap::new(HybridBinarizer::new(lum));
    let mut reader = MultiFormatReader::default();
    let res = reader.decode(&mut bitmap).ok()?;

    let pts = res.getRXingResultPoints();
    let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
    let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
    for p in pts {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }

    let px_to_pt = if render_dpi > 0.0 { 72.0 / render_dpi } else { 1.0 };
    let width_mm = if max_x > min_x {
        pt_to_mm(f64::from(max_x - min_x) * px_to_pt)
    } else {
        0.0
    };
    let height_mm = if max_y > min_y {
        pt_to_mm(f64::from(max_y - min_y) * px_to_pt)
    } else {
        0.0
    };

    Some(BarcodeCheckResult {
        text: res.getText().to_string(),
        format_name: format!("{:?}", res.getBarcodeFormat()),
        width_mm,
        height_mm,
    })
}
