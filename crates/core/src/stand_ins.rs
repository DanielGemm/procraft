//! Our stand-ins for the stock shapes and grains brush files name: the drawing moved to
//! `procraft_engine::stand_ins`, so that the engine can draw them without the rest of core. What
//! is here is only the name core's brush reading has always used for it (and the tests that draw
//! them from core's stock brushes and read their edges back on the GPU).

#[cfg(test)]
pub(crate) use procraft_engine::stand_ins::drawn_grain;
pub(crate) use procraft_engine::stand_ins::drawn_shape;

/// The stock blank grain's name, as brush files give it.
pub(crate) const BLANK_GRAIN: &str = "Brush-Preset-Blank.png";

/// How many periods a core brush's stand-in grain draws across its native tile.
pub(crate) const STAND_IN_GRAIN_PERIODS: u32 = 4;

/// The grain a brush file without a readable grain uses: white all over, or black when inverted.
pub(crate) fn blank_grain(inverted: bool) -> (Option<u32>, Option<procraft_engine::brush::Source>) {
    use procraft_engine::brush::Source;

    static BLANK: std::sync::LazyLock<[Source; 2]> = std::sync::LazyLock::new(|| {
        [false, true].map(|inverted| {
            let fill = if inverted { 0 } else { 255 };
            Source::new(vec![fill; procraft_engine::textures::TEXTURE_SIZE.pow(2)])
                .expect("a blank grain is texture size")
                .standing_in_for(procraft_engine::textures::stock_key(BLANK_GRAIN))
        })
    });
    (None, Some(BLANK[usize::from(inverted)].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use procraft_engine::brush::Source;
    use procraft_engine::brushfile::Pick;
    use procraft_engine::stand_ins::{EMPTY_MARGIN, FAINT};
    use procraft_engine::textures::TEXTURE_SIZE;

    /// Of `pixels` (a shape `side` square): how far in from its edges the first texel holding any
    /// ink is, how many texels within `margin` of them are faint (1 to [`FAINT`]), and whether any
    /// there holds more.
    fn border(pixels: &[u8], side: usize, margin: usize) -> (usize, usize, bool) {
        let (mut nearest, mut faint, mut inked) = (side, 0, false);
        for (k, &v) in pixels.iter().enumerate() {
            let (x, y) = (k % side, k / side);
            let edge = x.min(y).min(side - 1 - x).min(side - 1 - y);
            if v > 0 {
                nearest = nearest.min(edge);
            }
            if edge < margin {
                faint += usize::from(v > 0 && v <= FAINT);
                inked |= v > FAINT;
            }
        }
        (nearest, faint, inked)
    }

    /// The stock shapes' stand-ins, drawn (all but the blank square, the stamp's whole square).
    fn stock_shapes() -> Vec<(u64, Source)> {
        let mut seen = std::collections::HashSet::new();
        crate::stock_brushes::SETS
            .iter()
            .flat_map(|set| set.brushes)
            .flat_map(|b| [Some(b), b.second].into_iter().flatten())
            .filter_map(|b| b.shape)
            .filter(|s| s.pick != Pick::Blank && seen.insert((s.key, s.inverted, format!("{:?}", s.pick))))
            .filter_map(|s| Some((s.key, drawn_shape(&s).1?)))
            .collect()
    }

    /// `pixels` (a shape `side` square) has empty edges: none of its outer texels (as many as one
    /// at [`TEXTURE_SIZE`]) holds any ink, nothing faint lies near them, and, unless it has ink
    /// near them itself, its smaller levels down to 32 texels have none at their edges.
    fn assert_empty_edges(pixels: &[u8], side: usize, what: &str) {
        let (nearest, faint, inked) = border(pixels, side, side / EMPTY_MARGIN);
        assert!(nearest >= (side / TEXTURE_SIZE).max(1) && faint == 0, "{what}: ink {nearest} in, {faint} faint");
        if inked {
            return;
        }
        let levels = procraft_gpu::grey_levels(pixels, side as u32).unwrap();
        let (mut at, mut n) = (0, side);
        while n >= 32 {
            let (nearest, ..) = border(&levels[at..at + n * n], n, 1);
            assert!(nearest >= 1, "{what}: ink at the edge of its level {n} across");
            at += n * n;
            n /= 2;
        }
    }

    /// Every stock shape's stand-in has empty edges, as the stock tips have (so that a wet stroke's
    /// many stamps lay no line beside it): at the size brushes hold, and big for a few of them
    /// (all: `every_stock_shape_s_big_picture_has_empty_edges`).
    #[test]
    fn every_stock_shape_has_empty_edges() {
        let shapes = stock_shapes();
        assert!(shapes.len() > 200, "{} shapes", shapes.len());
        let mut checked_big = 0;
        for (n, (key, source)) in shapes.iter().enumerate() {
            assert_empty_edges(&source.pixels.shared(), TEXTURE_SIZE, &format!("{key:016x}"));
            let side = source.pixels.most_side();
            if n % 40 == 0 && side > TEXTURE_SIZE {
                assert_empty_edges(&source.pixels.sharper(side).unwrap(), side, &format!("{key:016x} big"));
                checked_big += 1;
            }
        }
        assert!(checked_big >= 3, "{checked_big}");
    }

    /// [`every_stock_shape_has_empty_edges`] for every stock shape's big picture (minutes: run with
    /// `--ignored`).
    #[test]
    #[ignore]
    fn every_stock_shape_s_big_picture_has_empty_edges() {
        for (key, source) in stock_shapes() {
            let side = source.pixels.most_side();
            if side > TEXTURE_SIZE {
                assert_empty_edges(&source.pixels.sharper(side).unwrap(), side, &format!("{key:016x} big"));
            }
        }
    }
}
