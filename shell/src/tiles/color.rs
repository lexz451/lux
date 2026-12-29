//! Colors in Oklab (https://bottosson.github.io/posts/oklab/), where equal steps look
//! equal, as `pastel` in theme/generate.py has them.

use std::sync::LazyLock;

/// Lightness from 0 to 1, and two axes of color.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|value| {
        let v = value as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
});

fn encode(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u8
}

impl Lab {
    pub fn new(rgb: [u8; 3]) -> Lab {
        let [r, g, b] = rgb.map(|v| LINEAR[usize::from(v)]);
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }

    /// From a lightness, how colorful it is, and the hue in radians.
    pub fn from_hue(l: f32, chroma: f32, hue: f32) -> Lab {
        let (b, a) = hue.sin_cos();
        Lab {
            l,
            a: a * chroma,
            b: b * chroma,
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        let l = (self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b).powi(3);
        let m = (self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b).powi(3);
        let s = (self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b).powi(3);
        [
            encode(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
            encode(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
            encode(-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s),
        ]
    }

    pub fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }

    pub fn hue(self) -> f32 {
        self.b.atan2(self.a)
    }

    pub fn distance(self, other: Lab) -> f32 {
        let (l, a, b) = (self.l - other.l, self.a - other.a, self.b - other.b);
        (l * l + a * a + b * b).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::Lab;

    #[test]
    fn goes_there_and_back() {
        for rgb in [[0, 0, 0], [255, 255, 255], [200, 30, 90], [3, 180, 77]] {
            assert_eq!(Lab::new(rgb).rgb(), rgb);
        }
        assert!((Lab::new([255, 255, 255]).l - 1.0).abs() < 0.001);
        // Red, as the page above has it.
        let red = Lab::new([255, 0, 0]);
        assert!((red.l - 0.628).abs() < 0.001 && (red.a - 0.225).abs() < 0.001);
    }
}
