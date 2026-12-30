//! The art of the stored brushes (a scatter or art brush's art, a pattern brush's tiles) as stored
//! art of the document ([`Document::mounted_art`]): set on the document while a command looks it up
//! by id or changes it, then written back into the library entries whose art changed. The Links
//! panel finds the images and placed documents in that art this way.

use std::sync::Arc;

use serde_json::{Value, json};
use vectorcraft_doc::{Document, Node, NodeKind};

use crate::{Brush, BrushKind, DOC_KEY};

/// The brushes of a document's stored library whose art holds images or placed documents.
#[derive(Default)]
pub struct StoredArt {
    entries: Vec<Entry>,
    /// How many entries the stored library had when it was read.
    read_entries: usize,
}

/// A library entry whose brush's art holds images or placed documents.
struct Entry {
    /// Its index in the stored library.
    slot: usize,
    /// The entry as it was read.
    raw: Value,
    brush: Brush,
    /// The brush's art ([`Brush::art`]), each root with the `owner` the Links panel names for it.
    art: Vec<(Arc<Node>, Value)>,
}

/// What names each root of [`Brush::art`] among the brush's art: a pattern brush's tile, in the
/// same order; nothing for the one root of a scatter or art brush.
fn tiles(b: &Brush) -> Vec<Option<&'static str>> {
    match &b.kind {
        BrushKind::Pattern(p) => std::iter::once(Some("side"))
            .chain(
                [
                    (p.outer_corner.is_some(), "outerCorner"),
                    (p.inner_corner.is_some(), "innerCorner"),
                    (p.start.is_some(), "start"),
                    (p.end.is_some(), "end"),
                ]
                .into_iter()
                .filter(|(held, _)| *held)
                .map(|(_, tile)| Some(tile)),
            )
            .collect(),
        _ => vec![None],
    }
}

/// Whether `n` or its subtree, opacity-mask art included, holds an image or a placed document.
pub(crate) fn holds_files(n: &Node) -> bool {
    let mut found = false;
    vectorcraft_doc::swatches::walk_with_masks(n, &mut |c| found |= matches!(c.kind, NodeKind::Image(_) | NodeKind::PlacedDocument(_)));
    found
}

/// Whether the stored entry `raw` can hold an image or a placed document: whether anything in it is tagged as one
/// ([`NodeKind`]'s `type`). It reads no brush, so an entry it lets through may still hold none ([`holds_files`]).
fn may_hold_files(raw: &Value) -> bool {
    match raw {
        Value::Array(list) => list.iter().any(may_hold_files),
        Value::Object(map) => {
            map.get("type").and_then(Value::as_str).is_some_and(|t| t == "image" || t == "placeddocument") || map.values().any(may_hold_files)
        }
        _ => false,
    }
}

impl StoredArt {
    /// The brushes of `doc`'s stored library whose art holds an image or a placed document (opacity
    /// masks included). An entry that does not read as a brush is left out, and so is left as it
    /// is. A root's owner is
    /// `{kind: "brush", name, index, tile?}`, with the name and index the brush has in the library as
    /// the Brushes panel lists it ([`crate::library`], a repeated name numbered).
    pub fn read(doc: &Document) -> Self {
        let Some(stored) = doc.unknown.get(DOC_KEY) else { return Self::default() };
        let Some(list) = stored.as_array() else { return Self::default() };
        // 한국어판: 브러시 목록을 통째로 읽는 데는 수백 ms가 든다(수백 개의 그림을 JSON에서 만든다). 연결 상태 점검이 끌기
        // 도중에도 이것을 부르므로, 이미지나 연결 파일이 들어 있을 수 없는 목록은 읽지 않는다.
        if !list.iter().any(may_hold_files) {
            return Self { entries: vec![], read_entries: list.len() };
        }
        let listed = crate::parse_library(stored);
        let parsed = list.iter().enumerate().filter_map(|(slot, raw)| Brush::from_json(raw.clone()).ok().map(|b| (slot, raw, b)));
        let mut entries = vec![];
        for (index, (slot, raw, brush)) in parsed.enumerate() {
            if !brush.art().into_iter().any(holds_files) {
                continue;
            }
            let name = listed.get(index).map_or(brush.name.as_str(), |b| b.name.as_str());
            let art: Vec<(Arc<Node>, Value)> = brush
                .art()
                .into_iter()
                .zip(tiles(&brush))
                .map(|(n, tile)| {
                    let mut owner = json!({ "kind": "brush", "name": name, "index": index });
                    if let Some(tile) = tile {
                        owner["tile"] = json!(tile);
                    }
                    (Arc::new(n.clone()), owner)
                })
                .collect();
            if !art.is_empty() {
                entries.push(Entry { slot, raw: raw.clone(), brush, art });
            }
        }
        Self { entries, read_entries: list.len() }
    }

    /// Gives the objects of the stored brushes' art that holds images or placed documents ids of
    /// their own in `doc`'s library, as [`Self::mount`] gives them, and writes the brushes whose
    /// ids changed back. Does nothing while art is set on `doc` ([`Document::mounted_art`]).
    pub fn persist_ids(doc: &mut Document) {
        if !doc.mounted_art.is_empty() {
            return;
        }
        let art = Self::read(doc);
        if !art.is_empty() {
            art.mount(doc);
            art.write_entries(doc);
        }
    }

    /// No stored brush's art holds an image or a placed document.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sets the art on `doc` as [`Document::mounted_art`], each object with an id of its own
    /// ([`Document::number_mounted_art`]: an id another stored object has, or none, is replaced, and
    /// the id counter stands above them all).
    pub fn mount(&self, doc: &mut Document) {
        doc.mounted_art = self.entries.iter().flat_map(|e| e.art.iter().cloned()).collect();
        doc.number_mounted_art();
    }

    /// Sets the art on `doc` as [`Document::mounted_art`] with the ids it is stored with, the id
    /// counter left as it is: what a save looks through, writing back only the brushes whose art it
    /// changed ([`Self::write_back`]).
    pub fn mount_as_stored(&self, doc: &mut Document) {
        doc.mounted_art = self.entries.iter().flat_map(|e| e.art.iter().cloned()).collect();
    }

    /// Takes [`Document::mounted_art`] off `doc` and writes each brush whose art changed (new ids
    /// included) back into its library entry: the entry at its index when that entry is as it was
    /// read or reads as the brush as it was apart from its name, else the first entry that reads as
    /// the brush as it was, else the first that does apart from its name. An entry found apart from
    /// its name keeps that name (the library was written again meanwhile, as placing a document's
    /// brushes into it does, numbering a repeated name). The other entries are left as
    /// they are. Then the art of brushes added meanwhile gets ids of its own
    /// ([`Self::persist_ids`]).
    pub fn write_back(self, doc: &mut Document) {
        let read_entries = self.read_entries;
        self.write_entries(doc);
        if doc.unknown.get(DOC_KEY).and_then(Value::as_array).map(Vec::len) != Some(read_entries) {
            Self::persist_ids(doc);
        }
    }

    /// [`Self::write_back`] without giving ids to the art of brushes added meanwhile.
    fn write_entries(self, doc: &mut Document) {
        let mut mounted = std::mem::take(&mut doc.mounted_art).into_iter();
        let mut changed = vec![];
        for e in self.entries {
            let now: Vec<Arc<Node>> = mounted.by_ref().take(e.art.len()).map(|(n, _)| n).collect();
            if now.len() != e.art.len() || now.iter().zip(&e.art).all(|(a, (b, _))| Arc::ptr_eq(a, b)) {
                continue;
            }
            let mut brush = e.brush.clone();
            for (slot, art) in brush.art_mut().into_iter().zip(now) {
                *slot = Arc::unwrap_or_clone(art);
            }
            changed.push((e.slot, e.raw, e.brush, brush));
        }
        let Some(list) = doc.unknown.get_mut(DOC_KEY).and_then(Value::as_array_mut) else { return };
        for (slot, raw, was, mut brush) in changed {
            // The entry's name when it reads as `was` apart from its name.
            let name_of = |entry: &Value| {
                Brush::from_json(entry.clone()).ok().and_then(|mut b| {
                    let name = std::mem::replace(&mut b.name, was.name.clone());
                    (b == was).then_some(name)
                })
            };
            let at = match list.get(slot) {
                Some(entry) if *entry == raw || name_of(entry).is_some() => Some(slot),
                _ => list.iter().position(|e| name_of(e).as_ref() == Some(&was.name)).or_else(|| list.iter().position(|e| name_of(e).is_some())),
            };
            let Some(entry) = at.and_then(|i| list.get_mut(i)) else { continue };
            if let Some(name) = name_of(entry) {
                brush.name = name;
            }
            if let Ok(v) = serde_json::to_value(&brush) {
                *entry = v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use vectorcraft_doc::Document;

    use super::{StoredArt, may_hold_files};
    use crate::{DOC_KEY, defaults, library, store};

    /// 이미지가 없는 브러시 목록은 읽지 않고 넘어가고, 이미지·연결 파일은 깊이 들어 있어도 알아본다.
    #[test]
    fn only_entries_that_can_hold_files_are_read() {
        let mut doc = Document::new(100.0, 100.0);
        store(&mut doc, defaults());
        let read = StoredArt::read(&doc);
        assert!(read.is_empty());
        assert_eq!(read.read_entries, defaults().len());
        for (tag, holds) in [("image", true), ("placeddocument", true), ("path", false)] {
            let entry = json!({"type": "art", "art": {"kind": {"type": "group", "children": [{"kind": {"type": tag}}]}}});
            assert_eq!(may_hold_files(&entry), holds, "{tag}");
        }
        assert!(!may_hold_files(&Value::Null));
    }

    /// 마지막으로 읽은 목록을 다시 쓰더라도, 바뀐 목록과 다른 문서의 목록은 그대로 보인다.
    #[test]
    fn a_changed_library_is_read_again() {
        let mut doc = Document::new(100.0, 100.0);
        store(&mut doc, defaults());
        let first = library(&doc);
        assert_eq!(library(&doc), first);
        let same = doc.clone();
        let mut brushes = first.clone();
        brushes[0].name = "Renamed 1".into();
        store(&mut doc, &brushes);
        assert_eq!(library(&doc)[0].name, "Renamed 1");
        assert_eq!(library(&same), first);
        doc.unknown.remove(DOC_KEY);
        assert_eq!(library(&doc).len(), defaults().len());
    }
}
