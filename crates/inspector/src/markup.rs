use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkupShapeKind {
    Rectangle,
    Circle,
    Arrow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkupItem {
    pub number: usize,
    pub artboard_index: usize,
    pub shape: MarkupShapeKind,
    pub start_pt: [f64; 2],
    pub end_pt: [f64; 2],
    pub color_rgba: [u8; 4],
    pub memo: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MarkupDocument {
    pub target_filename: String,
    pub items: Vec<MarkupItem>,
}

impl MarkupDocument {
    pub const DEFAULT_RED: [u8; 4] = [229, 57, 53, 255];

    pub fn sidecar_path_for(source_file: &Path) -> PathBuf {
        let mut os = source_file.as_os_str().to_owned();
        os.push(".markup.json");
        PathBuf::from(os)
    }

    pub fn add_item(
        &mut self,
        artboard_index: usize,
        shape: MarkupShapeKind,
        start_pt: [f64; 2],
        end_pt: [f64; 2],
        memo: String,
    ) {
        let next_num = self.items.len() + 1;
        self.items.push(MarkupItem {
            number: next_num,
            artboard_index,
            shape,
            start_pt,
            end_pt,
            color_rgba: Self::DEFAULT_RED,
            memo,
        });
    }

    pub fn renumber(&mut self) {
        for (idx, item) in self.items.iter_mut().enumerate() {
            item.number = idx + 1;
        }
    }

    pub fn save_sidecar(&self, source_file: &Path) -> Result<PathBuf, std::io::Error> {
        let out_path = Self::sidecar_path_for(source_file);
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&out_path, json)?;
        Ok(out_path)
    }

    pub fn load_sidecar(source_file: &Path) -> Result<Option<Self>, std::io::Error> {
        let path = Self::sidecar_path_for(source_file);
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(path)?;
        let doc = serde_json::from_str(&text)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        Ok(Some(doc))
    }
}
