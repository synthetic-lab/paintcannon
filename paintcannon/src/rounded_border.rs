use std::collections::{hash_map::RandomState, HashMap};
use std::hash::BuildHasher;
use std::io::{self, Write};
use std::ops::Range;
use std::sync::Arc;

use crate::frame::ClipRect;
use crate::style::{BorderStyle, DivStyle};
use crate::terminal::{base64_encode, TerminalSize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellPixels {
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl CellPixels {
    pub(crate) fn from_terminal(size: TerminalSize) -> Option<Self> {
        let width = (size.pixel_width + size.cols / 2).checked_div(size.cols)? as usize;
        let height = (size.pixel_height + size.rows / 2).checked_div(size.rows)? as usize;
        (width > 0 && height > 0 && width * height <= 1024 * 1024).then_some(Self { width, height })
    }
}

pub(crate) struct RoundedBorder {
    cell: CellPixels,
    rect: ClipRect,
    radius: f32,
    top: bool,
    bottom: bool,
    left: bool,
    right: bool,
}

impl RoundedBorder {
    pub(crate) fn new(
        cell: CellPixels,
        rect: ClipRect,
        style: &DivStyle,
        columns: usize,
    ) -> Option<Self> {
        let rounded = BorderStyle::RoundedBestEffort;
        let top = style.border_top == rounded;
        let bottom = style.border_bottom == rounded;
        let left = style.border_left == rounded;
        let right = style.border_right == rounded;
        if !(top || bottom)
            || !(left || right)
            || rect.left >= rect.right
            || rect.top >= rect.bottom
        {
            return None;
        }
        let width = (rect.right - rect.left) as f32 * cell.width as f32;
        let height = (rect.bottom - rect.top) as f32 * cell.height as f32;
        let radius = ((columns * cell.width).min(cell.height) as f32)
            .min(width / if left && right { 2.0 } else { 1.0 })
            .min(height / if top && bottom { 2.0 } else { 1.0 });
        Some(Self {
            cell,
            rect,
            radius,
            top,
            bottom,
            left,
            right,
        })
    }

    pub(crate) fn tile(&self, x: i32, y: i32) -> Option<Curve> {
        let top = self.top && y == self.rect.top;
        let bottom = self.bottom && y == self.rect.bottom - 1;
        if !top && !bottom {
            return None;
        }
        let width = self.cell.width as f32;
        let height = self.cell.height as f32;
        let left = if self.left {
            self.radius - (x - self.rect.left) as f32 * width
        } else {
            0.0
        };
        let right = if self.right {
            (self.rect.right - x) as f32 * width - self.radius
        } else {
            width
        };
        if left <= 0.0 && right >= width {
            return None;
        }
        let upper = if top { self.radius } else { 0.0 };
        let lower = if bottom { height - self.radius } else { height };
        Some(Curve {
            radius: self.radius,
            cell: self.cell,
            horizontal_centers: left..right,
            vertical_centers: upper..lower,
        })
    }
}

pub(crate) struct Curve {
    cell: CellPixels,
    radius: f32,
    horizontal_centers: Range<f32>,
    vertical_centers: Range<f32>,
}

fn distance_to_centers(pixel: usize, centers: &Range<f32>) -> f32 {
    let center = pixel as f32 + 0.5;
    (centers.start - center).max(center - centers.end).max(0.0)
}

impl Curve {
    pub(crate) fn paint(&self, fill: (u8, u8, u8), under: Option<&Tile>) -> Tile {
        let mut pixels = Vec::with_capacity(self.cell.width * self.cell.height);
        for y in 0..self.cell.height {
            let dy = distance_to_centers(y, &self.vertical_centers);
            for x in 0..self.cell.width {
                let dx = distance_to_centers(x, &self.horizontal_centers);
                let coverage = (self.radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                let pixel = match under {
                    Some(tile) => mix_pixel(
                        tile.pixels[pixels.len()],
                        [fill.0, fill.1, fill.2, 255],
                        coverage,
                    ),
                    None => [fill.0, fill.1, fill.2, (255.0 * coverage).round() as u8],
                };
                pixels.push(pixel);
            }
        }
        Tile {
            cell: self.cell,
            pixels: pixels.into(),
        }
    }
}

fn mix_pixel(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let wa = (1.0 - t) * f32::from(a[3]);
    let wb = t * f32::from(b[3]);
    let alpha = wa + wb;
    if alpha == 0.0 {
        return [0; 4];
    }
    let channel = |i: usize| ((wa * f32::from(a[i]) + wb * f32::from(b[i])) / alpha).round() as u8;
    [channel(0), channel(1), channel(2), alpha.round() as u8]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    cell: CellPixels,
    pixels: Arc<[[u8; 4]]>,
}

impl Tile {
    pub(crate) fn composite(
        under: Option<&Self>,
        over: Option<&Self>,
        under_surface: (u8, u8, u8),
        over_surface: (u8, u8, u8),
        opacity: f32,
    ) -> Option<Self> {
        let cell = over.or(under)?.cell;
        let pixels = (0..cell.width * cell.height)
            .map(|i| {
                let a = under.map_or([0; 4], |tile| tile.pixels[i]);
                let b = over.map_or([0; 4], |tile| tile.pixels[i]);
                let alpha = a[3].max(b[3]);
                if alpha == 0 || under_surface == over_surface {
                    return mix_pixel(a, b, opacity);
                }
                let on_surface = |pixel: [u8; 4], (r, g, b)| {
                    mix_pixel(
                        [r, g, b, alpha],
                        [pixel[0], pixel[1], pixel[2], alpha],
                        f32::from(pixel[3]) / f32::from(alpha),
                    )
                };
                mix_pixel(
                    on_surface(a, under_surface),
                    on_surface(b, over_surface),
                    opacity,
                )
            })
            .collect();
        Some(Self { cell, pixels })
    }

    fn upload(&self, out: &mut impl Write, id: u32, x: usize, y: usize) -> io::Result<()> {
        let encoded = base64_encode(self.pixels.as_flattened());
        write!(
            out,
            "\x1b[{};{}H\x1b_Ga=T,f=32,i={id},s={},v={},c=1,r=1,C=1,",
            y + 1,
            x + 1,
            self.cell.width,
            self.cell.height
        )?;
        let mut chunks = encoded.as_bytes().chunks(4096).peekable();
        while let Some(chunk) = chunks.next() {
            let more = chunks.peek().is_some();
            write!(out, "q=2,m={};", u8::from(more))?;
            out.write_all(chunk)?;
            out.write_all(b"\x1b\\")?;
            if more {
                out.write_all(b"\x1b_G")?;
            }
        }
        Ok(())
    }
}

pub(crate) struct KittyImages {
    ids: HashMap<usize, u32>,
    next_id: u32,
}

impl KittyImages {
    pub(crate) fn new() -> Self {
        Self {
            ids: HashMap::new(),
            next_id: (RandomState::new().hash_one(0u8) as u32).max(1),
        }
    }

    pub(crate) fn update(
        &mut self,
        out: &mut impl Write,
        width: usize,
        tiles: &HashMap<usize, Tile>,
        previous: Option<&HashMap<usize, Tile>>,
    ) -> io::Result<()> {
        for (&index, &id) in &self.ids {
            if !tiles.contains_key(&index) {
                delete_image(out, id)?;
            }
        }
        for (&index, tile) in tiles {
            if self.ids.contains_key(&index) && previous.and_then(|p| p.get(&index)) == Some(tile) {
                continue;
            }
            let id = self.ids.entry(index).or_insert_with(|| {
                let id = self.next_id;
                self.next_id = id.wrapping_add(1).max(1);
                id
            });
            tile.upload(out, *id, index % width, index / width)?;
        }
        if self.ids.len() > tiles.len() {
            out.flush()?;
            self.ids.retain(|index, _| tiles.contains_key(index));
        }
        Ok(())
    }

    pub(crate) fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        if !self.ids.is_empty() {
            for &id in self.ids.values() {
                delete_image(out, id)?;
            }
            out.flush()?;
            self.ids.clear();
        }
        Ok(())
    }
}

fn delete_image(out: &mut impl Write, id: u32) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposing_curves_in_one_column_share_the_available_width() {
        let cell = CellPixels {
            width: 8,
            height: 16,
        };
        let style = DivStyle {
            border_top: BorderStyle::RoundedBestEffort,
            border_right: BorderStyle::RoundedBestEffort,
            border_bottom: BorderStyle::RoundedBestEffort,
            border_left: BorderStyle::RoundedBestEffort,
            ..Default::default()
        };
        let border = RoundedBorder::new(cell, ClipRect::new(0, 0, 1, 1), &style, 2).unwrap();
        let tile = border.tile(0, 0).unwrap().paint((255, 255, 255), None);
        let alpha = |x: usize, y: usize| tile.pixels[y * cell.width + x][3];
        for x in 0..cell.width {
            assert_eq!(alpha(x, 0), alpha(cell.width - 1 - x, 0));
            assert_eq!(alpha(x, 0), alpha(x, cell.height - 1));
        }
        assert_eq!(alpha(0, 0), 0);
        assert!((1..255).contains(&alpha(1, 1)));
        assert!(alpha(3, 0) > 240);
        assert_eq!(alpha(0, 8), 255);
    }
}
