use std::time::Duration;

use super::*;

use crate::layout::{IntersectionMarginValue, IntersectionRootMargin};
use crate::selection::{SelectionMouseEvent, SelectionMouseEventType};
use crate::style::{
    Background, CssDimension, CssFontWeight, CssLengthPercentage, CssOverflowAnchor, LayoutDisplay,
    LayoutFlexDirection, LayoutOverflow, TransitionProperty, TransitionSpec,
};
use crate::transition::TransitionEventType;

fn block_style(width: CssDimension, height: CssDimension) -> DivStyle {
    DivStyle {
        width,
        height,
        ..DivStyle::default()
    }
}

fn intersection_margin(cells: f32) -> IntersectionRootMargin {
    IntersectionRootMargin {
        top: IntersectionMarginValue::Cells(cells),
        right: IntersectionMarginValue::Cells(cells),
        bottom: IntersectionMarginValue::Cells(cells),
        left: IntersectionMarginValue::Cells(cells),
    }
}

#[test]
fn pinning_nested_flex_transcript_after_textarea_growth_does_not_create_blank_rows() {
    let mut engine = PaintEngine::new();
    let column = DivStyle {
        display: LayoutDisplay::Flex,
        flex_direction: LayoutFlexDirection::Column,
        ..DivStyle::default()
    };
    let root = engine.create_element(DivStyle {
        width: CssDimension::Length(80.0),
        height: CssDimension::Length(30.0),
        ..column.clone()
    });
    let transcript = engine.create_element(DivStyle {
        flex_basis: CssDimension::Length(0.0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        min_height: CssDimension::Length(0.0),
        overflow_y: LayoutOverflow::Scroll,
        scrollbar_gutter: crate::style::ScrollbarGutter::Stable,
        overflow_anchor: CssOverflowAnchor::None,
        ..column.clone()
    });
    let inner = engine.create_element(DivStyle {
        min_height: CssDimension::Percent(1.0),
        flex_shrink: 0.0,
        ..column.clone()
    });
    let boot = engine.create_element(DivStyle {
        flex_grow: 1.0,
        justify_content: Some(crate::style::LayoutJustifyContent::Center),
        ..column.clone()
    });
    let boot_text = engine.create_text("BOOT");
    let slogan = engine.create_element(DivStyle::default());
    let slogan_text = engine.create_text("Octo is your friend. Tell Octo what you want to do.");
    let textarea = engine.create_textarea(
        DivStyle {
            width: CssDimension::Percent(1.0),
            border_top: BorderStyle::Solid,
            border_right: BorderStyle::Solid,
            border_bottom: BorderStyle::Solid,
            border_left: BorderStyle::Solid,
            ..column
        },
        "x",
    );
    engine.append_child(root, transcript);
    engine.append_child(root, textarea);
    engine.append_child(transcript, inner);
    engine.append_child(inner, boot);
    engine.append_child(inner, slogan);
    engine.append_child(boot, boot_text);
    engine.append_child(slogan, slogan_text);
    engine.set_root(root);

    for newlines in 0..=8 {
        let value = format!("x{}", "\n".repeat(newlines));
        engine.set_input_value(textarea, &value, value.len() as u32);
        engine.render_frame(80, 30).unwrap();
        let metrics = engine.scroll_metrics(transcript).unwrap();
        // Secondary reproduction: consume the native metrics exactly as a pinned client does.
        engine.set_scroll_offset(
            transcript,
            0,
            metrics.scroll_height.saturating_sub(metrics.client_height),
        );
        let frame = engine.render_frame(80, 30).unwrap();
        assert_eq!(
            frame
                .cell(0, metrics.client_height as usize - 1)
                .unwrap()
                .character,
            'O',
            "newlines={newlines}"
        );
        assert_eq!(engine.scroll_metrics(transcript).unwrap().scroll_top, 0);
    }
}

#[test]
fn intersection_observer_reports_initial_geometry_and_threshold_crossing_after_scroll() {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(CssDimension::Length(5.0), CssDimension::Length(2.0));
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let content = engine.create_element(block_style(CssDimension::Length(4.0), CssDimension::Auto));
    let spacer = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let target = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(2.0),
    ));
    engine.append_child(content, spacer);
    engine.append_child(content, target);
    engine.append_child(viewport, content);
    engine.set_root(viewport);
    engine.observe_intersection(
        7,
        target,
        Some(viewport),
        intersection_margin(0.0),
        vec![0.75],
    );

    engine.render_frame(5, 2).unwrap();
    let layout_passes = engine.layout_passes();
    let initial = engine.drain_intersection_events();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].observer_id, 7);
    assert_eq!(initial[0].entries.len(), 1);
    assert_eq!(initial[0].entries[0].target, target);
    assert_eq!(initial[0].entries[0].intersection_ratio, 0.5);
    assert!(initial[0].entries[0].is_intersecting);

    engine.set_scroll_offset(viewport, 0, 1);
    engine.render_frame(5, 2).unwrap();
    let scrolled = engine.drain_intersection_events();
    assert_eq!(scrolled.len(), 1);
    assert_eq!(scrolled[0].entries[0].intersection_ratio, 1.0);
    assert_eq!(engine.layout_passes(), layout_passes);

    engine.render_frame(5, 2).unwrap();
    assert!(engine.drain_intersection_events().is_empty());
}

#[test]
fn intersection_observer_root_margin_expands_the_explicit_root() {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(CssDimension::Length(5.0), CssDimension::Length(2.0));
    viewport_style.overflow_y = LayoutOverflow::Hidden;
    let viewport = engine.create_element(viewport_style);
    let spacer = engine.create_element(block_style(
        CssDimension::Length(5.0),
        CssDimension::Length(1.0),
    ));
    let target = engine.create_element(block_style(
        CssDimension::Length(5.0),
        CssDimension::Length(2.0),
    ));
    engine.append_child(viewport, spacer);
    engine.append_child(viewport, target);
    engine.set_root(viewport);
    let mut margin = intersection_margin(0.0);
    margin.bottom = IntersectionMarginValue::Cells(1.0);
    engine.observe_intersection(1, target, Some(viewport), margin, vec![0.0]);

    engine.render_frame(5, 2).unwrap();
    let events = engine.drain_intersection_events();
    assert_eq!(events[0].entries[0].intersection_ratio, 1.0);
    assert_eq!(events[0].entries[0].root_bounds.bottom, 3);
}

#[test]
fn intersection_observer_distinguishes_edge_contact_from_a_disconnected_target() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(4.0), CssDimension::Length(2.0));
    root_style.overflow_y = LayoutOverflow::Hidden;
    let root = engine.create_element(root_style);
    let spacer = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(2.0),
    ));
    let target = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    engine.append_child(root, spacer);
    engine.append_child(root, target);
    engine.set_root(root);
    engine.observe_intersection(1, target, Some(root), intersection_margin(0.0), vec![0.0]);

    engine.render_frame(4, 2).unwrap();
    let touching = engine.drain_intersection_events();
    assert!(touching[0].entries[0].is_intersecting);
    assert_eq!(touching[0].entries[0].intersection_ratio, 0.0);

    engine.detach_node(target);
    engine.render_frame(4, 2).unwrap();
    let detached = engine.drain_intersection_events();
    assert!(!detached[0].entries[0].is_intersecting);
    assert_eq!(detached[0].entries[0].intersection_ratio, 0.0);
}

#[test]
fn intersection_observer_preserves_geometry_for_target_outside_explicit_root() {
    let mut engine = PaintEngine::new();
    let document = engine.create_element(block_style(
        CssDimension::Length(8.0),
        CssDimension::Length(2.0),
    ));
    let explicit_root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(2.0),
    ));
    let target = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(2.0),
    ));
    engine.append_child(document, explicit_root);
    engine.append_child(document, target);
    engine.set_root(document);
    engine.observe_intersection(
        1,
        target,
        Some(explicit_root),
        intersection_margin(0.0),
        vec![0.0],
    );

    engine.render_frame(8, 2).unwrap();
    let events = engine.drain_intersection_events();
    let entry = &events[0].entries[0];
    assert!(!entry.is_intersecting);
    assert_eq!(entry.bounding_client_rect.width(), 4);
    assert_eq!(entry.root_bounds.width(), 4);
    assert_eq!(entry.intersection_rect.area(), 0);
}

#[test]
fn intersection_observer_entries_preserve_observe_order() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(2.0),
    ));
    let first = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let second = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    engine.append_child(root, first);
    engine.append_child(root, second);
    engine.set_root(root);
    engine.observe_intersection(1, second, None, intersection_margin(0.0), vec![0.0]);
    engine.observe_intersection(1, first, None, intersection_margin(0.0), vec![0.0]);

    engine.render_frame(4, 2).unwrap();
    let events = engine.drain_intersection_events();
    assert_eq!(
        events[0]
            .entries
            .iter()
            .map(|entry| entry.target)
            .collect::<Vec<_>>(),
        vec![second, first]
    );
}

#[test]
fn clean_ticks_skip_paint_and_paint_only_changes_skip_layout() {
    let mut engine = PaintEngine::new();
    let input = engine.create_input_with_id(
        DomId(1),
        block_style(CssDimension::Length(6.0), CssDimension::Length(1.0)),
        "value",
    );
    engine.set_root(input);
    engine.set_input_focused(input, true);

    let mut output = Vec::new();
    assert!(engine
        .flush_if_dirty_to(
            6,
            1,
            &mut output,
            TermProfile::TrueColor,
            false,
            Instant::now()
        )
        .unwrap());
    let layout_passes = engine.layout_passes();
    output.clear();

    assert!(!engine
        .flush_if_dirty_to(
            6,
            1,
            &mut output,
            TermProfile::TrueColor,
            false,
            Instant::now()
        )
        .unwrap());
    assert!(output.is_empty());

    engine.set_terminal_focused(false);
    assert_eq!(engine.dirtiness, Dirtiness::Paint);
    assert!(engine
        .flush_if_dirty_to(
            6,
            1,
            &mut output,
            TermProfile::TrueColor,
            false,
            Instant::now()
        )
        .unwrap());
    assert_eq!(engine.layout_passes(), layout_passes);
}

fn scroll_engine() -> (PaintEngine, DomId) {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(CssDimension::Length(6.0), CssDimension::Length(1.0));
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let mut content_style = block_style(CssDimension::Length(5.0), CssDimension::Auto);
    content_style.display = crate::style::LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    for text in ["aaaaa", "bbbbb"] {
        let row = engine.create_element(block_style(CssDimension::Length(5.0), CssDimension::Auto));
        let text = engine.create_text(text);
        engine.append_child(row, text);
        engine.append_child(content, row);
    }
    engine.append_child(viewport, content);
    engine.set_root(viewport);
    (engine, viewport)
}

fn scroll_anchor_engine(viewport_height: f32) -> (PaintEngine, DomId, DomId, Vec<DomId>) {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(
        CssDimension::Length(6.0),
        CssDimension::Length(viewport_height),
    );
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let mut content_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    content_style.display = LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    let mut rows = Vec::new();
    for character in ['a', 'b', 'c', 'd', 'e'] {
        let row = engine.create_element(block_style(
            CssDimension::Percent(1.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(character.to_string().repeat(5));
        engine.append_child(row, text);
        engine.append_child(content, row);
        rows.push(row);
    }
    engine.append_child(viewport, content);
    engine.set_root(viewport);
    (engine, viewport, content, rows)
}

fn prepend_scroll_anchor_row(engine: &mut PaintEngine, content: DomId, before: DomId) -> DomId {
    let row = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("nnnnn");
    engine.append_child(row, text);
    engine.insert_child_before(content, row, before);
    row
}

#[test]
fn scroll_anchoring_keeps_visible_content_stable_after_prepend() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 2, 6, 2);
    let before = engine.render_frame(6, 2).unwrap();
    assert_eq!(before.cell(0, 0).unwrap().character, 'c');
    assert!(engine.drain_scroll_events().is_empty());

    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    let after = engine.render_frame(6, 2).unwrap();

    assert_eq!(after.cell(0, 0).unwrap().character, 'c');
    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 3);
    assert_eq!(
        engine.drain_scroll_events(),
        vec![EngineScrollEvent {
            target: viewport,
            metrics: ArenaScrollMetrics {
                scroll_left: 0,
                scroll_top: 3,
                scroll_width: 5,
                scroll_height: 6,
                client_width: 5,
                client_height: 2,
            },
        }]
    );
}

#[test]
fn anchor_event_can_remain_queued_after_client_pins_updated_content_to_bottom() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 3, 6, 2);

    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    engine.mutate_style(rows[4], StyleMutation::Height(CssDimension::Length(2.0)));

    // A client's scrollHeight read computes layout and queues the anchor adjustment.
    let metrics = engine.scroll_metrics_for_size(viewport, 6, 2).unwrap();
    assert_eq!(metrics.scroll_top, 4);
    assert_eq!(metrics.scroll_height, 7);
    let bottom = metrics.scroll_height - metrics.client_height;
    engine.set_scroll_offset_for_size(viewport, 0, bottom, 6, 2);
    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 5);

    // The already queued notification still describes the intermediate position.
    let events = engine.drain_scroll_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].metrics.scroll_top, 4);
    assert_eq!(events[0].metrics.scroll_height, 7);
}

#[test]
fn overflow_anchor_none_disables_scroll_anchoring() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    let mut style = engine
        .arena
        .style(engine.node_for(viewport).unwrap())
        .clone();
    style.overflow_anchor = CssOverflowAnchor::None;
    engine.set_style(viewport, style);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 2, 6, 2);

    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    let frame = engine.render_frame(6, 2).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 2);
    assert_eq!(frame.cell(0, 0).unwrap().character, 'b');
    assert!(engine.drain_scroll_events().is_empty());
}

#[test]
fn overflow_anchor_none_excludes_a_visible_subtree() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(1.0);
    let mut style = engine
        .arena
        .style(engine.node_for(rows[2]).unwrap())
        .clone();
    style.overflow_anchor = CssOverflowAnchor::None;
    engine.set_style(rows[2], style);
    engine.render_frame(6, 1).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 2, 6, 1);

    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    let frame = engine.render_frame(6, 1).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 2);
    assert_eq!(frame.cell(0, 0).unwrap().character, 'b');
}

#[test]
fn focused_input_is_the_priority_scroll_anchor() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    let input = engine.create_input_with_id(
        DomId(100),
        block_style(CssDimension::Percent(1.0), CssDimension::Length(1.0)),
        "input",
    );
    engine.append_child(content, input);
    engine.set_input_focused(input, true);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 4, 6, 2);

    let mut row_style = engine
        .arena
        .style(engine.node_for(rows[4]).unwrap())
        .clone();
    row_style.height = CssDimension::Length(2.0);
    engine.set_style(rows[4], row_style);
    engine.render_frame(6, 2).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 5);
}

#[test]
fn anchor_path_size_change_suppresses_scroll_adjustment() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 2, 6, 2);

    let mut anchor_style = engine
        .arena
        .style(engine.node_for(rows[2]).unwrap())
        .clone();
    anchor_style.height = CssDimension::Length(2.0);
    engine.set_style(rows[2], anchor_style);
    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    engine.render_frame(6, 2).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 2);
    assert!(engine.drain_scroll_events().is_empty());
}

#[test]
fn removing_the_anchor_invalidates_it_before_node_slots_are_reused() {
    let (mut engine, viewport, _content, rows) = scroll_anchor_engine(2.0);
    engine.render_frame(6, 2).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 2, 6, 2);

    engine.destroy_node(rows[2]);
    let frame = engine.render_frame(6, 2).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 2);
    assert_eq!(frame.cell(0, 0).unwrap().character, 'd');
    assert!(engine.drain_scroll_events().is_empty());
}

#[test]
fn scroll_anchoring_is_inactive_at_the_scroll_origin() {
    let (mut engine, viewport, content, rows) = scroll_anchor_engine(2.0);
    engine.render_frame(6, 2).unwrap();

    prepend_scroll_anchor_row(&mut engine, content, rows[0]);
    let frame = engine.render_frame(6, 2).unwrap();

    assert_eq!(engine.scroll_metrics(viewport).unwrap().scroll_top, 0);
    assert_eq!(frame.cell(0, 0).unwrap().character, 'n');
    assert!(engine.drain_scroll_events().is_empty());
}

#[test]
fn nested_scroll_containers_anchor_independently() {
    let mut engine = PaintEngine::new();
    let mut outer_style = block_style(CssDimension::Length(8.0), CssDimension::Length(2.0));
    outer_style.overflow_y = LayoutOverflow::Scroll;
    let outer = engine.create_element(outer_style);
    let mut outer_content_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    outer_content_style.display = LayoutDisplay::Flex;
    outer_content_style.flex_direction = LayoutFlexDirection::Column;
    let outer_content = engine.create_element(outer_content_style);
    let top = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Length(2.0),
    ));
    let top_text = engine.create_text("top");
    engine.append_child(top, top_text);

    let mut inner_style = block_style(CssDimension::Percent(1.0), CssDimension::Length(1.0));
    inner_style.overflow_y = LayoutOverflow::Scroll;
    let inner = engine.create_element(inner_style);
    let mut inner_content_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    inner_content_style.display = LayoutDisplay::Flex;
    inner_content_style.flex_direction = LayoutFlexDirection::Column;
    let inner_content = engine.create_element(inner_content_style);
    let mut inner_rows = Vec::new();
    for character in ['a', 'b', 'c'] {
        let row = engine.create_element(block_style(
            CssDimension::Percent(1.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(character.to_string());
        engine.append_child(row, text);
        engine.append_child(inner_content, row);
        inner_rows.push(row);
    }
    engine.append_child(inner, inner_content);
    engine.append_child(outer_content, top);
    engine.append_child(outer_content, inner);
    engine.append_child(outer, outer_content);
    engine.set_root(outer);
    engine.render_frame(8, 2).unwrap();
    engine.set_scroll_offset_for_size(outer, 0, 1, 8, 2);
    engine.set_scroll_offset_for_size(inner, 0, 1, 8, 2);

    let new_top = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Length(1.0),
    ));
    engine.insert_child_before(outer_content, new_top, top);
    prepend_scroll_anchor_row(&mut engine, inner_content, inner_rows[0]);
    engine.render_frame(8, 2).unwrap();

    assert_eq!(engine.scroll_metrics(outer).unwrap().scroll_top, 2);
    assert_eq!(engine.scroll_metrics(inner).unwrap().scroll_top, 2);
    let events = engine.drain_scroll_events();
    assert_eq!(events.len(), 2);
    assert!(events
        .iter()
        .any(|event| event.target == outer && event.metrics.scroll_top == 2));
    assert!(events
        .iter()
        .any(|event| event.target == inner && event.metrics.scroll_top == 2));
}

#[test]
fn scroll_offset_render_does_not_recompute_layout() {
    let (mut engine, viewport) = scroll_engine();
    let first = engine.render_frame(5, 1).unwrap();
    assert_eq!(first.cell(0, 0).unwrap().character, 'a');
    let passes = engine.layout_passes();

    engine.set_scroll_offset(viewport, 0, 1);
    let second = engine.render_frame(5, 1).unwrap();

    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(second.cell(0, 0).unwrap().character, 'b');
}

#[test]
fn render_clamps_scroll_offset_after_viewport_grows() {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(CssDimension::Length(5.0), CssDimension::Percent(1.0));
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let mut content_style = block_style(CssDimension::Length(5.0), CssDimension::Auto);
    content_style.display = crate::style::LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    for index in 0..10 {
        let row = engine.create_element(block_style(CssDimension::Length(5.0), CssDimension::Auto));
        let text = engine.create_text(format!("{index}{index}{index}{index}{index}"));
        engine.append_child(row, text);
        engine.append_child(content, row);
    }
    engine.append_child(viewport, content);
    engine.set_root(viewport);

    engine.render_frame(5, 3).unwrap();
    engine.set_scroll_offset_for_size(viewport, 0, 100, 5, 3);
    let small = engine.render_frame(5, 3).unwrap();
    assert_eq!(small.cell(0, 0).unwrap().character, '7');

    let large = engine.render_frame(5, 8).unwrap();
    assert_eq!(large.cell(0, 0).unwrap().character, '2');
    assert_eq!(large.cell(0, 7).unwrap().character, '9');
}

#[test]
fn resize_metrics_query_before_paint_does_not_skip_scroll_clamping() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(10.0), CssDimension::Percent(1.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Row;
    let root = engine.create_element(root_style);
    let mut viewports = Vec::new();
    for _ in 0..2 {
        let mut viewport_style = block_style(CssDimension::Length(5.0), CssDimension::Percent(1.0));
        viewport_style.overflow_y = LayoutOverflow::Scroll;
        let viewport = engine.create_element(viewport_style);
        let mut content_style = block_style(CssDimension::Length(5.0), CssDimension::Auto);
        content_style.display = crate::style::LayoutDisplay::Flex;
        content_style.flex_direction = LayoutFlexDirection::Column;
        let content = engine.create_element(content_style);
        for index in 0..10 {
            let row =
                engine.create_element(block_style(CssDimension::Length(5.0), CssDimension::Auto));
            let text = engine.create_text(format!("{index}{index}{index}{index}{index}"));
            engine.append_child(row, text);
            engine.append_child(content, row);
        }
        engine.append_child(viewport, content);
        engine.append_child(root, viewport);
        viewports.push(viewport);
    }
    engine.set_root(root);

    engine.render_frame(10, 3).unwrap();
    for viewport in &viewports {
        engine.set_scroll_offset_for_size(*viewport, 0, 100, 10, 3);
    }
    let small = engine.render_frame(10, 3).unwrap();
    assert_eq!(small.cell(0, 0).unwrap().character, '7');
    assert_eq!(small.cell(5, 0).unwrap().character, '7');

    // Octo reads and re-pins its transcript from a resize RAF. That operation
    // must not prevent the same layout pass from clamping every scroll node.
    let resized_metrics = engine.scroll_metrics_for_size(viewports[1], 10, 8).unwrap();
    assert_eq!(resized_metrics.client_height, 8);
    let max_scroll = resized_metrics
        .scroll_height
        .saturating_sub(resized_metrics.client_height);
    engine.set_scroll_offset_for_size(viewports[1], 0, max_scroll, 10, 8);
    let large = engine.render_frame(10, 8).unwrap();

    assert_eq!(engine.scroll_metrics(viewports[0]).unwrap().scroll_top, 2);
    assert_eq!(engine.scroll_metrics(viewports[1]).unwrap().scroll_top, 2);
    assert_eq!(large.cell(0, 0).unwrap().character, '2');
    assert_eq!(large.cell(5, 0).unwrap().character, '2');
    assert_eq!(large.cell(0, 7).unwrap().character, '9');
    assert_eq!(large.cell(5, 7).unwrap().character, '9');
}

#[test]
fn scroll_metrics_query_before_first_render_computes_layout() {
    let mut engine = PaintEngine::new();

    let mut root_style = block_style(CssDimension::Percent(1.0), CssDimension::Percent(1.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Column;
    let root = engine.create_element(root_style);

    let header = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Length(2.0),
    ));

    let mut body_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    body_style.display = crate::style::LayoutDisplay::Flex;
    body_style.flex_direction = LayoutFlexDirection::Row;
    body_style.flex_grow = 1.0;
    body_style.flex_shrink = 1.0;
    body_style.flex_basis = CssDimension::Length(0.0);
    let body = engine.create_element(body_style);

    let viewport = engine.create_element(block_style(
        CssDimension::Percent(0.8),
        CssDimension::Percent(1.0),
    ));
    let rail = engine.create_element(block_style(
        CssDimension::Percent(0.2),
        CssDimension::Percent(1.0),
    ));
    let scrollbar = engine.create_text("#");
    engine.append_child(rail, scrollbar);

    engine.append_child(body, viewport);
    engine.append_child(body, rail);
    engine.append_child(root, header);
    engine.append_child(root, body);
    engine.set_root(root);

    let rail_metrics = engine.scroll_metrics_for_size(rail, 80, 24).unwrap();
    let viewport_metrics = engine.scroll_metrics_for_size(viewport, 80, 24).unwrap();

    assert_eq!(rail_metrics.client_height, 22);
    assert_eq!(viewport_metrics.client_height, 22);
    assert_eq!(engine.layout_passes(), 1);
}

#[test]
fn scrollbar_hit_testing_uses_rendered_regions_and_suppresses_selection() {
    let mut engine = PaintEngine::new();
    let mut viewport_style = block_style(CssDimension::Length(6.0), CssDimension::Length(3.0));
    viewport_style.overflow_x = LayoutOverflow::Scroll;
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let child = engine.create_element(block_style(
        CssDimension::Length(10.0),
        CssDimension::Length(5.0),
    ));
    engine.append_child(viewport, child);
    engine.set_root(viewport);

    engine.render_frame(6, 3).unwrap();

    let hit = engine.scrollbar_hit_at(5, 1).unwrap();
    assert_eq!(hit.target_id, viewport);
    assert_eq!(hit.axis, ScrollbarAxis::Vertical);

    assert!(scrollbar_suppresses_selection(
        &mut engine,
        SelectionMouseEvent {
            event_type: SelectionMouseEventType::Down,
            x: 5,
            y: 1,
            button: 0,
        },
    ));
    assert!(scrollbar_suppresses_selection(
        &mut engine,
        SelectionMouseEvent {
            event_type: SelectionMouseEventType::Drag,
            x: 5,
            y: 0,
            button: 0,
        },
    ));
    assert!(scrollbar_suppresses_selection(
        &mut engine,
        SelectionMouseEvent {
            event_type: SelectionMouseEventType::Up,
            x: 5,
            y: 0,
            button: 0,
        },
    ));
}

#[test]
fn viewport_automatically_enables_scrollbars_for_descendant_overflow() {
    let mut engine = PaintEngine::new();
    let viewport = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    let root = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    let content = engine.create_element(block_style(
        CssDimension::Length(20.0),
        CssDimension::Length(10.0),
    ));
    assert!(engine.append_child(root, content));
    assert!(engine.append_child(viewport, root));
    assert!(engine.set_viewport(viewport));
    assert!(engine.set_root(viewport));

    engine.render_frame(10, 4).unwrap();

    let metrics = engine.scroll_metrics(viewport).unwrap();
    assert_eq!(metrics.client_width, 9);
    assert_eq!(metrics.client_height, 3);
    assert_eq!(metrics.scroll_width, 20);
    assert_eq!(metrics.scroll_height, 10);
    let vertical = engine.scrollbar_hit_at(9, 1).unwrap();
    assert_eq!(vertical.target_id, viewport);
    assert_eq!(vertical.axis, ScrollbarAxis::Vertical);
    let horizontal = engine.scrollbar_hit_at(2, 3).unwrap();
    assert_eq!(horizontal.target_id, viewport);
    assert_eq!(horizontal.axis, ScrollbarAxis::Horizontal);

    let layout_passes = engine.layout_passes();
    let thumb_color = Background::Rgb(56, 189, 248);
    assert!(engine.mutate_style(
        root,
        StyleMutation::ScrollbarColor(ScrollbarColor::Colors {
            thumb: thumb_color,
            track: Background::Rgb(17, 24, 39),
        }),
    ));
    let recolored = engine.render_frame(10, 4).unwrap();
    assert_eq!(engine.layout_passes(), layout_passes);
    assert_eq!(recolored.cell(9, 0).unwrap().background, thumb_color);

    engine.set_scroll_offset(viewport, 8, 6).unwrap();
    engine.render_frame(30, 12).unwrap();
    let resized = engine.scroll_metrics(viewport).unwrap();
    assert_eq!(resized.scroll_left, 0);
    assert_eq!(resized.scroll_top, 0);
    assert!(engine.scrollbar_hit_at(29, 1).is_none());
    assert!(engine.scrollbar_hit_at(1, 11).is_none());
}

#[test]
fn viewport_does_not_render_scrollbars_when_content_fits() {
    let mut engine = PaintEngine::new();
    let viewport = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    let content = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    assert!(engine.append_child(viewport, content));
    assert!(engine.set_viewport(viewport));
    assert!(engine.set_root(viewport));

    engine.render_frame(10, 4).unwrap();

    assert!(engine.scrollbar_hit_at(9, 1).is_none());
    let viewport_node = engine.node_for(viewport).unwrap();
    let style = engine.arena.style(viewport_node);
    assert!(style.overflow_x == LayoutOverflow::Hidden);
    assert!(style.overflow_y == LayoutOverflow::Hidden);
}

#[test]
fn viewport_frame_is_unchanged_when_scrolling_past_the_end() {
    let mut engine = PaintEngine::new();
    let viewport = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    let root = engine.create_element(block_style(
        CssDimension::Percent(1.0),
        CssDimension::Percent(1.0),
    ));
    let mut content_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    content_style.display = crate::style::LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    for index in 0..80 {
        let row = engine.create_element(block_style(
            CssDimension::Percent(1.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(format!("{index:02}"));
        assert!(engine.append_child(row, text));
        assert!(engine.append_child(content, row));
    }
    assert!(engine.append_child(root, content));
    assert!(engine.append_child(viewport, root));
    assert!(engine.set_viewport(viewport));
    assert!(engine.set_root(viewport));

    engine.render_frame(10, 4).unwrap();
    let metrics = engine.scroll_metrics(viewport).unwrap();
    assert_eq!(metrics.client_height, 4);
    assert_eq!(metrics.scroll_height, 80);
    let max_top = metrics.scroll_height - metrics.client_height;
    let at_max_metrics = engine.set_scroll_offset(viewport, 0, max_top).unwrap();
    let at_max = engine.render_frame(10, 4).unwrap();

    let past_end_metrics = engine
        .set_scroll_offset(viewport, 0, max_top.saturating_add(3))
        .unwrap();
    let past_end = engine.render_frame(10, 4).unwrap();

    assert_eq!(at_max_metrics, past_end_metrics);
    for y in 0..at_max.height() {
        for x in 0..at_max.width() {
            assert_eq!(at_max.cell(x, y), past_end.cell(x, y));
        }
    }
    assert!((0..past_end.height())
        .flat_map(|y| (0..past_end.width()).map(move |x| (x, y)))
        .any(|(x, y)| past_end
            .cell(x, y)
            .is_some_and(|cell| cell.character != ' ')));
}

fn drag_selection(engine: &mut PaintEngine, anchor: (u32, u32), focus: (u32, u32)) {
    for (event_type, (x, y)) in [
        (SelectionMouseEventType::Down, anchor),
        (SelectionMouseEventType::Drag, focus),
    ] {
        engine.handle_selection_event(SelectionMouseEvent {
            event_type,
            x,
            y,
            button: 0,
        });
    }
}

#[test]
fn selection_stays_on_relative_message_when_loading_text_below_changes_length() {
    assert_selection_survives_unrelated_text_changes(
        CssPosition::Relative,
        LayoutDisplay::Flex,
        false,
    );
}

#[test]
fn selection_stays_on_static_message_when_heading_above_changes_length() {
    assert_selection_survives_unrelated_text_changes(
        CssPosition::Static,
        LayoutDisplay::Block,
        true,
    );
}

fn assert_selection_survives_unrelated_text_changes(
    position: CssPosition,
    display: LayoutDisplay,
    heading_above: bool,
) {
    for backwards in [false, true] {
        let mut engine = PaintEngine::new();
        let root = engine.create_element(DivStyle {
            display: LayoutDisplay::Flex,
            flex_direction: LayoutFlexDirection::Column,
            width: CssDimension::Length(80.0),
            height: CssDimension::Length(4.0),
            selection_background: Some(Background::Magenta),
            ..DivStyle::default()
        });
        let message = engine.create_element(DivStyle {
            position,
            display,
            height: CssDimension::Length(1.0),
            ..DivStyle::default()
        });
        let text = engine.create_text("alpha bravo charlie delta echo foxtrot golf hotel");
        engine.append_child(message, text);
        let heading = engine.create_element(block_style(
            CssDimension::Length(80.0),
            CssDimension::Length(1.0),
        ));
        let changing = engine.create_text("Exploring");
        engine.append_child(heading, changing);
        for child in if heading_above {
            [heading, message]
        } else {
            [message, heading]
        } {
            engine.append_child(root, child);
        }
        engine.set_root(root);
        engine.render_frame(80, 4).unwrap();

        let row = u32::from(heading_above);
        let (anchor, focus) = if backwards { (18, 12) } else { (12, 18) };
        drag_selection(&mut engine, (anchor, row), (focus, row));

        for value in ["Exploring...", "Exploring", "Exploring..."] {
            engine.set_text(changing, value);
            let frame = engine.render_frame(80, 4).unwrap();
            let highlighted = (0..frame.height())
                .flat_map(|y| (0..frame.width()).map(move |x| (x, y)))
                .filter_map(|(x, y)| {
                    let cell = frame.cell(x, y).unwrap();
                    (cell.background == Background::Magenta).then_some((x, y, cell.character))
                })
                .collect::<Vec<_>>();
            assert_eq!(
                highlighted,
                "charlie"
                    .chars()
                    .enumerate()
                    .map(|(offset, character)| (12 + offset, row as usize, character))
                    .collect::<Vec<_>>(),
                "heading_above={heading_above}, {value}, backwards={backwards}"
            );
        }

        assert_eq!(
            engine.handle_selection_event(SelectionMouseEvent {
                event_type: SelectionMouseEventType::Up,
                x: focus,
                y: row,
                button: 0,
            }),
            SelectionAction::CopyToClipboard("charlie".to_string())
        );
    }
}

#[test]
fn selection_includes_relative_message_in_document_order() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(DivStyle {
        display: LayoutDisplay::Flex,
        flex_direction: LayoutFlexDirection::Column,
        width: CssDimension::Length(16.0),
        height: CssDimension::Length(3.0),
        selection_background: Some(Background::Magenta),
        ..DivStyle::default()
    });
    let [footer, message, header] = ["After", "alpha bravo", "Before"].map(|value| {
        let row = engine.create_element(block_style(
            CssDimension::Length(16.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(value);
        engine.append_child(row, text);
        row
    });
    engine.mutate_style(message, StyleMutation::Position(CssPosition::Relative));
    for row in [header, message, footer] {
        engine.append_child(root, row);
    }
    engine.set_root(root);
    engine.render_frame(16, 3).unwrap();
    drag_selection(&mut engine, (0, 0), (4, 2));

    let frame = engine.render_frame(16, 3).unwrap();
    for (y, expected) in ["Before", "alpha bravo", "After"].into_iter().enumerate() {
        let highlighted = (0..frame.width())
            .filter_map(|x| {
                let cell = frame.cell(x, y).unwrap();
                (cell.background == Background::Magenta).then_some(cell.character)
            })
            .collect::<String>();
        assert_eq!(highlighted, expected, "row={y}");
    }
    assert_eq!(
        engine.handle_selection_event(SelectionMouseEvent {
            event_type: SelectionMouseEventType::Up,
            x: 4,
            y: 2,
            button: 0,
        }),
        SelectionAction::CopyToClipboard("Before\nalpha bravo\nAfter".to_string())
    );
}

#[test]
fn selection_includes_positioned_inline_text_in_document_order() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(DivStyle {
        width: CssDimension::Length(24.0),
        height: CssDimension::Length(1.0),
        selection_background: Some(Background::Magenta),
        ..DivStyle::default()
    });
    let suffix = engine.create_text(" charlie");
    let positioned = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        position: CssPosition::Relative,
        ..DivStyle::default()
    });
    let middle = engine.create_text("bravo");
    engine.append_child(positioned, middle);
    let prefix = engine.create_text("alpha ");
    for node in [prefix, positioned, suffix] {
        engine.append_child(root, node);
    }
    engine.set_root(root);
    engine.render_frame(24, 1).unwrap();
    drag_selection(&mut engine, (18, 0), (0, 0));

    let frame = engine.render_frame(24, 1).unwrap();
    for x in 0..24 {
        assert_eq!(
            frame.cell(x, 0).unwrap().background == Background::Magenta,
            x < 19
        );
    }
    assert_eq!(
        engine.handle_selection_event(SelectionMouseEvent {
            event_type: SelectionMouseEventType::Up,
            x: 0,
            y: 0,
            button: 0,
        }),
        SelectionAction::CopyToClipboard("alpha bravo charlie".to_string())
    );
}

#[test]
fn selection_survives_endpoint_text_shrinking_and_growing() {
    for backwards in [false, true] {
        let mut engine = PaintEngine::new();
        let root = engine.create_element(DivStyle {
            display: LayoutDisplay::Flex,
            flex_direction: LayoutFlexDirection::Column,
            width: CssDimension::Length(50.0),
            height: CssDimension::Length(2.0),
            selection_background: Some(Background::Magenta),
            ..DivStyle::default()
        });
        let message = "alpha bravo charlie delta echo foxtrot golf hotel";
        let [_, changing] = [message, "Exploring..."].map(|value| {
            let row = engine.create_element(block_style(
                CssDimension::Length(50.0),
                CssDimension::Length(1.0),
            ));
            let text = engine.create_text(value);
            engine.append_child(row, text);
            engine.append_child(root, row);
            text
        });
        engine.set_root(root);
        engine.render_frame(50, 2).unwrap();

        let (anchor, focus) = if backwards {
            ((11, 1), (0, 0))
        } else {
            ((0, 0), (11, 1))
        };
        drag_selection(&mut engine, anchor, focus);

        for value in ["Exploring", "Exploring...", "Exploring"] {
            engine.set_text(changing, value);
            let frame = engine.render_frame(50, 2).unwrap();
            for (y, expected) in [message, value].into_iter().enumerate() {
                let highlighted = (0..frame.width())
                    .filter_map(|x| {
                        let cell = frame.cell(x, y).unwrap();
                        (cell.background == Background::Magenta).then_some(cell.character)
                    })
                    .collect::<String>();
                assert_eq!(highlighted, expected, "backwards={backwards}, row={y}");
            }
        }

        assert_eq!(
            engine.handle_selection_event(SelectionMouseEvent {
                event_type: SelectionMouseEventType::Up,
                x: focus.0,
                y: focus.1,
                button: 0,
            }),
            SelectionAction::CopyToClipboard(format!("{message}\nExploring"))
        );
    }
}

#[test]
fn selection_refreshes_focus_before_highlighting_scrolled_content() {
    let mut textarea_engine = PaintEngine::new();
    let textarea = textarea_engine.create_textarea(
        block_style(CssDimension::Length(6.0), CssDimension::Length(1.0)),
        "aaaaa\nbbbbb",
    );
    textarea_engine.set_root(textarea);
    let (mut engine, viewport) = scroll_engine();
    for (engine, viewport) in [(&mut engine, viewport), (&mut textarea_engine, textarea)] {
        engine.render_frame(6, 1).unwrap();
        drag_selection(engine, (0, 0), (4, 0));
        engine.set_scroll_offset(viewport, 0, 1);
        let frame = engine.render_frame(6, 1).unwrap();
        for x in 0..5 {
            let cell = frame.cell(x, 0).unwrap();
            assert_eq!(cell.character, 'b');
            assert!(cell.reversed);
        }
        assert_eq!(
            engine.handle_selection_event(SelectionMouseEvent {
                event_type: SelectionMouseEventType::Up,
                x: 4,
                y: 0,
                button: 0,
            }),
            SelectionAction::CopyToClipboard("aaaaa\nbbbbb".to_string())
        );
        for (offset, expected) in [(1, 'b'), (0, 'a')] {
            engine.set_scroll_offset(viewport, 0, offset);
            let frame = engine.render_frame(6, 1).unwrap();
            for x in 0..5 {
                let cell = frame.cell(x, 0).unwrap();
                assert_eq!(cell.character, expected);
                assert!(cell.reversed);
            }
        }
    }
}

#[test]
fn selection_copies_focused_text_control_graphemes_once() {
    for multiline in [false, true] {
        let mut engine = PaintEngine::new();
        let style = DivStyle {
            width: CssDimension::Length(8.0),
            height: CssDimension::Length(1.0),
            selection_background: Some(Background::Magenta),
            ..DivStyle::default()
        };
        let value = "ab\u{200b}👩‍💻\u{2060}cd";
        let control = if multiline {
            engine.create_textarea(style, value)
        } else {
            engine.create_input_with_id(DomId(1), style, value)
        };
        engine.set_input_value(control, value, 2);
        engine.set_input_focused(control, true);
        engine.set_root(control);
        engine.render_frame(8, 1).unwrap();
        drag_selection(&mut engine, (0, 0), (5, 0));
        let frame = engine.render_frame(8, 1).unwrap();
        for x in 0..8 {
            assert_eq!(
                frame.cell(x, 0).unwrap().background == Background::Magenta,
                x < 6
            );
        }
        assert_eq!(
            engine.handle_selection_event(SelectionMouseEvent {
                event_type: SelectionMouseEventType::Up,
                x: 5,
                y: 0,
                button: 0,
            }),
            SelectionAction::CopyToClipboard(value.to_string())
        );
    }
}

#[test]
fn selection_collapses_newlines_with_default_white_space() {
    for parts in [
        &["hello\n \tworld\r\n\r\nagain"][..],
        &["hello\n \t", "world\r\n\r\n", "again"][..],
    ] {
        for (width, height) in [(5, 3), (40, 1)] {
            let mut engine = PaintEngine::new();
            let root = engine.create_element(block_style(
                CssDimension::Length(width as f32),
                CssDimension::Auto,
            ));
            for part in parts {
                let span = engine.create_element(DivStyle {
                    display: LayoutDisplay::Inline,
                    ..DivStyle::default()
                });
                let text = engine.create_text(*part);
                engine.append_child(span, text);
                engine.append_child(root, span);
            }
            engine.set_root(root);
            engine.render_frame(width, height).unwrap();
            let focus = (width as u32 - 1, height as u32 - 1);
            drag_selection(&mut engine, (0, 0), focus);

            assert_eq!(
                engine.handle_selection_event(SelectionMouseEvent {
                    event_type: SelectionMouseEventType::Up,
                    x: focus.0,
                    y: focus.1,
                    button: 0,
                }),
                SelectionAction::CopyToClipboard("hello world again".to_string()),
                "width={width}, parts={parts:?}"
            );
        }
    }
}

#[test]
fn selection_keeps_grapheme_offsets_when_wrapping_omits_a_space() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(DivStyle {
        width: CssDimension::Length(6.0),
        white_space: CssWhiteSpace::PreWrap,
        overflow_wrap: CssOverflowWrap::Anywhere,
        ..DivStyle::default()
    });
    let text = engine.create_text("aaaaa e\u{301}👩‍💻界");
    engine.append_child(root, text);
    engine.set_root(root);
    engine.render_frame(8, 3).unwrap();
    drag_selection(&mut engine, (0, 1), (4, 1));
    for width in [6.0, 5.0, 6.0] {
        engine.mutate_style(root, StyleMutation::Width(CssDimension::Length(width)));
        let frame = engine.render_frame(8, 3).unwrap();
        for y in 0..3 {
            for x in 0..8 {
                assert_eq!(
                    frame.cell(x, y).unwrap().reversed,
                    y == 1 && x < 5,
                    "width={width}, x={x}, y={y}"
                );
            }
        }
    }
    assert_eq!(
        engine.handle_selection_event(SelectionMouseEvent {
            event_type: SelectionMouseEventType::Up,
            x: 4,
            y: 1,
            button: 0,
        }),
        SelectionAction::CopyToClipboard("e\u{301}👩‍💻界".to_string())
    );
}

#[test]
fn selection_clears_when_either_endpoint_node_is_replaced() {
    for remove_anchor in [false, true] {
        let mut engine = PaintEngine::new();
        let root = engine.create_element(block_style(
            CssDimension::Length(20.0),
            CssDimension::Length(1.0),
        ));
        let first = engine.create_text("alpha ");
        let second = engine.create_text("bravo");
        engine.append_child(root, first);
        engine.append_child(root, second);
        engine.set_root(root);
        engine.render_frame(20, 1).unwrap();
        drag_selection(&mut engine, (0, 0), (10, 0));
        let removed = if remove_anchor { first } else { second };
        let removed_slot = engine.node_for(removed).unwrap();
        engine.destroy_node(removed);
        let replacement = engine.create_text("replacement");
        assert_eq!(engine.node_for(replacement), Some(removed_slot));
        engine.append_child(root, replacement);
        let frame = engine.render_frame(20, 1).unwrap();
        assert!((0..20).all(|x| !frame.cell(x, 0).unwrap().reversed));
        assert_eq!(
            engine.handle_selection_event(SelectionMouseEvent {
                event_type: SelectionMouseEventType::Up,
                x: 10,
                y: 0,
                button: 0,
            }),
            SelectionAction::Redraw
        );
    }
}

#[test]
fn selection_in_later_scroll_pane_does_not_capture_hidden_text_from_earlier_pane() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(20.0), CssDimension::Length(2.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Row;
    let root = engine.create_element(root_style);

    let mut left_style = block_style(CssDimension::Length(10.0), CssDimension::Length(2.0));
    left_style.overflow_y = LayoutOverflow::Scroll;
    let left = engine.create_element(left_style);
    let mut left_content_style = block_style(CssDimension::Length(10.0), CssDimension::Auto);
    left_content_style.display = crate::style::LayoutDisplay::Flex;
    left_content_style.flex_direction = LayoutFlexDirection::Column;
    let left_content = engine.create_element(left_content_style);
    for index in 0..8 {
        let row = engine.create_element(block_style(
            CssDimension::Length(10.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(format!("left-{index}"));
        engine.append_child(row, text);
        engine.append_child(left_content, row);
    }
    engine.append_child(left, left_content);

    let mut right_style = block_style(CssDimension::Length(10.0), CssDimension::Length(2.0));
    right_style.overflow_y = LayoutOverflow::Scroll;
    let right = engine.create_element(right_style);
    let mut right_content_style = block_style(CssDimension::Length(10.0), CssDimension::Auto);
    right_content_style.display = crate::style::LayoutDisplay::Flex;
    right_content_style.flex_direction = LayoutFlexDirection::Column;
    let right_content = engine.create_element(right_content_style);
    for text in ["RIGHT-0", "RIGHT-1"] {
        let row = engine.create_element(block_style(
            CssDimension::Length(10.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(text);
        engine.append_child(row, text);
        engine.append_child(right_content, row);
    }
    engine.append_child(right, right_content);

    engine.append_child(root, left);
    engine.append_child(root, right);
    engine.set_root(root);

    engine.render_frame(20, 2).unwrap();
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Down,
        x: 10,
        y: 0,
        button: 0,
    });
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Drag,
        x: 16,
        y: 0,
        button: 0,
    });
    engine.render_frame(20, 2).unwrap();

    let action = engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Up,
        x: 16,
        y: 0,
        button: 0,
    });

    assert_eq!(
        action,
        SelectionAction::CopyToClipboard("RIGHT-0".to_string())
    );
}

#[test]
fn selection_drag_below_scroll_pane_scrolls_pane_before_selecting_outside() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(12.0), CssDimension::Length(4.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Column;
    let root = engine.create_element(root_style);

    let mut viewport_style = block_style(CssDimension::Length(12.0), CssDimension::Length(2.0));
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let mut content_style = block_style(CssDimension::Length(12.0), CssDimension::Auto);
    content_style.display = crate::style::LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    for index in 0..6 {
        let row = engine.create_element(block_style(
            CssDimension::Length(12.0),
            CssDimension::Length(1.0),
        ));
        let text = engine.create_text(format!("RIGHT-{index}"));
        engine.append_child(row, text);
        engine.append_child(content, row);
    }
    engine.append_child(viewport, content);

    let footer = engine.create_element(block_style(
        CssDimension::Length(12.0),
        CssDimension::Length(2.0),
    ));
    let footer_text = engine.create_text("FOOTER");
    engine.append_child(footer, footer_text);

    engine.append_child(root, viewport);
    engine.append_child(root, footer);
    engine.set_root(root);

    engine.render_frame(12, 4).unwrap();
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Down,
        x: 0,
        y: 0,
        button: 0,
    });
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Drag,
        x: 6,
        y: 2,
        button: 0,
    });
    let action = engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Up,
        x: 6,
        y: 2,
        button: 0,
    });

    assert_eq!(
        action,
        SelectionAction::CopyToClipboard(["RIGHT-0", "RIGHT-1", "RIGHT-2", "RIGHT-3"].join("\n"))
    );
}

#[test]
fn selection_drag_right_of_scroll_pane_scrolls_pane_before_selecting_outside() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(12.0), CssDimension::Length(2.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Row;
    let root = engine.create_element(root_style);

    let mut viewport_style = block_style(CssDimension::Length(6.0), CssDimension::Length(2.0));
    viewport_style.overflow_x = LayoutOverflow::Scroll;
    let viewport = engine.create_element(viewport_style);
    let content = engine.create_element(block_style(
        CssDimension::Length(12.0),
        CssDimension::Length(1.0),
    ));
    let content_text = engine.create_text("ABCDEFGHIJKL");
    engine.append_child(content, content_text);
    engine.append_child(viewport, content);

    let sibling = engine.create_element(block_style(
        CssDimension::Length(6.0),
        CssDimension::Length(2.0),
    ));
    let sibling_text = engine.create_text("OUT");
    engine.append_child(sibling, sibling_text);

    engine.append_child(root, viewport);
    engine.append_child(root, sibling);
    engine.set_root(root);

    engine.render_frame(12, 2).unwrap();
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Down,
        x: 0,
        y: 0,
        button: 0,
    });
    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Drag,
        x: 8,
        y: 0,
        button: 0,
    });
    let action = engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Up,
        x: 8,
        y: 0,
        button: 0,
    });

    assert_eq!(
        action,
        SelectionAction::CopyToClipboard("ABCDEFGHIJKL".to_string())
    );
}

#[test]
fn percent_scroll_demo_keeps_widths_after_scroll_text_updates() {
    let mut engine = PaintEngine::new();

    let mut root_style = block_style(CssDimension::Percent(1.0), CssDimension::Percent(1.0));
    root_style.display = crate::style::LayoutDisplay::Flex;
    root_style.flex_direction = LayoutFlexDirection::Column;
    root_style.background = Background::Black;
    let root = engine.create_element(root_style);

    let mut header_style = block_style(CssDimension::Percent(1.0), CssDimension::Percent(0.1));
    header_style.background = Background::Cyan;
    let header = engine.create_element(header_style);
    let status = engine.create_text(
        "Percent scroll demo. Resize the terminal; wheel over the panel. Ctrl-C exits.",
    );
    engine.append_child(header, status);

    let mut body_style = block_style(CssDimension::Percent(1.0), CssDimension::Percent(0.9));
    body_style.display = crate::style::LayoutDisplay::Flex;
    body_style.flex_direction = LayoutFlexDirection::Row;
    let body = engine.create_element(body_style);

    let mut viewport_style = block_style(CssDimension::Percent(1.0), CssDimension::Percent(1.0));
    viewport_style.overflow_y = LayoutOverflow::Scroll;
    viewport_style.overflow_x = LayoutOverflow::Hidden;
    viewport_style.background = Background::Blue;
    let viewport = engine.create_element(viewport_style);

    let mut content_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    content_style.display = crate::style::LayoutDisplay::Flex;
    content_style.flex_direction = LayoutFlexDirection::Column;
    let content = engine.create_element(content_style);
    let mut row_ids = Vec::new();
    for index in 1..=200 {
        let row =
            engine.create_element(block_style(CssDimension::Percent(1.0), CssDimension::Auto));
        row_ids.push(row);
        let text = engine.create_text(format!(
            "percent row {index:02} - resize changes visible content"
        ));
        engine.append_child(row, text);
        engine.append_child(content, row);
    }

    engine.append_child(viewport, content);
    engine.append_child(body, viewport);
    engine.append_child(root, header);
    engine.append_child(root, body);
    engine.set_root(root);

    engine.render_frame(80, 24).unwrap();
    let viewport_node = engine.node_for(viewport).unwrap();
    let first_row_node = engine.node_for(row_ids[0]).unwrap();
    let fourth_row_node = engine.node_for(row_ids[3]).unwrap();
    let before_viewport = engine.arena.layout(viewport_node);
    assert_eq!(before_viewport.size.width, 80.0);
    assert_eq!(engine.arena.layout(first_row_node).size.width, 79.0);
    assert_eq!(engine.arena.layout(fourth_row_node).size.width, 79.0);

    let metrics = engine
        .set_scroll_offset_for_size(viewport, 0, 3, 80, 24)
        .unwrap();
    engine.set_text(
        status,
        format!(
            "scrollTop={}/{}, clientHeight={}",
            metrics.scroll_top, metrics.scroll_height, metrics.client_height
        ),
    );

    let frame = engine.render_frame(80, 24).unwrap();
    let after_viewport = engine.arena.layout(viewport_node);

    assert_eq!(after_viewport.size.width, 80.0);
    assert_eq!(engine.arena.layout(fourth_row_node).size.width, 79.0);
    let visible_row_prefix: String = (0..11)
        .map(|x| frame.cell(x, 2).unwrap().character)
        .collect();
    assert_eq!(visible_row_prefix, "percent row");
}

#[test]
fn text_mutation_recomputes_layout() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(CssDimension::Length(5.0), CssDimension::Auto));
    let text = engine.create_text("short");
    engine.append_child(root, text);
    engine.set_root(root);

    engine.render_frame(5, 5).unwrap();
    let passes = engine.layout_passes();
    engine.set_text(text, "hello world");
    engine.render_frame(5, 5).unwrap();

    assert_eq!(engine.layout_passes(), passes + 1);
}

#[test]
fn hit_testing_uses_last_rendered_regions() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(4.0), CssDimension::Length(1.0));
    root_style.background = Background::Blue;
    let root = engine.create_element(root_style);
    engine.set_root(root);
    engine.render_frame(4, 1).unwrap();

    assert_eq!(engine.target_at(0, 0), Some(root));
    assert_eq!(engine.target_at(4, 0), None);
}

#[test]
fn dom_ids_are_stable_and_not_reused_after_destroy() {
    let mut engine = PaintEngine::new();
    let first = engine.create_element(DivStyle::default());
    assert!(engine.destroy_node(first));

    let second = engine.create_element(DivStyle::default());

    assert_ne!(first, second);
    assert!(!engine.destroy_node(first));
    assert!(engine.set_root(second));
}

#[test]
fn destroying_subtrees_reclaims_layout_nodes_for_future_trees() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(DivStyle::default());
    for index in 0..1_000 {
        let row = engine.create_element(DivStyle::default());
        let text = engine.create_text(format!("row {index}"));
        assert!(engine.append_child(row, text));
        assert!(engine.append_child(root, row));
    }

    assert_eq!(engine.arena.stats().node_count, 2_001);
    assert!(engine.destroy_node(root));
    assert_eq!(engine.arena.stats().node_count, 0);

    let replacement_root = engine.create_element(DivStyle::default());
    for index in 0..1_000 {
        let row = engine.create_element(DivStyle::default());
        let text = engine.create_text(format!("replacement {index}"));
        assert!(engine.append_child(row, text));
        assert!(engine.append_child(replacement_root, row));
    }

    let stats = engine.arena.stats();
    assert_eq!(stats.node_count, 2_001);
    assert_eq!(stats.allocated_slot_count, 2_001);
}

#[test]
fn invalid_dom_ids_do_not_mutate_or_panic() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(2.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("ok");
    let missing = DomId(99_999);
    assert!(engine.append_child(root, text));
    assert!(engine.set_root(root));

    assert!(!engine.append_child(root, missing));
    assert!(!engine.set_root(missing));
    assert!(!engine.set_text(missing, "nope"));
    assert!(!engine.set_style(missing, DivStyle::default()));
    assert_eq!(engine.scroll_metrics(missing), None);

    let frame = engine.render_frame(2, 1).unwrap();
    assert_eq!(frame.cell(0, 0).unwrap().character, 'o');
    assert_eq!(frame.cell(1, 0).unwrap().character, 'k');
}

#[test]
fn destroying_child_detaches_it_from_layout_and_hit_testing() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(4.0), CssDimension::Length(1.0));
    root_style.background = Background::Blue;
    let root = engine.create_element(root_style);

    let mut child_style = block_style(CssDimension::Length(1.0), CssDimension::Length(1.0));
    child_style.background = Background::Red;
    let child = engine.create_element(child_style);

    assert!(engine.append_child(root, child));
    assert!(engine.set_root(root));
    engine.render_frame(4, 1).unwrap();
    assert_eq!(engine.target_at(0, 0), Some(child));

    assert!(engine.destroy_node(child));
    engine.render_frame(4, 1).unwrap();

    assert_eq!(engine.target_at(0, 0), Some(root));
    assert!(!engine.set_root(child));
}

#[test]
fn detaching_child_detaches_without_destroying_it() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let child = engine.create_element(block_style(
        CssDimension::Length(1.0),
        CssDimension::Length(1.0),
    ));

    assert!(engine.append_child(root, child));
    assert!(engine.set_root(root));
    engine.render_frame(4, 1).unwrap();

    assert!(engine.detach_node(child));
    engine.render_frame(4, 1).unwrap();
    assert_eq!(engine.target_at(0, 0), Some(root));

    assert!(engine.append_child(root, child));
    engine.render_frame(4, 1).unwrap();
    assert_eq!(engine.target_at(0, 0), Some(child));
}

#[test]
fn destroying_root_clears_render_output() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(2.0),
        CssDimension::Length(1.0),
    ));
    assert!(engine.set_root(root));

    assert!(engine.render_frame(2, 1).is_some());
    assert!(engine.destroy_node(root));

    assert!(engine.render_frame(2, 1).is_none());
}

#[test]
fn selection_action_uses_current_layout_frame() {
    let (mut engine, _viewport) = scroll_engine();
    engine.render_frame(5, 1).unwrap();

    engine.handle_selection_event(SelectionMouseEvent {
        event_type: SelectionMouseEventType::Down,
        x: 0,
        y: 0,
        button: 0,
    });
    assert_eq!(
        engine.handle_selection_event(SelectionMouseEvent {
            event_type: SelectionMouseEventType::Up,
            x: 4,
            y: 0,
            button: 0,
        }),
        SelectionAction::CopyToClipboard("aaaaa".to_string())
    );
}

#[test]
fn frame_flush_diffs_against_previous_frame() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("ab");
    engine.append_child(root, text);
    engine.set_root(root);

    let mut first = Vec::new();
    engine
        .flush_frame_to(4, 1, &mut first, TermProfile::NoColor, false)
        .unwrap();
    engine.set_text(text, "ac");
    let mut second = Vec::new();
    engine
        .flush_frame_to(4, 1, &mut second, TermProfile::NoColor, false)
        .unwrap();
    let second = String::from_utf8(second).unwrap();

    assert!(second.contains("\x1b[1;2Hc"));
    assert!(!second.contains("\x1b[H"));
}

#[test]
fn clearing_a_right_aligned_status_does_not_reflow_sibling_text_into_parent_padding() {
    const WIDTH: usize = 21;
    let mut engine = PaintEngine::new();

    let mut root_style = block_style(
        CssDimension::Length(WIDTH as f32),
        CssDimension::Length(4.0),
    );
    root_style.padding_top = CssLengthPercentage::Length(1.0);
    root_style.padding_right = CssLengthPercentage::Length(1.0);
    root_style.padding_bottom = CssLengthPercentage::Length(1.0);
    root_style.padding_left = CssLengthPercentage::Length(1.0);
    let root = engine.create_element(root_style);

    let mut panel_style = block_style(CssDimension::Percent(1.0), CssDimension::Auto);
    panel_style.display = LayoutDisplay::Flex;
    panel_style.background = Background::Rgb(15, 23, 42);
    let panel = engine.create_element(panel_style);

    let left_span = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        ..DivStyle::default()
    });
    let left_text = engine.create_text("Collaboration mode ");
    let shortcut_span = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        ..DivStyle::default()
    });
    let shortcut_text = engine.create_text("(Shift+Tab to toggle)");
    engine.append_child(shortcut_span, shortcut_text);
    engine.append_child(left_span, left_text);
    engine.append_child(left_span, shortcut_span);

    let status_span = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        ..DivStyle::default()
    });
    let status = engine.create_text("Octo is up-to-date.");
    engine.append_child(status_span, status);

    engine.append_child(panel, left_span);
    engine.append_child(panel, status_span);
    engine.append_child(root, panel);
    engine.set_root(root);

    engine.render_frame(WIDTH, 4).unwrap();
    engine.set_text(status, "");
    let frame = engine.render_frame(WIDTH, 4).unwrap();

    assert_eq!(frame.cell(WIDTH - 1, 1).unwrap().character, ' ');
}

#[test]
fn frame_flush_writes_and_flushes_output() {
    struct FlushProbe {
        bytes: Vec<u8>,
        flushes: usize,
    }

    impl std::io::Write for FlushProbe {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.flushes += 1;
            Ok(())
        }
    }

    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(2.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("ok");
    engine.append_child(root, text);
    engine.set_root(root);

    let mut out = FlushProbe {
        bytes: Vec::new(),
        flushes: 0,
    };
    engine
        .flush_frame_to(2, 1, &mut out, TermProfile::NoColor, false)
        .unwrap();

    assert!(String::from_utf8(out.bytes).unwrap().contains("ok"));
    assert_eq!(out.flushes, 1);
}

#[test]
fn resize_recomputes_layout() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(CssDimension::Percent(1.0), CssDimension::Auto));
    let text = engine.create_text("hello world");
    engine.append_child(root, text);
    engine.set_root(root);

    engine.render_frame(5, 5).unwrap();
    let passes = engine.layout_passes();
    engine.render_frame(10, 5).unwrap();

    assert_eq!(engine.layout_passes(), passes + 1);
}

#[test]
fn invalidating_frame_forces_full_repaint() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("ab");
    engine.append_child(root, text);
    engine.set_root(root);

    let mut first = Vec::new();
    engine
        .flush_frame_to(4, 1, &mut first, TermProfile::NoColor, false)
        .unwrap();
    engine.invalidate_frame();
    let mut second = Vec::new();
    engine
        .flush_frame_to(4, 1, &mut second, TermProfile::NoColor, false)
        .unwrap();
    let second = String::from_utf8(second).unwrap();

    assert!(second.contains("\x1b[H"));
}

#[test]
fn text_attribute_change_paints_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(4.0),
        CssDimension::Length(1.0),
    ));
    let text = engine.create_text("ok");
    engine.append_child(root, text);
    engine.set_root(root);

    engine.render_frame(4, 1).unwrap();
    let passes = engine.layout_passes();
    assert!(engine.mutate_style(root, StyleMutation::FontWeight(CssFontWeight::Bold)));
    let frame = engine.render_frame(4, 1).unwrap();

    assert_eq!(engine.layout_passes(), passes);
    assert!(frame.cell(0, 0).unwrap().bold);
}

#[test]
fn z_index_change_reorders_paint_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(4.0), CssDimension::Length(2.0));
    root_style.position = CssPosition::Relative;
    let root = engine.create_element(root_style);
    let mut red_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    red_style.position = CssPosition::Absolute;
    red_style.z_index = CssZIndex::Integer(1);
    red_style.background = Background::Red;
    let red = engine.create_element(red_style);
    let mut blue_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    blue_style.position = CssPosition::Absolute;
    blue_style.z_index = CssZIndex::Integer(2);
    blue_style.background = Background::Blue;
    let blue = engine.create_element(blue_style);
    engine.append_child(root, red);
    engine.append_child(root, blue);
    engine.set_root(root);

    let first = engine.render_frame(4, 2).unwrap();
    assert_eq!(first.cell(0, 0).unwrap().background, Background::Blue);
    let passes = engine.layout_passes();
    assert!(engine.mutate_style(red, StyleMutation::ZIndex(CssZIndex::Integer(3))));
    let second = engine.render_frame(4, 2).unwrap();

    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(second.cell(0, 0).unwrap().background, Background::Red);
}

#[test]
fn opacity_change_repaints_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let mut style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    style.background = Background::Red;
    let root = engine.create_element(style);
    engine.set_root(root);

    engine.render_frame(2, 1).unwrap();
    let passes = engine.layout_passes();
    assert!(engine.mutate_style(root, StyleMutation::Opacity(0.5)));
    let frame = engine.render_frame(2, 1).unwrap();

    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(
        frame.cell(0, 0).unwrap().background,
        Background::Rgb(128, 0, 0)
    );
}

#[test]
fn opacity_transition_fades_in_as_a_stacking_context_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    root_style.background = Background::Blue;
    let root = engine.create_element(root_style);
    let mut child_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    child_style.background = Background::Red;
    child_style.opacity = 0.0;
    let child = engine.create_element(child_style.clone());
    engine.append_child(root, child);
    engine.set_root(root);
    let start = std::time::Instant::now();
    engine.render_frame_at(2, 1, start).unwrap();
    let passes = engine.layout_passes();

    engine.set_transition(
        child,
        vec![TransitionSpec {
            property: TransitionProperty::Opacity,
            duration_ms: 100,
        }],
    );
    child_style.opacity = 1.0;
    engine.set_style_at(child, child_style, start);

    assert!(engine.has_active_transitions());
    assert_eq!(
        engine.drain_transition_events(),
        vec![EngineTransitionEvent {
            event_type: TransitionEventType::Start,
            target: child,
            property: TransitionProperty::Opacity,
        }]
    );
    engine.dirtiness = Dirtiness::Clean;
    let mut output = Vec::new();
    assert!(engine
        .flush_if_dirty_to(
            2,
            1,
            &mut output,
            TermProfile::TrueColor,
            false,
            start + Duration::from_millis(50),
        )
        .unwrap());
    let midway = engine.current_frame.as_ref().unwrap();
    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(
        midway.cell(0, 0).unwrap().background,
        Background::Rgb(128, 0, 128)
    );

    let finished = engine
        .render_frame_at(2, 1, start + std::time::Duration::from_millis(100))
        .unwrap();
    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(finished.cell(0, 0).unwrap().background, Background::Red);
    assert!(!engine.has_active_transitions());
    assert_eq!(
        engine.drain_transition_events(),
        vec![EngineTransitionEvent {
            event_type: TransitionEventType::End,
            target: child,
            property: TransitionProperty::Opacity,
        }]
    );
}

#[test]
fn initial_opacity_does_not_transition_from_the_internal_default() {
    let mut engine = PaintEngine::new();
    let mut root_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    root_style.background = Background::Blue;
    let root = engine.create_element(root_style);
    let mut overlay_style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    overlay_style.background = Background::Black;
    overlay_style.opacity = 0.5;
    let overlay = engine.create_element(overlay_style);
    engine.append_child(root, overlay);
    engine.set_root(root);
    let start = std::time::Instant::now();

    engine.set_transition(
        overlay,
        vec![TransitionSpec {
            property: TransitionProperty::Opacity,
            duration_ms: 200,
        }],
    );

    let frame = engine.render_frame_at(2, 1, start).unwrap();
    assert_eq!(
        frame.cell(0, 0).unwrap().background,
        Background::Rgb(0, 0, 128)
    );
    assert!(engine.drain_transition_events().is_empty());
}

#[test]
fn color_transition_paints_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let mut style = block_style(CssDimension::Length(4.0), CssDimension::Length(1.0));
    style.background = Background::Rgb(0, 0, 255);
    let root = engine.create_element(style.clone());
    engine.set_root(root);
    let start = std::time::Instant::now();
    engine.render_frame_at(4, 1, start).unwrap();
    let passes = engine.layout_passes();

    engine.set_transition(
        root,
        vec![TransitionSpec {
            property: TransitionProperty::BackgroundColor,
            duration_ms: 100,
        }],
    );
    style.background = Background::Rgb(0, 255, 255);
    engine.set_style_at(root, style, start);

    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(
        engine.drain_transition_events(),
        vec![EngineTransitionEvent {
            event_type: TransitionEventType::Start,
            target: root,
            property: TransitionProperty::BackgroundColor,
        }]
    );

    let midway = engine
        .render_frame_at(4, 1, start + std::time::Duration::from_millis(50))
        .unwrap();
    let midway_background = midway.cell(0, 0).unwrap().background;
    assert_ne!(midway_background, Background::Rgb(0, 0, 255));
    assert_ne!(midway_background, Background::Rgb(0, 255, 255));
    assert_eq!(engine.layout_passes(), passes);

    let finished = engine
        .render_frame_at(4, 1, start + std::time::Duration::from_millis(100))
        .unwrap();
    assert_eq!(
        finished.cell(0, 0).unwrap().background,
        Background::Rgb(0, 255, 255)
    );
    assert_eq!(
        engine.drain_transition_events(),
        vec![EngineTransitionEvent {
            event_type: TransitionEventType::End,
            target: root,
            property: TransitionProperty::BackgroundColor,
        }]
    );
}

#[test]
fn truecolor_disabled_skips_transition() {
    let mut engine = PaintEngine::new();
    engine.set_truecolor_enabled(false);
    let mut style = block_style(CssDimension::Length(2.0), CssDimension::Length(1.0));
    style.color = Background::Rgb(255, 0, 0);
    let root = engine.create_element(style.clone());
    let text = engine.create_text("x");
    engine.append_child(root, text);
    engine.set_root(root);
    let start = std::time::Instant::now();
    engine.render_frame_at(2, 1, start).unwrap();

    engine.set_transition(
        root,
        vec![TransitionSpec {
            property: TransitionProperty::Color,
            duration_ms: 100,
        }],
    );
    style.color = Background::Rgb(0, 255, 0);
    engine.set_style_at(root, style, start);

    let frame = engine
        .render_frame_at(2, 1, start + std::time::Duration::from_millis(50))
        .unwrap();
    assert_eq!(
        frame.cell(0, 0).unwrap().foreground,
        Background::Rgb(0, 255, 0)
    );
    assert!(engine.drain_transition_events().is_empty());
}

#[test]
fn input_value_command_updates_textarea_for_typescript_compatibility() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(
        CssDimension::Length(8.0),
        CssDimension::Length(2.0),
    ));
    let textarea = engine.create_textarea(
        block_style(CssDimension::Length(8.0), CssDimension::Auto),
        "",
    );
    engine.append_child(root, textarea);
    engine.set_root(root);

    assert!(engine.set_input_value(textarea, "hello", 5));
    let frame = engine.render_frame(8, 2).unwrap();

    assert_eq!(frame.cell(0, 0).unwrap().character, 'h');
    assert_eq!(frame.cell(4, 0).unwrap().character, 'o');
}

#[test]
fn textarea_vertical_cursor_move_uses_soft_wrapped_rows() {
    let mut engine = PaintEngine::new();
    let textarea = engine.create_textarea(
        block_style(CssDimension::Length(6.0), CssDimension::Auto),
        "abcd efgh",
    );
    engine.set_root(textarea);
    engine.set_textarea_value(textarea, "abcd efgh", 7);
    engine.set_textarea_focused(textarea, true);

    assert_eq!(
        engine.move_textarea_cursor_vertically_for_size(textarea, -1, 6, 3),
        Some(2)
    );

    let frame = engine.render_frame(6, 3).unwrap();
    assert!(frame.cell(2, 0).unwrap().reversed);
}

#[test]
fn textarea_cursor_visual_position_query_uses_current_layout_without_relayout() {
    let mut engine = PaintEngine::new();
    let textarea = engine.create_textarea(
        block_style(CssDimension::Length(4.0), CssDimension::Auto),
        "hahahaha",
    );
    engine.set_root(textarea);
    engine.set_textarea_value(textarea, "hahahaha", 5);

    assert_eq!(
        engine.textarea_cursor_visual_position_for_size(textarea, 8, 4),
        Some((1, 1))
    );
    let layout_passes = engine.layout_passes();

    assert_eq!(
        engine.textarea_cursor_visual_position_for_size(textarea, 8, 4),
        Some((1, 1))
    );
    assert_eq!(
        engine.textarea_visual_line_range_for_size(textarea, 1, 8, 4),
        Some((4, 8))
    );
    assert_eq!(engine.layout_passes(), layout_passes);
}

#[test]
fn clicking_input_moves_cursor_to_clicked_column() {
    let mut engine = PaintEngine::new();
    let input = engine.create_input_with_id(
        DomId(1),
        block_style(CssDimension::Length(6.0), CssDimension::Length(1.0)),
        "abcdef",
    );
    engine.set_root(input);
    engine.set_input_focused(input, true);

    assert_eq!(
        engine.set_text_control_cursor_at_point_for_size(input, 3, 0, 6, 1),
        Some(3)
    );

    let frame = engine.render_frame(6, 1).unwrap();
    assert!(frame.cell(3, 0).unwrap().reversed);
}

#[test]
fn terminal_focus_changes_cursor_without_recomputing_layout() {
    let mut engine = PaintEngine::new();
    let input = engine.create_input_with_id(
        DomId(1),
        block_style(CssDimension::Length(6.0), CssDimension::Length(1.0)),
        "abcdef",
    );
    engine.set_root(input);
    engine.set_input_focused(input, true);
    engine.set_input_value(input, "abcdef", 3);

    let focused_frame = engine.render_frame(6, 1).unwrap();
    assert!(focused_frame.cell(3, 0).unwrap().reversed);
    let layout_passes = engine.layout_passes();

    engine.set_terminal_focused(false);
    let blurred_frame = engine.render_frame(6, 1).unwrap();
    assert!(!blurred_frame.cell(3, 0).unwrap().reversed);
    assert_eq!(engine.layout_passes(), layout_passes);

    engine.set_terminal_focused(true);
    let refocused_frame = engine.render_frame(6, 1).unwrap();
    assert!(refocused_frame.cell(3, 0).unwrap().reversed);
    assert_eq!(engine.layout_passes(), layout_passes);
}

#[test]
fn chunky_styles_have_explicit_distinct_corners_without_font_detection() {
    for (name, corners) in [
        ("chunky-rounded", ['🭁', '🭌', '🭒', '🭝']),
        ("chunky", ['█'; 4]),
    ] {
        let mut engine = PaintEngine::new();
        let border = crate::style::parse_border_style(name).unwrap();
        engine.set_legacy_symbols(true);
        let mut style = block_style(CssDimension::Length(4.0), CssDimension::Length(3.0));
        style.border_top = border;
        style.border_right = border;
        style.border_bottom = border;
        style.border_left = border;
        let root = engine.create_element(style);
        engine.set_root(root);
        let frame = engine.render_frame(4, 3).unwrap();
        for ((x, y), expected) in [(0, 0), (3, 0), (0, 2), (3, 2)].into_iter().zip(corners) {
            assert_eq!(frame.cell(x, y).unwrap().character, expected, "{name}");
        }
        assert_eq!(frame.cell(1, 0).unwrap().character, '█');
        assert_eq!(frame.cell(0, 1).unwrap().character, '█');
    }
}

#[test]
fn detecting_powerline_repaints_chunky_without_layout() {
    let mut engine = PaintEngine::new();
    let mut style = block_style(CssDimension::Length(4.0), CssDimension::Length(3.0));
    style.border_top = BorderStyle::Chunky;
    style.border_right = BorderStyle::Chunky;
    style.border_bottom = BorderStyle::Chunky;
    style.border_left = BorderStyle::Chunky;
    let root = engine.create_element(style);
    engine.set_root(root);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '█'
    );
    let passes = engine.layout_passes();
    engine.set_powerline_extended(true);
    let frame = engine.render_frame(4, 3).unwrap();
    for ((x, y), expected) in [(0, 0), (3, 0), (0, 2), (3, 2)]
        .into_iter()
        .zip(['\u{e0ba}', '\u{e0b8}', '\u{e0be}', '\u{e0bc}'])
    {
        assert_eq!(frame.cell(x, y).unwrap().character, expected);
    }
    assert_eq!(engine.layout_passes(), passes);
    engine.set_powerline_extended(false);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '█'
    );
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn detecting_legacy_symbols_repaints_rounded_corners_without_layout() {
    let mut engine = PaintEngine::new();
    let mut style = block_style(CssDimension::Length(4.0), CssDimension::Length(3.0));
    style.border_top = BorderStyle::ChunkyRounded;
    style.border_right = BorderStyle::ChunkyRounded;
    style.border_bottom = BorderStyle::ChunkyRounded;
    style.border_left = BorderStyle::ChunkyRounded;
    let root = engine.create_element(style);
    engine.set_root(root);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '█'
    );
    let passes = engine.layout_passes();
    engine.set_legacy_symbols(true);
    let frame = engine.render_frame(4, 3).unwrap();
    for ((x, y), expected) in [(0, 0), (3, 0), (0, 2), (3, 2)]
        .into_iter()
        .zip(['🭁', '🭌', '🭒', '🭝'])
    {
        assert_eq!(frame.cell(x, y).unwrap().character, expected);
    }
    assert_eq!(engine.layout_passes(), passes);
    engine.set_legacy_symbols(false);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '█'
    );
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn best_effort_border_upgrades_without_layout_or_size_changes() {
    let mut engine = PaintEngine::new();
    let mut style = block_style(CssDimension::Length(4.0), CssDimension::Length(3.0));
    let border = crate::style::parse_border_style("chunky-best-effort").unwrap();
    style.border_top = border;
    style.border_right = border;
    style.border_bottom = border;
    style.border_left = border;
    let root = engine.create_element(style);
    engine.set_root(root);
    let initial = engine.render_frame(4, 3).unwrap();
    assert_eq!(initial.cell(0, 0).unwrap().character, '█');
    let passes = engine.layout_passes();
    engine.set_powerline_extended(true);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '\u{e0ba}'
    );
    engine.set_legacy_symbols(true);
    assert_eq!(
        engine
            .render_frame(4, 3)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        '🭁'
    );
    engine.set_powerline_extended(false);
    let rounded = engine.render_frame(4, 3).unwrap();
    assert_eq!(rounded.cell(0, 0).unwrap().character, '🭁');
    assert_eq!(
        (rounded.width(), rounded.height()),
        (initial.width(), initial.height())
    );
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn initially_blurred_terminal_hides_cursor_on_first_frame() {
    let mut engine = PaintEngine::new();
    let input = engine.create_input_with_id(
        DomId(1),
        block_style(CssDimension::Length(6.0), CssDimension::Length(1.0)),
        "abcdef",
    );
    engine.set_root(input);
    engine.set_input_focused(input, true);
    engine.set_input_value(input, "abcdef", 3);
    engine.set_terminal_focused(false);

    let frame = engine.render_frame(6, 1).unwrap();

    assert!(!frame.cell(3, 0).unwrap().reversed);
}

#[test]
fn clicking_textarea_uses_soft_wrapped_visual_position() {
    let mut engine = PaintEngine::new();
    let textarea = engine.create_textarea(
        block_style(CssDimension::Length(6.0), CssDimension::Auto),
        "abcd efgh",
    );
    engine.set_root(textarea);
    engine.set_textarea_focused(textarea, true);

    assert_eq!(
        engine.set_text_control_cursor_at_point_for_size(textarea, 2, 1, 6, 3),
        Some(7)
    );

    let frame = engine.render_frame(6, 3).unwrap();
    assert!(frame.cell(2, 1).unwrap().reversed);
}

#[test]
fn hyperlinks_switch_between_metadata_and_wrapped_fallback_with_nested_spans() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(block_style(CssDimension::Length(12.0), CssDimension::Auto));
    let anchor = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        ..Default::default()
    });
    engine.set_anchor_href(anchor, "https://a.co".into());
    let span = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        color: Background::Red,
        ..Default::default()
    });
    let text = engine.create_text("hello");
    engine.append_child(span, text);
    engine.append_child(anchor, span);
    engine.append_child(root, anchor);
    engine.set_root(root);
    let fallback = engine.render_frame(12, 6).unwrap();
    let rendered: String = (0..6)
        .flat_map(|y| (0..12).map(move |x| (x, y)))
        .map(|(x, y)| fallback.cell(x, y).unwrap().character)
        .filter(|c| *c != ' ')
        .collect();
    assert_eq!(rendered, "[hello](https://a.co)");
    assert!(fallback.hyperlinks.is_empty());
    assert!(
        engine
            .arena
            .layout(engine.node_for(root).unwrap())
            .size
            .height
            > 1.0
    );

    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Ctrl-Shift-Click to open",
    });
    let linked = engine.render_frame(12, 6).unwrap();
    let id = engine.node_for(anchor).unwrap();
    for x in 0..5 {
        let cell = linked.cell(x, 0).unwrap();
        assert_eq!(cell.hyperlink, Some(id));
        assert_eq!(cell.foreground, Background::Red);
    }
    assert_eq!(linked.cell(5, 0).unwrap().hyperlink, None);
    assert_eq!(&*linked.hyperlinks[&id], "https://a.co");
    assert_eq!(
        engine
            .arena
            .layout(engine.node_for(root).unwrap())
            .size
            .height,
        1.0
    );

    let passes = engine.layout_passes();
    engine.set_anchor_href(anchor, "https://b.co".into());
    let changed = engine.render_frame(12, 6).unwrap();
    assert_eq!(
        engine.layout_passes(),
        passes,
        "native href-only updates are paint-only"
    );
    let mut bytes = Vec::new();
    changed
        .write_diff_to(
            &mut bytes,
            Some(&linked),
            termprofile::TermProfile::NoColor,
            false,
        )
        .unwrap();
    let output = String::from_utf8(bytes).unwrap();
    assert!(output.contains("https://b.co"), "{output:?}");
    assert!(output.contains("\x1b]8;;\x1b\\"), "{output:?}");

    engine.set_hyperlink_support(HyperlinkCapability::Unconfirmed);
    let downgraded = engine.render_frame(12, 6).unwrap();
    assert_eq!(downgraded.cell(0, 0).unwrap().character, '[');
    engine.set_anchor_href(anchor, String::new());
    let plain = engine.render_frame(12, 6).unwrap();
    assert_eq!(plain.cell(0, 0).unwrap().character, 'h');
    assert!(plain.hyperlinks.is_empty());
    assert!(engine.destroy_node(anchor));
    let empty = engine.render_frame(12, 6).unwrap();
    assert_eq!(empty.cell(0, 0).unwrap().character, ' ');
}

#[test]
fn hyperlink_fallback_tracks_append_insert_detach_and_href_updates() {
    let mut engine = PaintEngine::new();
    let anchor = engine.create_element(DivStyle::default());
    engine.set_root(anchor);
    engine.set_anchor_href(anchor, "url".into());
    let b = engine.create_text("b");
    let a = engine.create_text("a");
    engine.append_child(anchor, b);
    engine.insert_child_before(anchor, a, b);
    let row = |frame: &Frame| {
        (0..20)
            .map(|x| frame.cell(x, 0).unwrap().character)
            .collect::<String>()
            .trim_end()
            .to_string()
    };
    assert_eq!(row(&engine.render_frame(20, 2).unwrap()), "[ab](url)");
    engine.detach_node(a);
    assert_eq!(row(&engine.render_frame(20, 2).unwrap()), "[b](url)");
    engine.set_anchor_href(anchor, "next".into());
    assert_eq!(row(&engine.render_frame(20, 2).unwrap()), "[b](next)");
}

#[test]
fn hyperlinks_in_block_flex_and_grid_layouts_keep_metadata_through_scroll_clipping() {
    for display in [
        LayoutDisplay::Block,
        LayoutDisplay::Flex,
        LayoutDisplay::Grid,
    ] {
        let mut engine = PaintEngine::new();
        engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
            open_hint: "Ctrl-Shift-Click to open",
        });
        let root = engine.create_element(DivStyle {
            width: CssDimension::Length(5.0),
            height: CssDimension::Length(2.0),
            overflow_y: LayoutOverflow::Scroll,
            ..Default::default()
        });
        let content = engine.create_element(DivStyle {
            display,
            flex_direction: LayoutFlexDirection::Column,
            ..Default::default()
        });
        engine.append_child(root, content);
        let mut links = Vec::new();
        for row in 0..4 {
            let link = engine.create_element(DivStyle {
                min_height: CssDimension::Length(1.0),
                ..Default::default()
            });
            engine.set_anchor_href(link, format!("https://example.com/{row}"));
            let text = engine.create_text(format!("row{row}"));
            engine.append_child(link, text);
            engine.append_child(content, link);
            links.push(link);
        }
        engine.set_root(root);
        let initial = engine.render_frame(5, 2).unwrap();
        assert_eq!(
            initial.cell(0, 0).unwrap().hyperlink,
            engine.node_for(links[0])
        );
        let passes = engine.layout_passes();
        engine.set_scroll_offset(root, 0, 2);
        let scrolled = engine.render_frame(5, 2).unwrap();
        assert_eq!(
            scrolled.cell(0, 0).unwrap().hyperlink,
            engine.node_for(links[2]),
            "scrolled link metadata"
        );
        assert_eq!(
            scrolled.cell(4, 0).unwrap().hyperlink,
            None,
            "scroll rail is not a link"
        );
        assert_eq!(engine.layout_passes(), passes, "scrolling is paint-only");
    }
}

#[test]
fn removing_last_inline_child_clears_old_fragments_without_an_anchor() {
    let mut engine = PaintEngine::new();
    let root = engine.create_element(DivStyle::default());
    let child = engine.create_text("old");
    engine.append_child(root, child);
    engine.set_root(root);
    assert_eq!(
        engine
            .render_frame(8, 2)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        'o'
    );
    engine.destroy_node(child);
    assert_eq!(
        engine
            .render_frame(8, 2)
            .unwrap()
            .cell(0, 0)
            .unwrap()
            .character,
        ' '
    );
}

fn link_tooltip_scene() -> (PaintEngine, DomId) {
    let mut engine = PaintEngine::new();
    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Ctrl-Shift-Click to open",
    });
    // Avoid terminal pointer-shape writes from these frame-only tests.
    engine.current_pointer_shape = Some("default");
    let root = engine.create_element(block_style(
        CssDimension::Length(40.0),
        CssDimension::Length(8.0),
    ));
    engine.set_root(root);
    let banner = engine.create_element(DivStyle {
        position: CssPosition::Absolute,
        top: CssLengthPercentageAuto::Length(1.0),
        left: CssLengthPercentageAuto::Length(0.0),
        width: CssDimension::Length(40.0),
        height: CssDimension::Length(1.0),
        z_index: CssZIndex::Integer(i32::MAX),
        background: Background::Red,
        ..Default::default()
    });
    let banner_text = engine.create_text("!".repeat(40));
    engine.append_child(banner, banner_text);
    engine.append_child(root, banner);
    let clipped = engine.create_element(DivStyle {
        position: CssPosition::Absolute,
        top: CssLengthPercentageAuto::Length(2.0),
        left: CssLengthPercentageAuto::Length(4.0),
        width: CssDimension::Length(12.0),
        height: CssDimension::Length(1.0),
        overflow_x: LayoutOverflow::Hidden,
        overflow_y: LayoutOverflow::Hidden,
        ..Default::default()
    });
    let anchor = engine.create_element(DivStyle {
        display: LayoutDisplay::Inline,
        ..Default::default()
    });
    engine.set_anchor_href(anchor, "https://example.com".into());
    let text = engine.create_text("example");
    engine.append_child(anchor, text);
    engine.append_child(clipped, anchor);
    engine.append_child(root, clipped);
    (engine, anchor)
}

fn frame_row(frame: &Frame, row: usize) -> String {
    (0..frame.width())
        .map(|x| frame.cell(x, row).unwrap().character)
        .collect()
}

#[test]
fn unhintable_hyperlinks_keep_osc8_and_remove_an_existing_tooltip() {
    let (mut engine, anchor) = link_tooltip_scene();
    engine.handle_pointer_move(4, 2);
    engine
        .flush_frame_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false)
        .unwrap();
    assert!(
        frame_row(engine.previous_frame.as_ref().unwrap(), 1).contains("Ctrl-Shift-Click to open")
    );
    let app_frame = engine.current_frame.clone().unwrap();
    let passes = engine.layout_passes();

    engine.set_hyperlink_support(HyperlinkCapability::ConfirmedButUnhintable);
    assert_eq!(engine.dirtiness, Dirtiness::Paint);
    let mut bytes = Vec::new();
    engine
        .flush_frame_to(40, 8, &mut bytes, TermProfile::TrueColor, false)
        .unwrap();
    assert!(!bytes.is_empty(), "the visible hint must be erased");
    let frame = engine.previous_frame.as_ref().unwrap();
    assert_eq!(frame, &app_frame);
    assert_eq!(frame.cell(4, 2).unwrap().hyperlink, engine.node_for(anchor));
    assert_eq!(engine.layout_passes(), passes);

    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Shift-Click to open",
    });
    engine
        .flush_frame_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false)
        .unwrap();
    assert!(frame_row(engine.previous_frame.as_ref().unwrap(), 1).contains("Shift-Click to open"));
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn ghostty_unknown_os_hint_renders_both_platform_gestures() {
    let (mut engine, _) = link_tooltip_scene();
    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)",
    });
    engine.handle_pointer_move(4, 2);
    let frame = engine.render_frame(80, 8).unwrap();
    assert!(frame_row(&frame, 1).contains("Ctrl-Shift-Click to open (Cmd-Shift-Click on macOS)"));
}

#[test]
fn link_tooltip_uses_updated_capability_hint_without_pointer_movement_or_app_layout() {
    let (mut engine, _) = link_tooltip_scene();
    engine.set_powerline_extended(true);
    engine
        .flush_frame_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false)
        .unwrap();
    engine.handle_pointer_move(4, 2);
    engine
        .flush_frame_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false)
        .unwrap();
    let passes = engine.layout_passes();
    let app_frame = engine.current_frame.clone().unwrap();

    for hint in [
        "Shift-Click to open",
        "Cmd-Option-Click to open",
        "Cmd-Shift-Click to open",
    ] {
        engine.set_hyperlink_support(HyperlinkCapability::Confirmed { open_hint: hint });
        assert_eq!(engine.dirtiness, Dirtiness::Paint);
        let mut bytes = Vec::new();
        engine
            .flush_frame_to(40, 8, &mut bytes, TermProfile::TrueColor, false)
            .unwrap();
        assert!(!bytes.is_empty(), "changed hint must reach the terminal");
        let frame = engine.previous_frame.as_ref().unwrap();
        assert!(frame_row(frame, 1).contains(hint));
        let left = 4.min(40 - hint.len() - 2);
        let right = left + hint.len() + 1;
        assert_eq!(frame.cell(left, 1).unwrap().character, '\u{e0b6}');
        assert_eq!(frame.cell(right, 1).unwrap().character, '\u{e0b4}');
        for x in 0..40 {
            if x < left || x > right {
                assert_eq!(
                    frame.cell(x, 1),
                    app_frame.cell(x, 1),
                    "old pill must be erased"
                );
            }
        }
        assert_eq!(engine.current_frame.as_ref().unwrap(), &app_frame);
        assert_eq!(engine.layout_passes(), passes);

        engine.set_hyperlink_support(HyperlinkCapability::Confirmed { open_hint: hint });
        assert_eq!(engine.dirtiness, Dirtiness::Clean);
    }
}

#[test]
fn link_tooltip_is_above_app_stacking_and_clipping_without_app_relayout() {
    let (mut engine, anchor) = link_tooltip_scene();
    engine
        .flush_frame_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false)
        .unwrap();
    let initial = engine.previous_frame.clone().unwrap();
    assert_eq!(initial.cell(4, 2).unwrap().character, 'e');
    assert_eq!(initial.cell(5, 1).unwrap().character, '!');
    let banner_target = engine.target_at(5, 1);
    let passes = engine.layout_passes();

    engine.handle_pointer_move(4, 2);
    let hovered = engine.render_frame(40, 8).unwrap();
    assert!(frame_row(&hovered, 1).contains("Ctrl-Shift-Click to open"));
    assert_eq!(engine.dirtiness, Dirtiness::Paint);
    assert_eq!(engine.layout_passes(), passes);
    assert_eq!(hovered.cell(5, 1).unwrap().hyperlink, None);
    assert_eq!(
        hovered.cell(4, 2).unwrap().hyperlink,
        engine.node_for(anchor)
    );
    // The renderer-owned layer must not enter app selection or hit testing.
    assert_eq!(engine.current_frame.as_ref().unwrap(), &initial);
    assert_eq!(engine.target_at(5, 1), banner_target);

    engine.handle_pointer_move(35, 7);
    let unhovered = engine.render_frame(40, 8).unwrap();
    assert_eq!(unhovered, initial);
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn link_tooltip_caps_follow_live_font_support_and_preserve_the_backdrop() {
    let (mut engine, _) = link_tooltip_scene();
    engine.render_frame(40, 8).unwrap();
    engine.handle_pointer_move(4, 2);
    let square = engine.render_frame(40, 8).unwrap();
    assert!(frame_row(&square, 1).contains("Ctrl-Shift-Click to open"));
    assert_eq!(square.cell(4, 1).unwrap().character, '\u{2588}');
    assert_eq!(
        square.cell(4, 1).unwrap().background,
        square.cell(5, 1).unwrap().background
    );

    let passes = engine.layout_passes();
    engine.set_powerline_extended(true);
    let pill = engine.render_frame(40, 8).unwrap();
    let left = pill.cell(4, 1).unwrap();
    let right = pill.cell(29, 1).unwrap();
    assert_eq!(left.character, '\u{e0b6}');
    assert_eq!(right.character, '\u{e0b4}');
    assert_eq!(left.foreground, pill.cell(5, 1).unwrap().background);
    assert_eq!(left.background, Background::Red);
    assert_eq!(right.background, Background::Red);
    assert_eq!(engine.layout_passes(), passes);

    engine.set_powerline_extended(false);
    assert_eq!(engine.render_frame(40, 8).unwrap(), square);
}

#[test]
fn link_tooltip_hides_on_blur_and_href_removal() {
    let (mut engine, anchor) = link_tooltip_scene();
    engine.render_frame(40, 8).unwrap();
    engine.handle_pointer_move(4, 2);
    assert!(frame_row(&engine.render_frame(40, 8).unwrap(), 1).contains("Ctrl-Shift-Click"));
    engine.set_terminal_focused(false);
    assert_eq!(
        engine
            .render_frame(40, 8)
            .unwrap()
            .cell(5, 1)
            .unwrap()
            .character,
        '!'
    );
    engine.set_terminal_focused(true);
    assert!(frame_row(&engine.render_frame(40, 8).unwrap(), 1).contains("Ctrl-Shift-Click"));
    engine.set_anchor_href(anchor, String::new());
    assert_eq!(
        engine
            .render_frame(40, 8)
            .unwrap()
            .cell(5, 1)
            .unwrap()
            .character,
        '!'
    );
}

#[test]
fn pill_border_reserves_only_side_cells_and_updates_without_relayout() {
    let mut engine = PaintEngine::new();
    let mut style = DivStyle {
        width: CssDimension::Length(7.0),
        color: Background::White,
        background: Background::Green,
        border_color: Background::Green,
        ..Default::default()
    };
    apply_style_mutation(
        &mut style,
        StyleMutation::Border(crate::style::parse_border_style("pill").unwrap()),
    );
    let pill = engine.create_element(style);
    let label = engine.create_text("hello");
    engine.append_child(pill, label);
    engine.set_root(pill);
    let square = engine.render_frame(7, 3).unwrap();
    assert_eq!(frame_row(&square, 0), "\u{2588}hello\u{2588}");
    assert_eq!(frame_row(&square, 1), "       ");
    let layout = engine.arena.layout(engine.node_for(pill).unwrap());
    assert_eq!(layout.size.height, 1.0);
    assert_eq!((layout.border.left, layout.border.right), (1.0, 1.0));
    assert_eq!((layout.border.top, layout.border.bottom), (0.0, 0.0));
    let metrics = engine.scroll_metrics(pill).unwrap();
    assert_eq!((metrics.client_width, metrics.client_height), (5, 1));

    let passes = engine.layout_passes();
    engine.set_powerline_extended(true);
    let rounded = engine.render_frame(7, 3).unwrap();
    assert_eq!(frame_row(&rounded, 0), "\u{e0b6}hello\u{e0b4}");
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn pill_border_supports_individual_sides_and_wrapped_content() {
    for (left, right, expected) in [
        (true, false, "\u{e0b6}hello"),
        (false, true, "hello\u{e0b4}"),
        (false, false, "hello"),
    ] {
        let mut engine = PaintEngine::new();
        engine.set_powerline_extended(true);
        let pill = engine.create_element(DivStyle {
            border_top: BorderStyle::Pill,
            border_bottom: BorderStyle::Pill,
            border_left: if left {
                BorderStyle::Pill
            } else {
                BorderStyle::None
            },
            border_right: if right {
                BorderStyle::Pill
            } else {
                BorderStyle::None
            },
            width: CssDimension::Length(expected.chars().count() as f32),
            ..Default::default()
        });
        let text = engine.create_text("hello world");
        engine.append_child(pill, text);
        engine.set_root(pill);
        let frame = engine.render_frame(expected.chars().count(), 3).unwrap();
        assert_eq!(frame_row(&frame, 0), expected);
        assert_eq!(frame_row(&frame, 1), expected.replace("hello", "world"));
        assert_eq!(
            engine
                .arena
                .layout(engine.node_for(pill).unwrap())
                .size
                .height,
            2.0
        );
    }
}

#[test]
fn link_tooltip_is_scheduled_by_hover_and_restored_by_the_frame_diff() {
    let (mut engine, _) = link_tooltip_scene();
    let now = Instant::now();
    engine
        .flush_if_dirty_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false, now)
        .unwrap();
    let initial = engine.previous_frame.clone().unwrap();
    engine.handle_pointer_move(4, 2);
    let mut bytes = Vec::new();
    assert!(engine
        .flush_if_dirty_to(40, 8, &mut bytes, TermProfile::TrueColor, false, now)
        .unwrap());
    assert!(String::from_utf8(bytes)
        .unwrap()
        .contains("Ctrl-Shift-Click to open"));
    engine.handle_pointer_move(6, 2);
    assert!(
        !engine
            .flush_if_dirty_to(40, 8, &mut Vec::new(), TermProfile::TrueColor, false, now)
            .unwrap(),
        "movement inside one link fragment is not a new frame"
    );

    engine.handle_pointer_move(35, 7);
    let mut bytes = Vec::new();
    assert!(engine
        .flush_if_dirty_to(40, 8, &mut bytes, TermProfile::TrueColor, false, now)
        .unwrap());
    assert!(
        !bytes.is_empty(),
        "mouse-out must erase the old tooltip via the normal diff"
    );
    assert_eq!(engine.previous_frame.as_ref(), Some(&initial));
}

#[test]
fn link_tooltip_uses_visible_link_cells_not_covered_or_fallback_links() {
    let (mut engine, anchor) = link_tooltip_scene();
    engine.render_frame(40, 8).unwrap();
    engine.handle_pointer_move(4, 2);
    assert!(frame_row(&engine.render_frame(40, 8).unwrap(), 1).contains("Ctrl-Shift-Click"));

    let cover = engine.create_element(DivStyle {
        position: CssPosition::Absolute,
        left: CssLengthPercentageAuto::Length(4.0),
        top: CssLengthPercentageAuto::Length(2.0),
        width: CssDimension::Length(12.0),
        height: CssDimension::Length(1.0),
        background: Background::Blue,
        z_index: CssZIndex::Integer(i32::MAX),
        ..Default::default()
    });
    engine.append_child(engine.root.unwrap(), cover);
    assert_eq!(
        engine
            .render_frame(40, 8)
            .unwrap()
            .cell(5, 1)
            .unwrap()
            .character,
        '!'
    );
    engine.destroy_node(cover);
    assert!(frame_row(&engine.render_frame(40, 8).unwrap(), 1).contains("Ctrl-Shift-Click"));

    engine.set_hyperlink_support(HyperlinkCapability::Unconfirmed);
    assert_eq!(
        engine
            .render_frame(40, 8)
            .unwrap()
            .cell(5, 1)
            .unwrap()
            .character,
        '!'
    );
    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Ctrl-Shift-Click to open",
    });
    assert!(frame_row(&engine.render_frame(40, 8).unwrap(), 1).contains("Ctrl-Shift-Click"));
    engine.destroy_node(anchor);
    assert_eq!(
        engine
            .render_frame(40, 8)
            .unwrap()
            .cell(5, 1)
            .unwrap()
            .character,
        '!'
    );
}

#[test]
fn link_tooltip_reacts_to_scrolling_under_a_stationary_pointer_without_relayout() {
    let mut engine = PaintEngine::new();
    engine.current_pointer_shape = Some("default");
    engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
        open_hint: "Ctrl-Shift-Click to open",
    });
    let root = engine.create_element(DivStyle {
        width: CssDimension::Length(40.0),
        height: CssDimension::Length(3.0),
        overflow_y: LayoutOverflow::Scroll,
        ..Default::default()
    });
    let anchor = engine.create_element(DivStyle::default());
    engine.set_anchor_href(anchor, "https://example.com".into());
    let label = engine.create_text("link");
    engine.append_child(anchor, label);
    engine.append_child(root, anchor);
    for _ in 0..8 {
        let line = engine.create_element(DivStyle::default());
        let text = engine.create_text("plain");
        engine.append_child(line, text);
        engine.append_child(root, line);
    }
    engine.set_root(root);
    engine.render_frame(40, 6).unwrap();
    engine.handle_pointer_move(0, 0);
    assert!(frame_row(&engine.render_frame(40, 6).unwrap(), 1).contains("Ctrl-Shift-Click"));
    let passes = engine.layout_passes();
    engine.set_scroll_offset(root, 0, 1);
    let scrolled = engine.render_frame(40, 6).unwrap();
    assert!(frame_row(&scrolled, 1).starts_with("plain"));
    assert!(!frame_row(&scrolled, 1).contains("Ctrl-Shift-Click"));
    assert_eq!(engine.layout_passes(), passes);
}

#[test]
fn link_tooltip_fits_viewport_edges_and_wraps_without_covering_its_link() {
    for (width, height, x, y) in [(40, 8, 39, 2), (12, 8, 0, 0), (12, 8, 11, 7)] {
        let mut engine = PaintEngine::new();
        engine.current_pointer_shape = Some("default");
        engine.set_hyperlink_support(HyperlinkCapability::Confirmed {
            open_hint: "Ctrl-Shift-Click to open",
        });
        let root = engine.create_element(block_style(
            CssDimension::Percent(1.0),
            CssDimension::Percent(1.0),
        ));
        let link = engine.create_element(DivStyle {
            position: CssPosition::Absolute,
            left: CssLengthPercentageAuto::Length(x as f32),
            top: CssLengthPercentageAuto::Length(y as f32),
            width: CssDimension::Length(1.0),
            ..Default::default()
        });
        let text = engine.create_text("x");
        engine.set_anchor_href(link, "https://example.com".into());
        engine.append_child(link, text);
        engine.append_child(root, link);
        engine.set_root(root);
        engine.render_frame(width, height).unwrap();
        engine.handle_pointer_move(x, y);
        let hovered = engine.render_frame(width, height).unwrap();
        let label: String = (0..height)
            .flat_map(|row| frame_row(&hovered, row).chars().collect::<Vec<_>>())
            .filter(|c| !c.is_whitespace() && *c != '\u{2588}' && *c != 'x')
            .collect();
        assert_eq!(
            label, "Ctrl-Shift-Clicktoopen",
            "viewport {width}x{height}, link {x},{y}"
        );
        assert_eq!(
            hovered.cell(x as usize, y as usize).unwrap().hyperlink,
            engine.node_for(link)
        );
        let tooltip_rows: Vec<_> = (0..height)
            .filter(|&row| frame_row(&hovered, row).contains('\u{2588}'))
            .collect();
        assert!(tooltip_rows
            .iter()
            .all(|&row| if y == 0 { row > 0 } else { row < y as usize }));
    }
}
