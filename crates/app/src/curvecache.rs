//! What the Curve Studio keeps between frames (WDEF-021, WDEF-023): a sweep or a swatch is a pure function of the table, the axes and the drivers, so a
//! frame whose inputs are the last frame's reuses the answer; the 2D swatch is one texture of 36 by 24 texels drawn as one image, not 864 rectangles.

use std::sync::Arc;

/// One remembered answer with the inputs it was made for.
pub struct Memo<K, V> {
    slot: Option<(K, V)>,
    /// How often the answer was made again (a counter for the tests and the drag timing).
    pub rebuilds: u64,
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo { slot: None, rebuilds: 0 }
    }
}

impl<K, V: Clone> Memo<K, V> {
    /// The remembered answer when `same` accepts its key, else the one `build` makes (with the key it was made for; it gets the answer it replaces,
    /// to reuse its texture). A refusal is not remembered.
    pub fn get(&mut self, same: impl FnOnce(&K) -> bool, build: impl FnOnce(Option<&V>) -> Result<(K, V), String>) -> Result<V, String> {
        if let Some((k, v)) = &self.slot {
            if same(k) {
                return Ok(v.clone());
            }
        }
        let previous = self.slot.take().map(|(_, v)| v);
        let (k, v) = build(previous.as_ref())?;
        self.rebuilds += 1;
        self.slot = Some((k, v.clone()));
        Ok(v)
    }
}

/// A 2D swatch and its texture: the cells of `swatch` as sRGB texels, the first row the top (the swatch's row 0 is the bottom).
#[derive(Clone)]
pub struct SwatchImage {
    pub swatch: Arc<planet_editor::curve_studio::Swatch2D>,
    pub texture: egui::TextureHandle,
}

/// The texels of `swatch`, flipped so that the bottom row of the swatch is the last row of the image; `to_color` maps a cell's bytes.
pub fn swatch_pixels(swatch: &planet_editor::curve_studio::Swatch2D, to_color: impl Fn([u8; 3]) -> egui::Color32) -> egui::ColorImage {
    let (w, h) = (swatch.width, swatch.height);
    let mut pixels = Vec::with_capacity(w * h);
    for row in (0..h).rev() {
        for ix in 0..w {
            pixels.push(to_color(swatch.rgb[row * w + ix]));
        }
    }
    egui::ColorImage::new([w, h], pixels)
}

impl SwatchImage {
    /// The image of `swatch`; with the `previous` image of the same size the texture is updated in place (a drag changes it every tick, and a new
    /// texture per tick is an allocation and a free on the GPU side).
    pub fn new(
        ctx: &egui::Context,
        name: &str,
        previous: Option<&SwatchImage>,
        swatch: planet_editor::curve_studio::Swatch2D,
        to_color: impl Fn([u8; 3]) -> egui::Color32,
    ) -> Self {
        let image = swatch_pixels(&swatch, to_color);
        let texture = match previous {
            Some(p) if p.texture.size() == image.size => {
                let mut texture = p.texture.clone();
                texture.set(image, egui::TextureOptions::NEAREST);
                texture
            }
            _ => ctx.load_texture(name, image, egui::TextureOptions::NEAREST),
        };
        SwatchImage { swatch: Arc::new(swatch), texture }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_editor::curve_studio::Swatch2D;

    // spec: WDEF-021, VIEW-015
    #[test]
    fn the_texture_has_the_swatchs_bottom_row_last_and_each_cell_in_its_column() {
        // 2 by 2 cells; row 0 is the bottom (the hover readout reads `iy * width + ix` with `iy` up from the bottom).
        let swatch = Swatch2D {
            x_channel: 0,
            y_channel: 1,
            x_range: [0.0, 1.0],
            y_range: [0.0, 1.0],
            width: 2,
            height: 2,
            dominant_ids: vec![0; 4],
            rgb: vec![[1, 0, 0], [2, 0, 0], [3, 0, 0], [4, 0, 0]],
        };
        let image = swatch_pixels(&swatch, |c| egui::Color32::from_rgb(c[0], 0, 0));
        let reds: Vec<u8> = image.pixels.iter().map(|p| p.r()).collect();
        assert_eq!(reds, vec![3, 4, 1, 2], "the top row of the image is the swatch's top row (row 1), the bottom row the swatch's row 0");
        assert_eq!(image.size, [2, 2]);
    }

    // spec: WDEF-021
    #[test]
    fn a_memo_builds_again_only_when_its_key_differs_and_forgets_a_refusal() {
        let mut m: Memo<u32, u32> = Memo::default();
        assert_eq!(m.get(|k| *k == 1, |_| Ok((1, 10))), Ok(10));
        assert_eq!(m.get(|k| *k == 1, |_| panic!("same key: no build")), Ok(10));
        assert_eq!(m.rebuilds, 1);
        assert_eq!(m.get(|k| *k == 2, |_| Ok((2, 20))), Ok(20));
        assert_eq!(m.get(|k| *k == 3, |_| Err("no".to_string())), Err("no".to_string()));
        assert_eq!(m.get(|k| *k == 2, |_| Ok((2, 21))), Ok(21), "a refusal drops the old answer: the next call builds");
        assert_eq!(m.rebuilds, 3);
    }
}
