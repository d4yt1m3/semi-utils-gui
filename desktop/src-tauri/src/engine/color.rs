//! Colour parsing — the Rust counterpart of `processor.core._parse_color`.
//!
//! The Python implementation accepts
//!
//! * tuples / lists: `(255, 255, 255)` or `(255, 255, 255, 128)`
//! * tuple-ish strings: `'(255,255,255,0)'` or `'255,255,255,0'`
//! * hexadecimal strings: `'#FFFFFF'`, `'#FFFFFFFF'`, `'#FFF'`, `'#FFFF'`
//! * CSS colour names: `'red'`, `'transparent'`, ...
//!
//! Everything is normalised into an RGBA quadruple with 8 bits per channel.

use serde_json::Value;

/// An RGBA colour with 8 bits per channel.
pub type Rgba = [u8; 4];

/// Parses a colour out of a JSON value.
pub fn parse_color(value: &Value) -> Result<Rgba, String> {
    match value {
        Value::Array(items) => {
            let mut channels = [0u8; 4];
            if items.len() == 3 || items.len() == 4 {
                for (index, item) in items.iter().enumerate() {
                    let number = item
                        .as_i64()
                        .or_else(|| item.as_f64().map(|value| value as i64))
                        .ok_or_else(|| format!("无法解析颜色: {value}"))?;
                    channels[index] = number.clamp(0, 255) as u8;
                }
                if items.len() == 3 {
                    channels[3] = 255;
                }
                Ok(channels)
            } else {
                Err(format!("无法解析颜色: {value}"))
            }
        }
        Value::String(text) => parse_color_str(text),
        other => Err(format!("无法解析颜色: {other}")),
    }
}

/// Parses a colour out of a string.
pub fn parse_color_str(raw: &str) -> Result<Rgba, String> {
    let color = raw.trim();

    // Tuple-ish strings: "(255,255,255,0)" or "255,255,255,0".
    let cleaned = color.trim_matches(|c| c == '(' || c == ')');
    if cleaned.contains(',') {
        if let Some(parts) = parse_int_list(cleaned) {
            match parts.len() {
                3 => return Ok([parts[0], parts[1], parts[2], 255]),
                4 => return Ok([parts[0], parts[1], parts[2], parts[3]]),
                _ => {}
            }
        }
    }

    getrgb(color).ok_or_else(|| format!("无法解析颜色: {raw}"))
}

/// Splits a comma separated list of integers.
fn parse_int_list(text: &str) -> Option<Vec<u8>> {
    let mut parts = Vec::new();
    for item in text.split(',') {
        let value: i64 = item.trim().parse().ok()?;
        parts.push(value.clamp(0, 255) as u8);
    }
    Some(parts)
}

/// The equivalent of `PIL.ImageColor.getrgb`.
pub fn getrgb(color: &str) -> Option<Rgba> {
    if color.len() > 100 {
        return None;
    }
    let color = color.to_ascii_lowercase();

    if let Some(rgba) = named_color(&color) {
        return Some(rgba);
    }

    if let Some(hex) = color.strip_prefix('#') {
        let valid = hex.chars().all(|c| c.is_ascii_hexdigit());
        if valid {
            match hex.len() {
                3 => {
                    let mut out = [0u8; 4];
                    for (index, slot) in out.iter_mut().take(3).enumerate() {
                        let digit = hex.as_bytes()[index];
                        let value = (digit as char).to_digit(16).unwrap_or(0) as u8;
                        *slot = value * 17;
                    }
                    out[3] = 255;
                    return Some(out);
                }
                4 => {
                    let mut out = [0u8; 4];
                    for (index, slot) in out.iter_mut().enumerate() {
                        let digit = hex.as_bytes()[index];
                        let value = (digit as char).to_digit(16).unwrap_or(0) as u8;
                        *slot = value * 17;
                    }
                    return Some(out);
                }
                6 => {
                    let mut out = [0u8; 4];
                    for index in 0..3 {
                        out[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
                    }
                    out[3] = 255;
                    return Some(out);
                }
                8 => {
                    let mut out = [0u8; 4];
                    for index in 0..4 {
                        out[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
                    }
                    return Some(out);
                }
                _ => {}
            }
        }
    }

    // rgb(r, g, b) / rgba(r, g, b, a)
    if let Some(values) = parse_functional(&color, "rgba") {
        if values.len() == 4 {
            return Some([
                values[0].clamp(0.0, 255.0) as u8,
                values[1].clamp(0.0, 255.0) as u8,
                values[2].clamp(0.0, 255.0) as u8,
                values[3].clamp(0.0, 255.0) as u8,
            ]);
        }
    }
    if let Some(values) = parse_functional(&color, "rgb") {
        if values.len() == 3 {
            return Some([
                values[0].clamp(0.0, 255.0) as u8,
                values[1].clamp(0.0, 255.0) as u8,
                values[2].clamp(0.0, 255.0) as u8,
                255,
            ]);
        }
    }

    None
}

/// Parses `name(a, b, c)` into its numeric arguments.
fn parse_functional(color: &str, name: &str) -> Option<Vec<f64>> {
    let rest = color.strip_prefix(name)?;
    let rest = rest.strip_prefix('(')?;
    let rest = rest.strip_suffix(')')?;
    let mut values = Vec::new();
    for part in rest.split(',') {
        values.push(part.trim().parse::<f64>().ok()?);
    }
    Some(values)
}

/// Looks up a CSS colour name.
fn named_color(name: &str) -> Option<Rgba> {
    if name == "transparent" {
        return Some([0, 0, 0, 0]);
    }
    let hex = NAMED_COLORS
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| *value)?;
    Some([
        (hex >> 16) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
        255,
    ])
}

/// The CSS colour keywords understood by `PIL.ImageColor`.
const NAMED_COLORS: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_hex_colours() {
        assert_eq!(parse_color_str("#ffffff").unwrap(), [255, 255, 255, 255]);
        assert_eq!(parse_color_str("#000").unwrap(), [0, 0, 0, 255]);
        assert_eq!(parse_color_str("#242424").unwrap(), [0x24, 0x24, 0x24, 255]);
        assert_eq!(
            parse_color_str("#ffffffff").unwrap(),
            [255, 255, 255, 255]
        );
        assert_eq!(parse_color_str("#ffffff00").unwrap(), [255, 255, 255, 0]);
    }

    #[test]
    fn parses_named_colours() {
        assert_eq!(parse_color_str("white").unwrap(), [255, 255, 255, 255]);
        assert_eq!(parse_color_str("black").unwrap(), [0, 0, 0, 255]);
        assert_eq!(parse_color_str("red").unwrap(), [255, 0, 0, 255]);
        assert_eq!(
            parse_color_str("transparent").unwrap(),
            [0, 0, 0, 0]
        );
        assert_eq!(parse_color_str("BLACK").unwrap(), [0, 0, 0, 255]);
    }

    #[test]
    fn parses_tuple_strings() {
        assert_eq!(
            parse_color_str("(232,141,52)").unwrap(),
            [232, 141, 52, 255]
        );
        assert_eq!(
            parse_color_str("(232,141,52,128)").unwrap(),
            [232, 141, 52, 128]
        );
        assert_eq!(
            parse_color_str("255, 255, 255").unwrap(),
            [255, 255, 255, 255]
        );
    }

    #[test]
    fn parses_json_colours() {
        assert_eq!(
            parse_color(&json!([232, 141, 52])).unwrap(),
            [232, 141, 52, 255]
        );
        assert_eq!(
            parse_color(&json!([232, 141, 52, 12])).unwrap(),
            [232, 141, 52, 12]
        );
        assert_eq!(
            parse_color(&json!("white")).unwrap(),
            [255, 255, 255, 255]
        );
    }

    #[test]
    fn rejects_broken_colours() {
        assert!(parse_color_str("not-a-colour").is_err());
        assert!(parse_color(&json!(12)).is_err());
    }
}
