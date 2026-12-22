//! The few protobuf messages of the emulator's gRPC that the Device pane uses, written and read
//! by hand, as the emulator's `lib/emulator_controller.proto` (package
//! `android.emulation.control`) lays them out.
//!
//! Written: an `ImageFormat` to ask for pictures, and `InputEvent`s carrying a `KeyboardEvent` or
//! a `TouchEvent`. Read: an `Image`, and of an `EmulatorStatus` only the panel's size and
//! density. Fields at
//! their default value are left out, as proto3 does: the server reads them as that default. A
//! field read that is not one of these is skipped by its wire type, so a newer emulator that adds
//! fields is still read.

use bytes::Bytes;

/// What a field's key says follows it.
const VARINT: u64 = 0;
const FIXED64: u64 = 1;
const LENGTH: u64 = 2;
const FIXED32: u64 = 5;

/// `ImageFormat.ImgFormat.RGB888`: three bytes a pixel, red, green and blue.
const RGB888: u64 = 2;

/// `KeyboardEvent.KeyEventType.keyup`; `keydown` is 0, which is left out.
const KEY_UP: u64 = 1;

/// The pressure of a finger down, the top of the range the emulator takes: 0 lifts it.
const PRESSED: i64 = 1024;

/// Which way the emulator turned its picture, as the device is held: `Rotation.SkinRotation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Rotation {
    /// Upright: the panel's own way.
    #[default]
    Portrait,
    /// Turned 90 degrees.
    Landscape,
    /// Upside down.
    ReversePortrait,
    /// Turned 90 degrees the other way.
    ReverseLandscape,
}

impl Rotation {
    fn from_wire(value: u64) -> Self {
        match value {
            1 => Self::Landscape,
            2 => Self::ReversePortrait,
            3 => Self::ReverseLandscape,
            _ => Self::Portrait,
        }
    }

    /// Whether the picture's sides are the panel's swapped.
    pub(super) fn sideways(self) -> bool {
        matches!(self, Self::Landscape | Self::ReverseLandscape)
    }
}

/// A picture of the screen, as the emulator sent it.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Image {
    /// In pixels: 0 when the display is off.
    pub(super) width: u32,
    /// In pixels: 0 when the display is off.
    pub(super) height: u32,
    /// Which way the picture is turned.
    pub(super) rotation: Rotation,
    /// The pixels, in the format asked for, row by row from the top.
    pub(super) pixels: Bytes,
}

impl std::fmt::Debug for Image {
    // Never the pixels: they are what the user's screen shows.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rotation", &self.rotation)
            .field("bytes", &self.pixels.len())
            .finish()
    }
}

/// One finger on the panel, in its natural, unrotated pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Touch {
    /// From the left.
    pub(super) x: i32,
    /// From the top.
    pub(super) y: i32,
    /// Its slot, 0 to 9, shared by every client of the emulator.
    pub(super) slot: u8,
    /// Whether it is down: lifted otherwise.
    pub(super) down: bool,
}

/// An `ImageFormat` asking for RGB888 pictures that fit `width` by `height` pixels: the emulator
/// keeps the device's aspect.
pub(super) fn image_format(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, 1, RGB888);
    varint(&mut out, 3, u64::from(width));
    varint(&mut out, 4, u64::from(height));
    out
}

/// An `InputEvent` pressing (`down`) or letting go of the key a DOM `KeyboardEvent.key` names.
pub(super) fn key_event(key: &str, down: bool) -> Vec<u8> {
    let mut keyboard = Vec::new();
    varint(&mut keyboard, 2, if down { 0 } else { KEY_UP });
    string(&mut keyboard, 4, key);
    let mut out = Vec::new();
    message(&mut out, 1, &keyboard);
    out
}

/// An `InputEvent` typing `text`, each character pressed and let go.
pub(super) fn text_event(text: &str) -> Vec<u8> {
    let mut keyboard = Vec::new();
    string(&mut keyboard, 5, text);
    let mut out = Vec::new();
    message(&mut out, 1, &keyboard);
    out
}

/// An `InputEvent` with a `TouchEvent` of one finger, on the main display.
pub(super) fn touch_event(touch: Touch) -> Vec<u8> {
    let mut finger = Vec::new();
    int(&mut finger, 1, i64::from(touch.x));
    int(&mut finger, 2, i64::from(touch.y));
    int(&mut finger, 3, i64::from(touch.slot));
    int(&mut finger, 4, if touch.down { PRESSED } else { 0 });
    let mut event = Vec::new();
    message(&mut event, 1, &finger);
    let mut out = Vec::new();
    message(&mut out, 2, &event);
    out
}

/// Reads an `Image`. Its pixels are a slice of `message`, not a copy.
pub(super) fn image(message: &Bytes) -> Result<Image, String> {
    let mut image = Image {
        width: 0,
        height: 0,
        rotation: Rotation::Portrait,
        pixels: Bytes::new(),
    };
    for field in Fields::new(message.clone()) {
        match field? {
            (1, Value::Bytes(format)) => image_format_read(&format, &mut image)?,
            (4, Value::Bytes(pixels)) => image.pixels = pixels,
            _ => {}
        }
    }
    Ok(image)
}

/// Reads the size and rotation of an `Image`'s `ImageFormat` into `image`.
fn image_format_read(format: &Bytes, image: &mut Image) -> Result<(), String> {
    for field in Fields::new(format.clone()) {
        match field? {
            (2, Value::Bytes(rotation)) => image.rotation = rotation_read(&rotation)?,
            (3, Value::Varint(width)) => image.width = narrow(width)?,
            (4, Value::Varint(height)) => image.height = narrow(height)?,
            _ => {}
        }
    }
    Ok(())
}

fn rotation_read(rotation: &Bytes) -> Result<Rotation, String> {
    let mut turned = Rotation::Portrait;
    for field in Fields::new(rotation.clone()) {
        if let (1, Value::Varint(value)) = field? {
            turned = Rotation::from_wire(value);
        }
    }
    Ok(turned)
}

/// A panel as the emulator says it is in its `EmulatorStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Panel {
    /// Its natural width in pixels.
    pub width: u32,
    /// Its natural height in pixels.
    pub height: u32,
    /// Its pixels an inch, if it says.
    pub density: Option<u32>,
}

/// The panel from an `EmulatorStatus`: `hw.lcd.width`, `hw.lcd.height` and `hw.lcd.density` of
/// its `platformConfig`, else of its older `hardwareConfig`. None without a size.
pub(super) fn panel(status: &Bytes) -> Result<Option<Panel>, String> {
    let mut entries = Vec::new();
    for field in Fields::new(status.clone()) {
        match field? {
            // `platformConfig`, a map: each entry a message of its own.
            (8, Value::Bytes(entry)) => entries.push(entry),
            // `hardwareConfig`, an `EntryList` of `Entry`s.
            (5, Value::Bytes(list)) => entries.extend(entries_of(&list)?),
            _ => {}
        }
    }
    let (mut width, mut height, mut density) = (None, None, None);
    for entry in entries {
        let (key, value) = entry_read(&entry)?;
        let number = value.parse::<u32>().ok().filter(|number| *number > 0);
        match key.as_str() {
            "hw.lcd.width" => width = number,
            "hw.lcd.height" => height = number,
            "hw.lcd.density" => density = number,
            _ => {}
        }
    }
    Ok(width.zip(height).map(|(width, height)| Panel {
        width,
        height,
        density,
    }))
}

/// The entries of an `EntryList`.
fn entries_of(list: &Bytes) -> Result<Vec<Bytes>, String> {
    let mut found = Vec::new();
    for field in Fields::new(list.clone()) {
        if let (1, Value::Bytes(entry)) = field? {
            found.push(entry);
        }
    }
    Ok(found)
}

/// The key and value of an `Entry`, or of a `map<string, string>`'s entry: both lay them out
/// alike.
fn entry_read(entry: &Bytes) -> Result<(String, String), String> {
    let (mut key, mut value) = (String::new(), String::new());
    for field in Fields::new(entry.clone()) {
        match field? {
            (1, Value::Bytes(text)) => key = String::from_utf8_lossy(&text).into_owned(),
            (2, Value::Bytes(text)) => value = String::from_utf8_lossy(&text).into_owned(),
            _ => {}
        }
    }
    Ok((key, value))
}

fn narrow(value: u64) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("a size of {value} pixels"))
}

/// Writes a field of varint type, unless it is 0.
fn varint(out: &mut Vec<u8>, field: u64, value: u64) {
    if value != 0 {
        raw_varint(out, (field << 3) | VARINT);
        raw_varint(out, value);
    }
}

/// Writes an `int32`, unless it is 0: a negative one takes ten bytes, as protobuf writes it.
fn int(out: &mut Vec<u8>, field: u64, value: i64) {
    #[allow(
        clippy::cast_sign_loss,
        reason = "protobuf writes a negative int32 as its 64 bits"
    )]
    varint(out, field, value as u64);
}

/// Writes a string, unless it is empty.
fn string(out: &mut Vec<u8>, field: u64, text: &str) {
    if !text.is_empty() {
        message(out, field, text.as_bytes());
    }
}

/// Writes a field of `bytes`, a string's, or a message's.
fn message(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    raw_varint(out, (field << 3) | LENGTH);
    raw_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn raw_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        #[allow(clippy::cast_possible_truncation, reason = "the low seven bits")]
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    #[allow(clippy::cast_possible_truncation, reason = "below 0x80")]
    out.push(value as u8);
}

/// A field's value, of the wire types the messages read here use.
#[derive(Debug)]
enum Value {
    Varint(u64),
    Bytes(Bytes),
    /// A fixed-width number, which nothing read here needs.
    Fixed,
}

/// The fields of a message, in the order written.
struct Fields {
    rest: Bytes,
    failed: bool,
}

impl Fields {
    fn new(message: Bytes) -> Self {
        Self {
            rest: message,
            failed: false,
        }
    }

    fn field(&mut self) -> Result<(u64, Value), String> {
        let key = self.varint()?;
        let value = match key & 7 {
            VARINT => Value::Varint(self.varint()?),
            FIXED64 => self.skip(8)?,
            FIXED32 => self.skip(4)?,
            LENGTH => self.bytes()?,
            kind => return Err(format!("a field of wire type {kind}")),
        };
        Ok((key >> 3, value))
    }

    /// A length, then as many bytes.
    fn bytes(&mut self) -> Result<Value, String> {
        let length = usize::try_from(self.varint()?).map_err(|_| cut())?;
        if length > self.rest.len() {
            return Err(cut());
        }
        Ok(Value::Bytes(self.rest.split_to(length)))
    }

    fn skip(&mut self, length: usize) -> Result<Value, String> {
        if length > self.rest.len() {
            return Err(cut());
        }
        drop(self.rest.split_to(length));
        Ok(Value::Fixed)
    }

    fn varint(&mut self) -> Result<u64, String> {
        let last = self.rest.iter().take(10).position(|byte| byte & 0x80 == 0);
        let bytes = self.rest.split_to(last.ok_or_else(cut)? + 1);
        let seven = |at: usize, byte: &u8| u64::from(byte & 0x7f) << (7 * at);
        Ok(bytes
            .iter()
            .enumerate()
            .fold(0, |value, (at, byte)| value | seven(at, byte)))
    }
}

impl Iterator for Fields {
    type Item = Result<(u64, Value), String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.rest.is_empty() {
            return None;
        }
        let field = self.field();
        self.failed = field.is_err();
        Some(field)
    }
}

fn cut() -> String {
    "a message cut short".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_asked_for_in_rgb888_at_a_size() {
        assert_eq!(
            image_format(720, 1600),
            [0x08, 0x02, 0x18, 0xd0, 0x05, 0x20, 0xc0, 0x0c]
        );
        // A side of 0 is the device's own, and left out.
        assert_eq!(image_format(0, 0), [0x08, 0x02]);
    }

    #[test]
    fn keys_go_down_without_their_type_and_up_with_it() {
        let mut down = vec![0x0a, 0x08, 0x22, 0x06];
        down.extend_from_slice(b"GoHome");
        assert_eq!(key_event("GoHome", true), down);
        let mut up = vec![0x0a, 0x0a, 0x10, 0x01, 0x22, 0x06];
        up.extend_from_slice(b"GoHome");
        assert_eq!(key_event("GoHome", false), up);
    }

    #[test]
    fn text_is_typed_as_a_keyboard_events_text() {
        assert_eq!(text_event("hi"), [0x0a, 0x04, 0x2a, 0x02, b'h', b'i']);
    }

    #[test]
    fn a_finger_goes_down_at_full_pressure_and_lifts_at_none() {
        let down = Touch {
            x: 100,
            y: 200,
            slot: 0,
            down: true,
        };
        assert_eq!(
            touch_event(down),
            [
                0x12, 0x0a, 0x0a, 0x08, // touch_event, then touches
                0x08, 0x64, // x 100
                0x10, 0xc8, 0x01, // y 200
                0x20, 0x80, 0x08, // pressure 1024; slot 0 left out
            ]
        );
        let lifted = Touch {
            slot: 3,
            down: false,
            ..down
        };
        assert_eq!(
            touch_event(lifted),
            [
                0x12, 0x09, 0x0a, 0x07, 0x08, 0x64, 0x10, 0xc8, 0x01, 0x18, 0x03
            ]
        );
    }

    #[test]
    fn a_negative_int32_takes_ten_bytes() {
        let mut out = Vec::new();
        int(&mut out, 1, -1);
        assert_eq!(
            out,
            [
                0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01
            ]
        );
    }

    /// An `Image` of 3 by 2 pixels, turned to landscape, with fields this reads past.
    fn an_image() -> Vec<u8> {
        let rotation = [
            0x08, 0x01, // rotation LANDSCAPE
            0x11, 0, 0, 0, 0, 0, 0, 0x56, 0x40, // xAxis 88.0, a double, skipped
        ];
        let mut format = vec![0x08, 0x02, 0x12, 0x0b];
        format.extend_from_slice(&rotation);
        format.extend_from_slice(&[0x18, 0x03, 0x20, 0x02, 0x28, 0x00]);
        let mut image = vec![0x0a];
        raw_varint(&mut image, format.len() as u64);
        image.extend_from_slice(&format);
        image.extend_from_slice(&[0x10, 0x03, 0x18, 0x02]); // the old width and height
        image.extend_from_slice(&[0x22, 18]);
        image.extend(1..=18);
        image.extend_from_slice(&[0x28, 0x07]); // seq 7
        image.extend_from_slice(&[0x30, 0x80, 0x01]); // timestampUs
        image
    }

    #[test]
    fn an_image_is_read_with_its_size_rotation_and_pixels() {
        let read = image(&Bytes::from(an_image())).expect("reads");
        assert_eq!((read.width, read.height), (3, 2));
        assert_eq!(read.rotation, Rotation::Landscape);
        assert!(read.rotation.sideways());
        assert_eq!(read.pixels.as_ref(), (1..=18).collect::<Vec<u8>>());
        let shown = format!("{read:?}");
        assert!(shown.contains("bytes: 18"), "{shown}");
    }

    #[test]
    fn an_image_cut_short_is_refused() {
        let mut cut_short = an_image();
        cut_short.truncate(20);
        assert!(image(&Bytes::from(cut_short)).is_err());
    }

    fn entry(key: &str, value: &str) -> Vec<u8> {
        let mut out = Vec::new();
        string(&mut out, 1, key);
        string(&mut out, 2, value);
        out
    }

    #[test]
    fn the_panels_size_is_read_from_either_config() {
        let mut platform = Vec::new();
        varint(&mut platform, 3, 1); // booted
        message(&mut platform, 8, &entry("hw.lcd.width", "1080"));
        message(&mut platform, 8, &entry("hw.ramSize", "2048"));
        message(&mut platform, 8, &entry("hw.lcd.density", "420"));
        message(&mut platform, 8, &entry("hw.lcd.height", "2424"));
        assert_eq!(
            panel(&Bytes::from(platform)).expect("reads"),
            Some(Panel {
                width: 1080,
                height: 2424,
                density: Some(420)
            })
        );
        let mut list = Vec::new();
        message(&mut list, 1, &entry("hw.lcd.height", "1600"));
        message(&mut list, 1, &entry("hw.lcd.width", "720"));
        let mut hardware = Vec::new();
        message(&mut hardware, 5, &list);
        assert_eq!(
            panel(&Bytes::from(hardware)).expect("reads"),
            Some(Panel {
                width: 720,
                height: 1600,
                density: None
            })
        );
        let mut sizeless = Vec::new();
        message(&mut sizeless, 8, &entry("hw.lcd.width", "0"));
        message(&mut sizeless, 8, &entry("hw.lcd.height", "1600"));
        assert_eq!(panel(&Bytes::from(sizeless)).expect("reads"), None);
        assert_eq!(panel(&Bytes::new()).expect("reads"), None);
    }
}
