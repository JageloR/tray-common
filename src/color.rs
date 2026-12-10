//! Цвет и контраст.
//!
//! Тип [`Rgb`] намеренно не зависит от `ksni`, `image` или `tray-icon`:
//! приложение само решает, как превратить его в пиксели. Разбор понимает
//! формы, которые встречаются в QSS, `panel.conf` и конфигах панелей:
//! `#rgb`, `#rrggbb`, `rgb(...)`, `rgba(...)` и сериализованный QColor
//! (`@Variant(...)`).

/// Непрозрачный цвет sRGB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    /// Тёмный текст для светлой панели.
    pub const TEXT_ON_LIGHT: Self = Self {
        r: 24,
        g: 24,
        b: 24,
    };

    /// Светлый текст для тёмной панели.
    pub const TEXT_ON_DARK: Self = Self::WHITE;

    /// Яркость, выше которой фон считается светлым.
    pub const LIGHT_LUMA: f64 = 0.4;

    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Относительная яркость по sRGB (WCAG 2.1), 0.0 — чёрный, 1.0 — белый.
    #[must_use]
    pub fn luminance(self) -> f64 {
        fn channel(value: u8) -> f64 {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Контраст с другим цветом по WCAG 2.1 (1.0 … 21.0).
    #[must_use]
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[must_use]
    pub fn is_light(self) -> bool {
        self.luminance() > Self::LIGHT_LUMA
    }

    /// Читаемый цвет текста на этом фоне.
    #[must_use]
    pub fn foreground_on(self) -> Self {
        if self.is_light() {
            Self::TEXT_ON_LIGHT
        } else {
            Self::TEXT_ON_DARK
        }
    }

    #[must_use]
    pub const fn to_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// `#rrggbb` — в нижнем регистре, без альфы.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Разобрать значение CSS/QSS.
    ///
    /// Понимает `#rgb`, `#rrggbb`, `rgb(...)` и `rgba(...)`; альфа
    /// игнорируется. `transparent`, `inherit`, `none`, градиенты и `url(...)`
    /// дают `None`: это не цвет, а ссылка или отсутствие заливки.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let value = raw.trim();
        if value.is_empty() {
            return None;
        }
        let lower = value.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "transparent" | "inherit" | "inherit !important" | "none" | "initial" | "unset"
        ) || lower.starts_with("url(")
            || lower.starts_with("linear-gradient")
            || lower.starts_with("radial-gradient")
            || lower.starts_with("conic-gradient")
            || lower.starts_with("qlineargradient")
        {
            return None;
        }

        let value = lower.strip_suffix("!important").unwrap_or(&lower).trim();

        if let Some(hex) = value.strip_prefix('#') {
            return Self::parse_hex_body(hex);
        }
        if value.starts_with("rgb(") || value.starts_with("rgba(") {
            return Self::parse_rgb_function(value);
        }
        None
    }

    /// Разобрать `#rgb` или `#rrggbb`; `#` можно опустить.
    #[must_use]
    pub fn parse_hex(raw: &str) -> Option<Self> {
        let value = raw.trim();
        let hex = value.strip_prefix('#').unwrap_or(value);
        Self::parse_hex_body(hex)
    }

    fn parse_hex_body(hex: &str) -> Option<Self> {
        if !hex.is_ascii() {
            return None;
        }
        match hex.len() {
            3 => {
                let mut out = [0u8; 3];
                for (i, c) in hex.chars().enumerate() {
                    out[i] = c.to_digit(16)? as u8 * 17;
                }
                Some(Self::new(out[0], out[1], out[2]))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Self::new(r, g, b))
            }
            _ => None,
        }
    }

    fn parse_rgb_function(value: &str) -> Option<Self> {
        let open = value.find('(')?;
        let close = value.rfind(')')?;
        if close <= open {
            return None;
        }
        let mut channels = [0u8; 3];
        let mut count = 0;
        for (i, part) in value[open + 1..close].split(',').take(3).enumerate() {
            channels[i] = parse_channel(part)?;
            count += 1;
        }
        (count == 3).then(|| Self::new(channels[0], channels[1], channels[2]))
    }

    /// `@Variant(\0\0\0\x43\0\xff\xff…)` — сериализованный `QColor` из
    /// `panel.conf`. Панель применяет только сплошной Rgb (`cspec=1`) с
    /// `alpha=65535`; `Invalid` (`cspec=0`) означает «фон не задан».
    #[must_use]
    pub fn parse_qt_variant(raw: &str) -> Option<Self> {
        let value = raw.trim();
        let inner = value.strip_prefix("@Variant(")?.strip_suffix(')')?;
        let mut bytes = Vec::new();
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                bytes.push(c as u8);
                continue;
            }
            match chars.next()? {
                '0' => bytes.push(0),
                'x' => {
                    let hi = chars.next()?.to_digit(16)?;
                    let lo = chars.next()?.to_digit(16)?;
                    bytes.push((hi * 16 + lo) as u8);
                }
                'n' => bytes.push(b'\n'),
                't' => bytes.push(b'\t'),
                '\\' => bytes.push(b'\\'),
                other => bytes.push(other as u8),
            }
        }
        if bytes.len() < 13 || bytes[3] != 0x43 || bytes[4] != 1 {
            return None;
        }
        let channel = |offset: usize| u16::from_be_bytes([bytes[offset], bytes[offset + 1]]);
        let (alpha, r, g, b) = (channel(5), channel(7), channel(9), channel(11));
        if alpha != 65_535 {
            return None;
        }
        let to8 = |value: u16| (value / 257) as u8;
        Some(Self::new(to8(r), to8(g), to8(b)))
    }
}

impl From<(u8, u8, u8)> for Rgb {
    fn from((r, g, b): (u8, u8, u8)) -> Self {
        Self::new(r, g, b)
    }
}

impl From<Rgb> for (u8, u8, u8) {
    fn from(color: Rgb) -> Self {
        (color.r, color.g, color.b)
    }
}

fn parse_channel(raw: &str) -> Option<u8> {
    let value = raw.trim();
    if let Some(percent) = value.strip_suffix('%') {
        let percent: f64 = percent.trim().parse().ok()?;
        return Some((percent.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8);
    }
    let value: f64 = value.parse().ok()?;
    Some(value.clamp(0.0, 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_forms() {
        assert_eq!(Rgb::parse("#fff"), Some(Rgb::new(255, 255, 255)));
        assert_eq!(Rgb::parse("#efefef"), Some(Rgb::new(239, 239, 239)));
        assert_eq!(Rgb::parse_hex("0a0"), Some(Rgb::new(0, 170, 0)));
        assert_eq!(Rgb::parse_hex("#0a0"), Some(Rgb::new(0, 170, 0)));
        assert_eq!(Rgb::parse("#12345"), None);
        assert_eq!(Rgb::parse("#12345678"), None);
    }

    #[test]
    fn rgb_and_rgba() {
        assert_eq!(Rgb::parse("rgb(1, 2, 3)"), Some(Rgb::new(1, 2, 3)));
        assert_eq!(Rgb::parse("rgba(0, 0, 0, 50%)"), Some(Rgb::BLACK));
        assert_eq!(Rgb::parse("rgb(100%, 0%, 0%)"), Some(Rgb::new(255, 0, 0)));
        assert_eq!(
            Rgb::parse("rgb(300, -5, 127.6)"),
            Some(Rgb::new(255, 0, 128))
        );
    }

    #[test]
    fn non_colours_are_rejected() {
        for value in [
            "transparent",
            "inherit",
            "inherit !important",
            "none",
            "url(theme.png)",
            "linear-gradient(#000, #fff)",
            "qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #000)",
        ] {
            assert_eq!(Rgb::parse(value), None, "{value}");
        }
    }

    #[test]
    fn qt_qcolor_only_solid_rgb() {
        let solid = r"@Variant(\0\0\0\x43\x01\xff\xff\0\0\0\0\0\0\0\0)";
        assert_eq!(Rgb::parse_qt_variant(solid), Some(Rgb::BLACK));
        let invalid = r"@Variant(\0\0\0\x43\0\xff\xff\0\0\0\0\0\0\0\0)";
        assert_eq!(Rgb::parse_qt_variant(invalid), None);
    }

    #[test]
    fn luminance_and_contrast() {
        assert!(Rgb::BLACK.luminance() < 0.01);
        assert!(Rgb::WHITE.luminance() > 0.99);
        assert!(Rgb::WHITE.contrast(Rgb::BLACK) > 20.0);
        assert_eq!(Rgb::new(239, 239, 239).foreground_on(), Rgb::TEXT_ON_LIGHT);
        assert_eq!(Rgb::new(48, 48, 48).foreground_on(), Rgb::TEXT_ON_DARK);
    }

    #[test]
    fn tuple_conversions() {
        assert_eq!(Rgb::from((1, 2, 3)), Rgb::new(1, 2, 3));
        assert_eq!(<(u8, u8, u8)>::from(Rgb::new(4, 5, 6)), (4, 5, 6));
    }
}
