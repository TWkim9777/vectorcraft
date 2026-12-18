//! 글자 수정 (다음 단계에서 채운다).

use egui::Ui;
use vectorcraft_inspector::DocumentSnapshot;

use crate::VectorcraftApp;

#[derive(Clone, Debug, Default)]
pub struct State {}

pub fn show(_app: &mut VectorcraftApp, ui: &mut Ui, _snap: &DocumentSnapshot) {
    ui.label("준비 중입니다.");
}
