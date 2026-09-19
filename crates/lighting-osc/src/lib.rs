//! Minimal OSC 1.0 message codec (docs section 32): just enough to receive
//! control messages from Stream Deck / TouchOSC / third-party consoles.
//! No bundles, no bespoke argument types — int32, float32, and string cover
//! every control surface this engine exposes.

#[derive(Debug, Clone, PartialEq)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    Str(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub args: Vec<OscArg>,
}

fn read_osc_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    let end = start + data[start..].iter().position(|&b| b == 0)?;
    let s = String::from_utf8(data[start..end].to_vec()).ok()?;
    let len = end - start + 1; // include the null terminator
    let padded = len.div_ceil(4) * 4;
    if start + padded > data.len() {
        return None;
    }
    *pos = start + padded;
    Some(s)
}

fn write_osc_string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

pub fn decode_message(data: &[u8]) -> Option<OscMessage> {
    let mut pos = 0;
    let address = read_osc_string(data, &mut pos)?;
    if !address.starts_with('/') {
        return None;
    }

    let type_tags = read_osc_string(data, &mut pos)?;
    if !type_tags.starts_with(',') {
        return None;
    }

    let mut args = Vec::new();
    for tag in type_tags[1..].chars() {
        match tag {
            'i' => {
                let bytes: [u8; 4] = data.get(pos..pos + 4)?.try_into().ok()?;
                args.push(OscArg::Int(i32::from_be_bytes(bytes)));
                pos += 4;
            }
            'f' => {
                let bytes: [u8; 4] = data.get(pos..pos + 4)?.try_into().ok()?;
                args.push(OscArg::Float(f32::from_be_bytes(bytes)));
                pos += 4;
            }
            's' => args.push(OscArg::Str(read_osc_string(data, &mut pos)?)),
            _ => return None,
        }
    }

    Some(OscMessage { address, args })
}

pub fn encode_message(message: &OscMessage) -> Vec<u8> {
    let mut out = Vec::new();
    write_osc_string(&mut out, &message.address);

    let mut type_tags = String::from(",");
    for arg in &message.args {
        type_tags.push(match arg {
            OscArg::Int(_) => 'i',
            OscArg::Float(_) => 'f',
            OscArg::Str(_) => 's',
        });
    }
    write_osc_string(&mut out, &type_tags);

    for arg in &message.args {
        match arg {
            OscArg::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
            OscArg::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
            OscArg::Str(s) => write_osc_string(&mut out, s),
        }
    }

    out
}

impl OscArg {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            OscArg::Int(v) => Some(*v as f32),
            OscArg::Float(v) => Some(*v),
            OscArg::Str(_) => None,
        }
    }

    pub fn as_i32(&self) -> Option<i32> {
        match self {
            OscArg::Int(v) => Some(*v),
            OscArg::Float(v) => Some(*v as i32),
            OscArg::Str(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_int_float_and_string_args() {
        let message = OscMessage {
            address: "/cue/go".to_string(),
            args: vec![OscArg::Int(3), OscArg::Float(0.75), OscArg::Str("hello".to_string())],
        };
        let encoded = encode_message(&message);
        let decoded = decode_message(&encoded).unwrap();
        assert_eq!(decoded, message);
    }

    #[test]
    fn encoded_message_is_word_aligned() {
        let message = OscMessage { address: "/x".to_string(), args: vec![OscArg::Str("ab".to_string())] };
        let encoded = encode_message(&message);
        assert_eq!(encoded.len() % 4, 0);
    }

    #[test]
    fn rejects_address_without_leading_slash() {
        let mut data = Vec::new();
        write_osc_string(&mut data, "bad");
        write_osc_string(&mut data, ",");
        assert_eq!(decode_message(&data), None);
    }

    #[test]
    fn rejects_truncated_argument_data() {
        let mut data = Vec::new();
        write_osc_string(&mut data, "/master");
        write_osc_string(&mut data, ",f");
        // missing the 4-byte float payload
        assert_eq!(decode_message(&data), None);
    }

    #[test]
    fn arg_conversions_coerce_between_numeric_types() {
        assert_eq!(OscArg::Int(1).as_f32(), Some(1.0));
        assert_eq!(OscArg::Float(0.5).as_i32(), Some(0));
        assert_eq!(OscArg::Str("x".to_string()).as_f32(), None);
    }
}
