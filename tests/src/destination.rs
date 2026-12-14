use std::num::NonZeroU16;

use krilla::action::Action;
use krilla::annotation::{LinkAnnotation, Target};
use krilla::destination::{NamedDestination, StructureDestination, XyzDestination};
use krilla::error::KrillaError;
use krilla::geom::{Point, Rect};
use krilla::outline::{Outline, OutlineNode};
use krilla::tagging::{ContentTag, SpanTag, Tag, TagGroup, TagId, TagTree};
use krilla_macros::snapshot;

use crate::tagging::SurfaceTaggingExt;
use crate::{blue_fill, green_fill, rect_to_path, red_fill, settings_25};
use crate::{cmyk_fill, Document};

#[snapshot(document)]
fn destination_named(d: &mut Document) {
    let dest1 = NamedDestination::new(
        "hi".to_string(),
        XyzDestination::new(0, Point::from_xy(100.0, 100.0)),
    );
    let dest2 = NamedDestination::new(
        "by".to_string(),
        XyzDestination::new(1, Point::from_xy(0.0, 0.0)),
    );

    let mut page = d.start_page();
    page.add_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
            Target::Destination(dest1.clone().into()),
        )
        .into(),
    );
    page.add_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(100.0, 100.0, 100.0, 100.0).unwrap(),
            Target::Destination(dest2.clone().into()),
        )
        .into(),
    );

    let mut surface = page.surface();
    surface.set_fill(Some(red_fill(1.0)));
    surface.draw_path(&rect_to_path(0.0, 0.0, 100.0, 100.0));
    surface.set_fill(Some(green_fill(1.0)));
    surface.draw_path(&rect_to_path(100.0, 100.0, 200.0, 200.0));
    surface.finish();
    page.finish();

    let mut page = d.start_page();
    page.add_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
            Target::Destination(dest1.clone().into()),
        )
        .into(),
    );
    let mut surface = page.surface();
    surface.set_fill(Some(blue_fill(1.0)));
    surface.draw_path(&rect_to_path(0.0, 0.0, 100.0, 100.0));
    surface.finish();
    page.finish();
}

// See <https://github.com/typst/typst/issues/7248>. We forgot that the entries
// need to be sorted by name. Not doing that can cause issues in Preview and
// Chrome.
#[snapshot(document)]
fn destination_named_sorting(d: &mut Document) {
    let mut page = d.start_page();

    for name in ["aaa", "bb", "a", "zzz", "y", "aa", "x", "ab"] {
        let dest = NamedDestination::new(
            name.to_string(),
            XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
        );

        page.add_annotation(
            LinkAnnotation::new(
                Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
                Target::Destination(dest.into()),
            )
            .into(),
        );
    }
}

/// Two pages: a heading (id `heading`) on the first, with a link to a paragraph (id `para`) on
/// the second as a destination and one as a `GoTo` action, and an outline entry to the heading.
fn destination_structure_impl(d: &mut Document) {
    let mut page = d.start_page();
    let mut surface = page.surface();
    let heading_content = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
    surface.fill_text_(25.0, "a heading");
    surface.end_tagged();
    surface.finish();
    let link_1 = page.add_tagged_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(0.0, 50.0, 100.0, 25.0).unwrap(),
            Target::Destination(
                StructureDestination::new(
                    TagId::from(*b"para"),
                    XyzDestination::new(1, Point::from_xy(0.0, 10.0)),
                )
                .into(),
            ),
        )
        .into(),
    );
    let link_2 = page.add_tagged_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(0.0, 75.0, 100.0, 25.0).unwrap(),
            Target::Action(Action::Goto(
                StructureDestination::new(
                    TagId::from(*b"para"),
                    XyzDestination::new(1, Point::from_xy(0.0, 10.0)),
                )
                .into(),
            )),
        )
        .into(),
    );
    page.finish();

    let mut page = d.start_page();
    let mut surface = page.surface();
    let para_content = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
    surface.fill_text_(25.0, "a paragraph");
    surface.end_tagged();
    surface.finish();
    page.finish();

    let mut outline = Outline::new();
    outline.push_child(OutlineNode::new(
        "a heading".to_string(),
        StructureDestination::new(
            TagId::from(*b"heading"),
            XyzDestination::new(0, Point::from_xy(0.0, 5.0)),
        ),
    ));
    d.set_outline(outline);

    let mut heading = TagGroup::new(
        Tag::Hn(NonZeroU16::new(1).unwrap(), Some("a heading".into()))
            .with_id(Some(TagId::from(*b"heading"))),
    );
    heading.push(heading_content);
    let mut link_group_1 = TagGroup::new(Tag::Link);
    link_group_1.push(link_1);
    let mut link_group_2 = TagGroup::new(Tag::Link);
    link_group_2.push(link_2);
    let mut para = TagGroup::new(Tag::P.with_id(Some(TagId::from(*b"para"))));
    para.push(para_content);

    let mut tag_tree = TagTree::new();
    tag_tree.push(heading);
    tag_tree.push(link_group_1);
    tag_tree.push(link_group_2);
    tag_tree.push(para);
    d.set_tag_tree(tag_tree);
}

#[snapshot(document, settings_25)]
fn destination_structure_pdf_20(d: &mut Document) {
    destination_structure_impl(d);
}

/// Before PDF 2.0 a structure destination is only its page destination.
#[snapshot(document, settings_1)]
fn destination_structure_pdf_17(d: &mut Document) {
    destination_structure_impl(d);
}

/// Before PDF 2.0, asked for: a structure destination as PDF 2.0 writes it.
#[snapshot(document, settings_35)]
fn destination_structure_pdf_17_with_sd(d: &mut Document) {
    destination_structure_impl(d);
}

#[test]
fn destination_structure_unknown_id() {
    let mut d = Document::new_with(settings_25());
    let mut page = d.start_page();
    page.add_annotation(
        LinkAnnotation::new(
            Rect::from_xywh(0.0, 0.0, 100.0, 100.0).unwrap(),
            Target::Destination(
                StructureDestination::new(
                    TagId::from(*b"nowhere"),
                    XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
                )
                .into(),
            ),
        )
        .into(),
    );
    page.finish();
    d.set_tag_tree(TagTree::new());

    assert_eq!(
        d.finish(),
        Err(KrillaError::UnknownTagId(TagId::from(*b"nowhere"), None))
    );
}
