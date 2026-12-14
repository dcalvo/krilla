//! Destinations in a PDF document.
//!
//! In some cases, you might want to refer to other locations within the same document, for
//! example when defining the outline, or when link to a different section in the document
//! from a link. To achieve this, you can use destinations, which are associated with a page
//! and a specific location on that page, or (PDF 2.0) with an element of the tag tree.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use pdf_writer::{Name, Obj, Ref, Str};
use tiny_skia_path::Transform;

use crate::chunk_container::ChunkContainer;
use crate::error::{KrillaError, KrillaResult};
use crate::geom::Point;
use crate::serialize::SerializeContext;
use crate::tagging::TagId;

/// The type of destination.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum Destination {
    /// An XYZ destination.
    Xyz(XyzDestination),
    /// A named destination.
    Named(NamedDestination),
    /// A structure destination (PDF 2.0).
    Structure(StructureDestination),
}

impl Destination {
    /// Writes the destination as a page destination; a structure destination writes its
    /// fallback (its element goes in a `GoTo` action's `/SD`: see [`Self::serialize_goto`]).
    pub(crate) fn serialize(&self, sc: &mut SerializeContext, buffer: Obj) -> KrillaResult<()> {
        match self {
            Destination::Xyz(xyz) => {
                let ref_ = sc.register_xyz_destination(xyz.clone());
                buffer.primitive(ref_);

                Ok(())
            }
            Destination::Named(named) => named.serialize(sc, buffer),
            Destination::Structure(sd) => {
                let ref_ = sc.register_xyz_destination(sd.fallback.clone());
                buffer.primitive(ref_);

                Ok(())
            }
        }
    }

    /// The id of the element a structure destination leads to.
    pub(crate) fn structure_element(&self) -> Option<&TagId> {
        match self {
            Destination::Structure(sd) => Some(&sd.tag_id),
            _ => None,
        }
    }

    /// Whether the destination needs a `GoTo` action to be written in full: a structure
    /// destination in a document that writes them, whose `/SD` only an action can carry.
    pub(crate) fn needs_goto(&self, sc: &SerializeContext) -> bool {
        matches!(self, Destination::Structure(_)) && sc.writes_structure_destinations()
    }

    /// Writes the entries of a `GoTo` action to this destination: `/D`, and for a structure
    /// destination in a document that writes them, `/SD` too.
    pub(crate) fn serialize_goto(
        &self,
        sc: &mut SerializeContext,
        action: &mut pdf_writer::writers::Action,
    ) -> KrillaResult<()> {
        self.serialize(sc, action.insert(Name(b"D")))?;

        if let Destination::Structure(sd) = self {
            if sc.writes_structure_destinations() {
                let elem_ref = sc.tag_id_ref(&sd.tag_id);
                let (x, y) = sd.fallback.pdf_point(sc);
                action
                    .insert(Name(b"SD"))
                    .start::<pdf_writer::writers::Destination>()
                    .page(elem_ref)
                    .xyz(x, y, None);
            }
        }

        Ok(())
    }
}

/// A destination pointing at an element of the tag tree, identified by its [`TagId`]: a
/// structure destination (PDF 2.0, see ISO 32000-2:2020, 12.3.2.3), with a page destination
/// to fall back on.
///
/// In a tagged PDF 2.0 document it is written as a `GoTo` action carrying both: `/SD`, the
/// element, which takes precedence, and `/D`, the fallback, for viewers that don't know
/// structure destinations. PDF/UA-2 requires every destination within the document to be a
/// structure destination (8.8). In an earlier PDF version only the fallback is written, unless
/// [`SerializeSettings::structure_destinations_before_pdf20`] asks for both there too; with
/// tagging disabled, only the fallback. An outline item leads to the element in any tagged
/// document, through its `/SE` entry (PDF 1.3).
///
/// [`SerializeSettings::structure_destinations_before_pdf20`]: crate::SerializeSettings::structure_destinations_before_pdf20
///
/// The tag tree must hold an element with this id, otherwise export fails with
/// [`KrillaError::UnknownTagId`].
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct StructureDestination {
    tag_id: TagId,
    fallback: XyzDestination,
}

impl From<StructureDestination> for Destination {
    fn from(val: StructureDestination) -> Self {
        Destination::Structure(val)
    }
}

impl StructureDestination {
    /// Create a new structure destination to the element with the id `tag_id`, falling back
    /// on `fallback`: usually where the element starts on its page. The fallback's point is
    /// also the position given in the `/SD` array.
    pub fn new(tag_id: TagId, fallback: XyzDestination) -> Self {
        Self { tag_id, fallback }
    }
}

/// A destination associated with a name.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub struct NamedDestination {
    pub(crate) name: Arc<String>,
    pub(crate) xyz_dest: Arc<XyzDestination>,
}

impl From<NamedDestination> for Destination {
    fn from(val: NamedDestination) -> Self {
        Destination::Named(val)
    }
}

impl NamedDestination {
    /// Create a new named destination.
    ///
    /// When used as part of a link annotation, the destination will be automatically registered
    /// with the [`Document`](crate::Document).
    ///
    /// That said, you can also manually register a destination without linking to it by calling
    /// [`Document::register_named_destination`](crate::Document::register_named_destination).
    pub fn new(name: String, xyz_dest: XyzDestination) -> Self {
        Self {
            name: Arc::new(name),
            xyz_dest: Arc::new(xyz_dest),
        }
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        destination: Obj,
    ) -> KrillaResult<()> {
        sc.register_named_destination(self.clone())
            .ok_or_else(|| KrillaError::DuplicateNamedDestination(Arc::clone(&self.name)))?;
        destination.primitive(Str(self.name.as_bytes()));

        Ok(())
    }
}

#[derive(Debug)]
struct XyzDestRepr {
    page_index: usize,
    point: Point,
}

impl Hash for XyzDestRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.page_index.hash(state);
        self.point.x.to_bits().hash(state);
        self.point.y.to_bits().hash(state);
    }
}

impl PartialEq for XyzDestRepr {
    fn eq(&self, other: &Self) -> bool {
        self.page_index == other.page_index
            && self.point.x == other.point.x
            && self.point.y == other.point.y
    }
}

impl Eq for XyzDestRepr {}

/// A destination pointing to a specific location at a specific page.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct XyzDestination(Arc<XyzDestRepr>);

impl From<XyzDestination> for Destination {
    fn from(val: XyzDestination) -> Self {
        Destination::Xyz(val)
    }
}

impl XyzDestination {
    /// Create a new XYZ destination. `page_index` should be the index (i.e. number) of the
    /// target page, and point indicates the specific location on that page that should be
    /// targeted. If the `page_index` is out of range, export will panic.
    pub fn new(page_index: usize, point: Point) -> Self {
        Self(Arc::new(XyzDestRepr { page_index, point }))
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) {
        let chunk = &mut chunk_container.non_stream.destinations;
        let destination = chunk.destination(root_ref);

        let page_info = sc.page_infos().get(self.0.page_index).unwrap_or_else(|| {
            panic!(
                "attempted to link to page {}, but document only has {} pages",
                self.0.page_index + 1,
                sc.page_infos().len()
            )
        });

        let page_ref = page_info.ref_();
        let (x, y) = self.pdf_point(sc);

        destination.page(page_ref).xyz(x, y, None);
    }

    /// The point in the target page's PDF coordinates (y up).
    pub(crate) fn pdf_point(&self, sc: &SerializeContext) -> (f32, f32) {
        let page_size = sc
            .page_infos()
            .get(self.0.page_index)
            .unwrap_or_else(|| {
                panic!(
                    "attempted to link to page {}, but document only has {} pages",
                    self.0.page_index + 1,
                    sc.page_infos().len()
                )
            })
            .height();

        let mut mapped_point = self.0.point.to_tsp();
        // Convert to PDF coordinates
        let invert_transform = Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, page_size);
        invert_transform.map_point(&mut mapped_point);

        (mapped_point.x, mapped_point.y)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::annotation::{LinkAnnotation, Target};
    use crate::error::KrillaError;
    use crate::geom::{Point, Rect};
    use crate::Document;

    use super::{NamedDestination, XyzDestination};

    #[test]
    fn named_duplicate_rejected() {
        let mut document = Document::new();
        assert_eq!(
            document.register_named_destination(NamedDestination::new(
                "same".to_string(),
                XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
            )),
            Some(())
        );
        assert_eq!(
            document.register_named_destination(NamedDestination::new(
                "same".to_string(),
                XyzDestination::new(0, Point::from_xy(100.0, 100.0)),
            )),
            None
        );
    }

    #[test]
    fn named_duplicate_same_location_allowed() {
        let mut document = Document::new();
        assert_eq!(
            document.register_named_destination(NamedDestination::new(
                "same".to_string(),
                XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
            )),
            Some(())
        );
        assert_eq!(
            document.register_named_destination(NamedDestination::new(
                "same".to_string(),
                XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
            )),
            Some(())
        );

        assert!(document.finish().is_ok());
    }

    #[test]
    fn named_duplicate_annotation_rejected() {
        let mut document = Document::new();
        let mut page = document.start_page();

        page.add_annotation(
            LinkAnnotation::new(
                Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
                Target::Destination(
                    NamedDestination::new(
                        "same".to_string(),
                        XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
                    )
                    .into(),
                ),
            )
            .into(),
        );
        page.add_annotation(
            LinkAnnotation::new(
                Rect::from_xywh(0.0, 100.0, 100.0, 100.0).unwrap(),
                Target::Destination(
                    NamedDestination::new(
                        "same".to_string(),
                        XyzDestination::new(0, Point::from_xy(100.0, 100.0)),
                    )
                    .into(),
                ),
            )
            .into(),
        );
        drop(page);

        assert_eq!(
            document.finish(),
            Err(KrillaError::DuplicateNamedDestination(Arc::new(
                "same".to_string()
            )))
        );
    }

    #[test]
    fn named_duplicate_manual_then_annotation_rejected() {
        let mut document = Document::new();
        assert_eq!(
            document.register_named_destination(NamedDestination::new(
                "same".to_string(),
                XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
            )),
            Some(())
        );

        let mut page = document.start_page();
        page.add_annotation(
            LinkAnnotation::new(
                Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
                Target::Destination(
                    NamedDestination::new(
                        "same".to_string(),
                        XyzDestination::new(0, Point::from_xy(100.0, 100.0)),
                    )
                    .into(),
                ),
            )
            .into(),
        );
        drop(page);

        assert_eq!(
            document.finish(),
            Err(KrillaError::DuplicateNamedDestination(Arc::new(
                "same".to_string()
            )))
        );
    }
}
