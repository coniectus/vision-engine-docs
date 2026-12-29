//! The picture on the clipboard. The web view of Linux does not hand it to the page when it is pasted.
use gtk::gdk;

/// Dots of a picture at most, like in the page.
const MOST: usize = 24_000_000;

/// Width, height and four bytes for each dot. Clear parts count as white.
pub fn picture() -> Option<Vec<u8>> {
    let image = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).wait_for_image()?;
    let (width, height) = (
        usize::try_from(image.width()).ok()?,
        usize::try_from(image.height()).ok()?,
    );
    let (row, parts) = (
        usize::try_from(image.rowstride()).ok()?,
        usize::try_from(image.n_channels()).ok()?,
    );
    if width * height > MOST || image.bits_per_sample() != 8 {
        return None;
    }
    flat(&image.read_pixel_bytes(), width, height, row, parts)
}

fn flat(bytes: &[u8], width: usize, height: usize, row: usize, parts: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || !matches!(parts, 3 | 4) {
        return None;
    }
    let mut out = Vec::with_capacity(8 + width * height * 4);
    out.extend((width as u32).to_le_bytes());
    out.extend((height as u32).to_le_bytes());
    for y in 0..height {
        for dot in bytes
            .get(y * row..y * row + width * parts)?
            .chunks_exact(parts)
        {
            let seen = dot.get(3).map_or(255, |a| u32::from(*a));
            out.extend(
                dot[..3]
                    .iter()
                    .map(|c| ((u32::from(*c) * seen + 255 * (255 - seen)) / 255) as u8),
            );
            out.push(255);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::flat;

    #[test]
    fn rows_with_room_at_their_end_and_clear_dots_are_read() {
        // Two rows of one dot each, with two bytes of room between them.
        let solid = flat(&[1, 2, 3, 0, 0, 4, 5, 6], 1, 2, 5, 3).unwrap();
        assert_eq!(solid, [1, 0, 0, 0, 2, 0, 0, 0, 1, 2, 3, 255, 4, 5, 6, 255]);
        let clear = flat(&[9, 9, 9, 0], 1, 1, 4, 4).unwrap();
        assert_eq!(clear[8..], [255; 4]);
        assert!(flat(&[1, 2], 1, 1, 3, 3).is_none());
    }
}
