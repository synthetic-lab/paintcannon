use std::collections::VecDeque;
use std::sync::Mutex;

use napi_derive::napi;

use crate::clipboard::write::CopyOutcome;
use crate::engine::{EngineIntersectionEvent, EngineScrollEvent, EngineTransitionEvent};
use crate::glyph_detection::NerdFontSet;
use crate::layout::AbsoluteRect;
use crate::style::TransitionProperty;
use crate::transition::TransitionEventType;

#[derive(Clone)]
#[napi(object)]
pub struct KeyboardEvent {
    pub r#type: String,
    pub key: String,
    pub code: String,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub repeat: bool,
}

#[derive(Clone)]
#[napi(object)]
pub struct TerminalMouseEvent {
    pub r#type: String,
    pub x: u32,
    pub y: u32,
    pub button: u32,
    pub delta_x: i32,
    pub delta_y: i32,
    pub ctrl_key: bool,
    pub alt_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
}

#[derive(Clone)]
#[napi(object)]
pub struct TerminalResizeEvent {
    pub cols: u32,
    pub rows: u32,
}

#[derive(Clone)]
#[napi(object)]
pub struct TerminalFocusEvent {
    pub r#type: String,
}

#[derive(Clone)]
#[napi(object)]
pub struct TransitionEvent {
    pub r#type: String,
    pub target_id: u32,
    pub property_name: String,
}

#[derive(Clone, Debug)]
#[napi(object)]
pub struct IntersectionRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Clone, Debug)]
#[napi(object)]
pub struct IntersectionEntry {
    pub target_id: u32,
    pub bounding_client_rect: IntersectionRect,
    pub intersection_rect: IntersectionRect,
    pub root_bounds: IntersectionRect,
    pub is_intersecting: bool,
    pub intersection_ratio: f64,
    pub time: f64,
}

#[derive(Clone, Debug)]
#[napi(object)]
pub struct IntersectionEvent {
    pub observer_id: u32,
    pub entries: Vec<IntersectionEntry>,
}

#[derive(Clone, Debug)]
#[napi(object)]
pub struct ScrollEvent {
    pub target_id: u32,
    pub scroll_left: u32,
    pub scroll_top: u32,
    pub scroll_width: u32,
    pub scroll_height: u32,
    pub client_width: u32,
    pub client_height: u32,
}

#[derive(Clone)]
#[napi(object)]
pub struct ClipboardWritePayload {
    pub text: String,
    pub success: bool,
    pub message: Option<String>,
}

#[napi(object)]
pub struct ClipboardImage {
    pub mime_type: String,
    pub data: napi::bindgen_prelude::Buffer,
}

#[derive(Clone)]
#[napi(object)]
pub struct FontChangeEvent {
    /// Absent for Symbols for Legacy Computing.
    pub set: Option<NerdFontSet>,
    pub supported: bool,
}

#[napi(object)]
pub struct NativeEvent {
    pub kind: String,
    pub keyboard: Option<KeyboardEvent>,
    pub paste: Option<String>,
    pub paste_image: Option<ClipboardImage>,
    pub clipboard_write: Option<ClipboardWritePayload>,
    pub mouse: Option<TerminalMouseEvent>,
    pub resize: Option<TerminalResizeEvent>,
    pub focus: Option<TerminalFocusEvent>,
    pub transition: Option<TransitionEvent>,
    pub intersection: Option<IntersectionEvent>,
    pub scroll: Option<ScrollEvent>,
    pub font: Option<FontChangeEvent>,
    pub notification: Option<crate::notifications::NotificationEvent>,
}

impl NativeEvent {
    pub(crate) fn notification(event: crate::notifications::NotificationEvent) -> Self {
        Self::with_kind("notification", |native| native.notification = Some(event))
    }
    pub(crate) fn font(set: Option<NerdFontSet>, supported: bool) -> Self {
        Self::with_kind("font", |native| {
            native.font = Some(FontChangeEvent { set, supported })
        })
    }

    pub(crate) fn keyboard(event: KeyboardEvent) -> Self {
        Self::with_kind("keyboard", |native| native.keyboard = Some(event))
    }

    pub(crate) fn paste(data: String) -> Self {
        Self::with_kind("paste", |native| native.paste = Some(data))
    }

    pub(crate) fn clipboard_write(text: String, outcome: CopyOutcome) -> Self {
        Self::with_kind("clipboardWrite", |native| {
            native.clipboard_write = Some(ClipboardWritePayload {
                text,
                success: outcome == CopyOutcome::Confirmed,
                message: outcome.message().map(str::to_owned),
            })
        })
    }

    pub(crate) fn mouse(event: TerminalMouseEvent) -> Self {
        Self::with_kind("mouse", |native| native.mouse = Some(event))
    }

    pub(crate) fn resize(event: TerminalResizeEvent) -> Self {
        Self::with_kind("resize", |native| native.resize = Some(event))
    }

    pub(crate) fn focus(event: TerminalFocusEvent) -> Self {
        Self::with_kind("focus", |native| native.focus = Some(event))
    }

    pub(crate) fn transition(event: EngineTransitionEvent) -> Self {
        let event = TransitionEvent {
            r#type: match event.event_type {
                TransitionEventType::Start => "transitionstart",
                TransitionEventType::End => "transitionend",
            }
            .to_string(),
            target_id: event.target.0,
            property_name: transition_property_name(event.property).to_string(),
        };
        Self::with_kind("transition", |native| native.transition = Some(event))
    }

    pub(crate) fn intersection(event: EngineIntersectionEvent) -> Self {
        let event = IntersectionEvent {
            observer_id: event.observer_id,
            entries: event
                .entries
                .into_iter()
                .map(|entry| IntersectionEntry {
                    target_id: entry.target.0,
                    bounding_client_rect: intersection_rect(entry.bounding_client_rect),
                    intersection_rect: intersection_rect(entry.intersection_rect),
                    root_bounds: intersection_rect(entry.root_bounds),
                    is_intersecting: entry.is_intersecting,
                    intersection_ratio: entry.intersection_ratio,
                    time: entry.time,
                })
                .collect(),
        };
        Self::with_kind("intersection", |native| native.intersection = Some(event))
    }

    pub(crate) fn scroll(event: EngineScrollEvent) -> Self {
        let metrics = event.metrics;
        let event = ScrollEvent {
            target_id: event.target.0,
            scroll_left: metrics.scroll_left,
            scroll_top: metrics.scroll_top,
            scroll_width: metrics.scroll_width,
            scroll_height: metrics.scroll_height,
            client_width: metrics.client_width,
            client_height: metrics.client_height,
        };
        Self::with_kind("scroll", |native| native.scroll = Some(event))
    }

    fn with_kind(kind: &str, set_payload: impl FnOnce(&mut Self)) -> Self {
        let mut event = Self {
            kind: kind.to_string(),
            keyboard: None,
            paste: None,
            paste_image: None,
            clipboard_write: None,
            mouse: None,
            resize: None,
            focus: None,
            transition: None,
            intersection: None,
            scroll: None,
            font: None,
            notification: None,
        };
        set_payload(&mut event);
        event
    }
}

fn intersection_rect(rect: AbsoluteRect) -> IntersectionRect {
    IntersectionRect {
        x: rect.left as f64,
        y: rect.top as f64,
        width: rect.width() as f64,
        height: rect.height() as f64,
        top: rect.top as f64,
        right: rect.right as f64,
        bottom: rect.bottom as f64,
        left: rect.left as f64,
    }
}

#[derive(Default)]
pub(crate) struct NativeEventQueue {
    events: Mutex<VecDeque<QueuedEvent>>,
}

enum QueuedEvent {
    Ready(Box<NativeEvent>),
    PendingPaste(u64),
}

impl NativeEventQueue {
    pub(crate) fn push(&self, event: NativeEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push_back(QueuedEvent::Ready(Box::new(event)));
        }
    }

    // Reserve the paste's position before fetching its bytes. Later keys and
    // renderer events must not overtake it while JS drains the same queue.
    pub(crate) fn reserve_paste(&self, id: u64) {
        if let Ok(mut events) = self.events.lock() {
            events.push_back(QueuedEvent::PendingPaste(id));
        }
    }

    pub(crate) fn finish_paste(&self, id: u64, event: Option<NativeEvent>) {
        if let Ok(mut events) = self.events.lock() {
            if let Some(index) = events.iter().position(
                |entry| matches!(entry, QueuedEvent::PendingPaste(pending) if *pending == id),
            ) {
                if let Some(event) = event {
                    events[index] = QueuedEvent::Ready(Box::new(event));
                } else {
                    events.remove(index);
                }
            }
        }
    }

    pub(crate) fn drain(&self) -> Vec<NativeEvent> {
        let Ok(mut events) = self.events.lock() else {
            return Vec::new();
        };
        let count = events
            .iter()
            .take_while(|event| matches!(event, QueuedEvent::Ready(_)))
            .count();
        events
            .drain(..count)
            .filter_map(|event| match event {
                QueuedEvent::Ready(event) => Some(*event),
                QueuedEvent::PendingPaste(_) => None,
            })
            .collect()
    }
}

fn transition_property_name(property: TransitionProperty) -> &'static str {
    match property {
        TransitionProperty::Color => "color",
        TransitionProperty::BackgroundColor => "background-color",
        TransitionProperty::BorderColor => "border-color",
        TransitionProperty::Opacity => "opacity",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_preserves_mixed_event_order_without_coalescing_resizes() {
        let queue = NativeEventQueue::default();
        queue.push(NativeEvent::keyboard(KeyboardEvent {
            r#type: "keydown".to_string(),
            key: "a".to_string(),
            code: "KeyA".to_string(),
            ctrl_key: false,
            alt_key: false,
            meta_key: false,
            shift_key: false,
            repeat: false,
        }));
        queue.push(NativeEvent::resize(TerminalResizeEvent {
            cols: 80,
            rows: 24,
        }));
        queue.push(NativeEvent::focus(TerminalFocusEvent {
            r#type: "blur".to_string(),
        }));
        queue.push(NativeEvent::scroll(EngineScrollEvent {
            target: crate::engine::DomId(7),
            metrics: crate::layout::ArenaScrollMetrics {
                scroll_left: 0,
                scroll_top: 3,
                scroll_width: 10,
                scroll_height: 20,
                client_width: 10,
                client_height: 5,
            },
        }));
        queue.push(NativeEvent::resize(TerminalResizeEvent {
            cols: 100,
            rows: 40,
        }));

        let events = queue.drain();
        assert_eq!(
            events
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["keyboard", "resize", "focus", "scroll", "resize"]
        );
        assert_eq!(events[1].resize.as_ref().map(|event| event.cols), Some(80));
        assert_eq!(
            events[3].scroll.as_ref().map(|event| event.scroll_top),
            Some(3)
        );
        assert_eq!(events[4].resize.as_ref().map(|event| event.cols), Some(100));
        assert!(queue.drain().is_empty());
    }

    #[test]
    fn opacity_transition_events_use_the_css_property_name() {
        assert_eq!(
            transition_property_name(TransitionProperty::Opacity),
            "opacity"
        );
    }
}
