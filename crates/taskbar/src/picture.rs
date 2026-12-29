//! A picture as Windows reads it from the resources of a program: it takes such bytes for an icon.

/// From red, green, blue and how solid, row by row from the top, to a picture of so many pixels on
/// each side. `None` if there are not as many.
pub fn resource(pixels: &[u8], size: u32) -> Option<Vec<u8>> {
    let side = usize::try_from(size).ok().filter(|side| *side > 0)?;
    if pixels.len() != side.checked_mul(side)?.checked_mul(4)? {
        return None;
    }
    // BITMAPINFOHEADER. The height counts the mask below the picture, too.
    let mut out = Vec::new();
    [40, size, size * 2].iter().for_each(|n: &u32| out.extend(n.to_le_bytes()));
    [1, 32].iter().for_each(|n: &u16| out.extend(n.to_le_bytes()));
    out.extend([0; 24]);
    for row in pixels.chunks_exact(side * 4).rev() {
        out.extend(row.as_chunks().0.iter().flat_map(|[red, green, blue, solid]| [*blue, *green, *red, *solid]));
    }
    // The mask hides nothing: how solid each pixel is says it already. Its rows are whole numbers of
    // four bytes.
    out.resize(out.len() + side.div_ceil(32) * 4 * side, 0);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::resource;

    #[test]
    fn it_stands_on_its_head_in_blue_green_red_with_an_empty_mask() {
        let two = [[1, 2, 3, 255], [4, 5, 6, 0], [7, 8, 9, 10], [11, 12, 13, 14]].concat();
        let made = resource(&two, 2).unwrap_or_default();
        assert_eq!(made[..16], [40, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0, 1, 0, 32, 0]);
        assert_eq!(made[16..40], [0; 24]);
        assert_eq!(made[40..56], [9, 8, 7, 10, 13, 12, 11, 14, 3, 2, 1, 255, 6, 5, 4, 0]);
        assert_eq!(made[56..], [0; 8]);
    }

    #[test]
    fn a_wrong_number_of_pixels_is_no_picture() {
        assert_eq!([(0, 0), (15, 2), (17, 2), (16, u32::MAX)].map(|(n, size)| resource(&vec![0; n], size)), [const { None }; 4]);
    }
}
