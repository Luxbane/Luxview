//! Pure pixel operations on RGBA page images: rotation and "night" inversion.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, row-major.
    pub rgba: Vec<u8>,
}

/// Clockwise rotation applied on top of the page's own orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Rotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Rotation {
    /// True when the rotated image has its width and height swapped.
    pub fn swaps_axes(self) -> bool {
        matches!(self, Rotation::Deg90 | Rotation::Deg270)
    }

    /// The next rotation, 90 degrees further clockwise.
    pub fn clockwise(self) -> Self {
        match self {
            Rotation::Deg0 => Rotation::Deg90,
            Rotation::Deg90 => Rotation::Deg180,
            Rotation::Deg180 => Rotation::Deg270,
            Rotation::Deg270 => Rotation::Deg0,
        }
    }
}

/// Inverts the colour channels, leaving alpha untouched.
pub fn invert_rgb(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        px[0] = 255 - px[0];
        px[1] = 255 - px[1];
        px[2] = 255 - px[2];
    }
}

/// Rotates the image clockwise by `rotation`.
pub fn rotate(image: PageImage, rotation: Rotation) -> PageImage {
    if rotation == Rotation::Deg0 {
        return image;
    }
    let (w, h) = (image.width as usize, image.height as usize);
    let (new_w, new_h) = if rotation.swaps_axes() { (h, w) } else { (w, h) };
    let mut out = vec![0u8; image.rgba.len()];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match rotation {
                Rotation::Deg0 => (x, y),
                Rotation::Deg90 => (h - 1 - y, x),
                Rotation::Deg180 => (w - 1 - x, h - 1 - y),
                Rotation::Deg270 => (y, w - 1 - x),
            };
            let src = (y * w + x) * 4;
            let dst = (ny * new_w + nx) * 4;
            out[dst..dst + 4].copy_from_slice(&image.rgba[src..src + 4]);
        }
    }
    PageImage {
        width: new_w as u32,
        height: new_h as u32,
        rgba: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 wide, 2 high. The red channel holds the labels:
    ///   1 2 3
    ///   4 5 6
    fn labelled() -> PageImage {
        let mut rgba = Vec::new();
        for label in 1u8..=6 {
            rgba.extend_from_slice(&[label, 0, 0, 255]);
        }
        PageImage {
            width: 3,
            height: 2,
            rgba,
        }
    }

    fn labels(img: &PageImage) -> Vec<u8> {
        img.rgba.chunks_exact(4).map(|p| p[0]).collect()
    }

    #[test]
    fn rotate_0_is_identity() {
        let img = rotate(labelled(), Rotation::Deg0);
        assert_eq!((img.width, img.height), (3, 2));
        assert_eq!(labels(&img), vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn rotate_90_clockwise() {
        let img = rotate(labelled(), Rotation::Deg90);
        assert_eq!((img.width, img.height), (2, 3));
        assert_eq!(labels(&img), vec![4, 1, 5, 2, 6, 3]);
    }

    #[test]
    fn rotate_180() {
        let img = rotate(labelled(), Rotation::Deg180);
        assert_eq!((img.width, img.height), (3, 2));
        assert_eq!(labels(&img), vec![6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn rotate_270_clockwise() {
        let img = rotate(labelled(), Rotation::Deg270);
        assert_eq!((img.width, img.height), (2, 3));
        assert_eq!(labels(&img), vec![3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn four_quarter_turns_restore_the_image() {
        let mut img = labelled();
        let mut r = Rotation::Deg0;
        for _ in 0..4 {
            r = r.clockwise();
            img = rotate(img, Rotation::Deg90);
        }
        assert_eq!(r, Rotation::Deg0);
        assert_eq!(img, labelled());
    }

    #[test]
    fn invert_flips_rgb_and_keeps_alpha() {
        let mut px = [10u8, 20, 30, 200, 0, 255, 128, 7];
        invert_rgb(&mut px);
        assert_eq!(px, [245, 235, 225, 200, 255, 0, 127, 7]);
    }
}
