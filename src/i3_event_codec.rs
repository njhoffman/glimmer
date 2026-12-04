//! Decoder for i3 IPC event frames that survives payloads it can't parse.
//!
//! `tokio_i3ipc::codec::EventCodec` parses a frame before removing it from the
//! read buffer, and returns the parse error from `decode`. The bad frame is
//! never consumed, and `FramedRead` stops yielding after any decoder error, so
//! a single event with a field the IPC types don't know (a newer i3, see
//! upstream issues #5 and #10) ends the event stream for good.
//!
//! This decoder removes each complete frame from the buffer first and yields
//! its parse result as the item. A payload that fails to parse becomes one
//! `Err` item and the stream continues. Only a broken frame header (bad magic)
//! is a stream error, since the stream can't be resynchronised after that.

use bytes::{Buf, BytesMut};
use i3ipc_types::{decode_event, event::Event, MAGIC};
use std::io;
use tokio_util::codec::Decoder;

/// "i3-ipc" magic, payload length (u32), event type (u32), native byte order.
const HEADER_LEN: usize = 14;

pub struct TolerantEventCodec;

impl Decoder for TolerantEventCodec {
    type Item = io::Result<Event>;
    type Error = io::Error;

    fn decode(&mut self, src: &mut BytesMut) -> io::Result<Option<Self::Item>> {
        if src.len() < HEADER_LEN {
            return Ok(None);
        }

        if &src[0..6] != MAGIC.as_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("expected 'i3-ipc' frame header, got {:?}", &src[0..6]),
            ));
        }

        let payload_len = u32::from_ne_bytes([src[6], src[7], src[8], src[9]]) as usize;
        let event_type = u32::from_ne_bytes([src[10], src[11], src[12], src[13]]);
        let frame_len = HEADER_LEN + payload_len;

        if src.len() < frame_len {
            src.reserve(frame_len - src.len());
            return Ok(None);
        }

        src.advance(HEADER_LEN);
        let payload = src.split_to(payload_len);

        Ok(Some(decode_event(event_type, &payload[..])))
    }
}

/// Test data shared with the actor tests: a real i3 window event.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use tokio_i3ipc::reply::Node;

    /// i3 sets the high bit on event types; 3 is the window event.
    pub const WINDOW_EVENT: u32 = (1 << 31) | 3;

    pub const WINDOW_FOCUS: &str = r#"{
        "change": "focus",
        "container": {
            "id": 94251582895728,
            "name": "terminal",
            "num": null,
            "type": "con",
            "output": "DP-2",
            "orientation": "none",
            "scratchpad_state": "none",
            "fullscreen_mode": 0,
            "window_type": "normal",
            "marks": [],
            "border": "normal",
            "current_border_width": 2,
            "layout": "splith",
            "percent": 0.5,
            "rect": {"x": 1920, "y": 0, "width": 960, "height": 1080},
            "window_rect": {"x": 2, "y": 0, "width": 956, "height": 1078},
            "deco_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
            "geometry": {"x": 0, "y": 0, "width": 800, "height": 600},
            "window": 12582919,
            "window_properties": {"class": "Alacritty", "instance": "Alacritty", "title": "terminal"},
            "urgent": false,
            "focused": true,
            "focus": [],
            "nodes": [],
            "floating_nodes": [],
            "sticky": false,
            "floating": "auto_off"
        }
    }"#;

    pub fn frame(event_type: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = MAGIC.as_bytes().to_vec();
        bytes.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
        bytes.extend_from_slice(&event_type.to_ne_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    /// The fixture's container, with the given id.
    pub fn container(id: usize) -> Node {
        let json = WINDOW_FOCUS.replace("94251582895728", &id.to_string());
        let mut buf = BytesMut::from(&frame(WINDOW_EVENT, json.as_bytes())[..]);
        match TolerantEventCodec.decode(&mut buf) {
            Ok(Some(Ok(Event::Window(e)))) => e.container,
            other => panic!(
                "fixture did not decode: {:?}",
                other.map(|o| o.map(|e| e.is_ok()))
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::fixtures::{frame, WINDOW_EVENT, WINDOW_FOCUS};

    fn decode_all(buf: &mut BytesMut) -> Vec<io::Result<Event>> {
        let mut items = Vec::new();
        while let Some(item) = TolerantEventCodec.decode(buf).expect("stream error") {
            items.push(item);
        }
        items
    }

    #[test]
    fn decodes_a_window_event() {
        let mut buf = BytesMut::from(&frame(WINDOW_EVENT, WINDOW_FOCUS.as_bytes())[..]);
        let items = decode_all(&mut buf);

        assert_eq!(items.len(), 1);
        match items.into_iter().next().unwrap() {
            Ok(Event::Window(w)) => {
                assert_eq!(w.container.id, 94251582895728);
                assert_eq!(w.container.rect.x, 1920);
            }
            other => panic!("expected a window event, got {:?}", other),
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn waits_for_a_complete_header() {
        let full = frame(WINDOW_EVENT, WINDOW_FOCUS.as_bytes());
        let mut buf = BytesMut::from(&full[..HEADER_LEN - 1]);

        assert!(TolerantEventCodec.decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), HEADER_LEN - 1);
    }

    #[test]
    fn waits_for_a_complete_payload() {
        let full = frame(WINDOW_EVENT, WINDOW_FOCUS.as_bytes());
        let mut buf = BytesMut::from(&full[..full.len() - 1]);

        assert!(TolerantEventCodec.decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), full.len() - 1);

        buf.extend_from_slice(&full[full.len() - 1..]);
        assert!(matches!(
            TolerantEventCodec.decode(&mut buf).unwrap(),
            Some(Ok(Event::Window(_)))
        ));
    }

    #[test]
    fn skips_an_unparseable_payload_and_keeps_going() {
        let unknown_variant = WINDOW_FOCUS.replace(r#""layout": "splith""#, r#""layout": "none""#);
        let mut bytes = frame(WINDOW_EVENT, unknown_variant.as_bytes());
        bytes.extend(frame(WINDOW_EVENT, WINDOW_FOCUS.as_bytes()));
        let mut buf = BytesMut::from(&bytes[..]);

        let items = decode_all(&mut buf);

        assert_eq!(items.len(), 2);
        assert!(items[0].is_err());
        assert!(matches!(items[1], Ok(Event::Window(_))));
        assert!(buf.is_empty());
    }

    #[test]
    fn consumes_a_frame_with_an_empty_payload() {
        let mut buf = BytesMut::from(&frame(WINDOW_EVENT, b"")[..]);

        assert!(matches!(
            TolerantEventCodec.decode(&mut buf).unwrap(),
            Some(Err(_))
        ));
        assert!(buf.is_empty());
    }

    #[test]
    fn rejects_a_bad_magic_header() {
        let mut bytes = frame(WINDOW_EVENT, WINDOW_FOCUS.as_bytes());
        bytes[0..6].copy_from_slice(b"nope!!");
        let mut buf = BytesMut::from(&bytes[..]);

        let err = TolerantEventCodec.decode(&mut buf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
