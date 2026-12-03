// SPDX-License-Identifier: MIT
//! Small sRGB colour type used by the model, presets, and validation.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};

/// Straight-alpha sRGB colour. Channels are stored as authored, 0-255.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    /// Parse `#rgb`, `#rrggbb`, or `#rrggbbaa`.
    pub fn parse(value: &str) -> Result<Self> {
        let raw = value.trim();
        let hex = raw
            .strip_prefix('#')
            .ok_or_else(|| Error::Invalid(format!("colour {raw:?} must start with #")))?;
        let parse = |s: &str| u8::from_str_radix(s, 16);
        let (r, g, b, a) = match hex.len() {
            3 => {
                let mut chars = hex.chars();
                let mut next = || -> Result<u8> {
                    let ch = chars
                        .next()
                        .ok_or_else(|| Error::Invalid(format!("colour {raw:?} is too short")))?;
                    let v = ch.to_digit(16).ok_or_else(|| {
                        Error::Invalid(format!("colour {raw:?} is not hexadecimal"))
                    })?;
                    Ok((v * 17) as u8)
                };
                (next()?, next()?, next()?, 255)
            }
            6 | 8 => {
                let r = parse(&hex[0..2])
                    .map_err(|_| Error::Invalid(format!("colour {raw:?} is not hexadecimal")))?;
                let g = parse(&hex[2..4])
                    .map_err(|_| Error::Invalid(format!("colour {raw:?} is not hexadecimal")))?;
                let b = parse(&hex[4..6])
                    .map_err(|_| Error::Invalid(format!("colour {raw:?} is not hexadecimal")))?;
                let a = if hex.len() == 8 {
                    parse(&hex[6..8])
                        .map_err(|_| Error::Invalid(format!("colour {raw:?} is not hexadecimal")))?
                } else {
                    255
                };
                (r, g, b, a)
            }
            _ => {
                return Err(Error::Invalid(format!(
                    "colour {raw:?} must be #rgb, #rrggbb, or #rrggbbaa"
                )));
            }
        };
        Ok(Self { r, g, b, a })
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// Relative luminance per WCAG 2.1, using the sRGB transfer function.
    pub fn luminance(self) -> f32 {
        fn channel(v: u8) -> f32 {
            let c = v as f32 / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG contrast ratio between two opaque colours. Alpha is ignored.
    pub fn contrast(self, other: Self) -> f32 {
        let a = self.luminance();
        let b = other.luminance();
        let (light, dark) = if a >= b { (a, b) } else { (b, a) };
        (light + 0.05) / (dark + 0.05)
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| {
            (a as f32 + (b as f32 - a as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn parses_short_and_long_hex() {
        assert_eq!(
            Rgba::parse("#fff").unwrap(),
            Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255
            }
        );
        assert_eq!(
            Rgba::parse("#39d0ff").unwrap(),
            Rgba {
                r: 57,
                g: 208,
                b: 255,
                a: 255
            }
        );
        assert_eq!(Rgba::parse("#00000000").unwrap(), Rgba::TRANSPARENT);
        assert!(Rgba::parse("39d0ff").is_err());
    }

    #[test]
    fn contrast_of_black_and_white_is_21() {
        let ratio = Rgba::BLACK.contrast(Rgba::WHITE);
        assert!((ratio - 21.0).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn round_trips_through_hex() {
        let colour = Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 4,
        };
        assert_eq!(Rgba::parse(&colour.to_hex()).unwrap(), colour);
    }
}
