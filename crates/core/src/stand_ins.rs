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

    static BLANK: std::sync::LazyLock<[Option<Source>; 2]> = std::sync::LazyLock::new(|| {
        [false, true].map(|inverted| {
            let fill = if inverted { 0 } else { 255 };
            Source::new(vec![fill; procraft_engine::textures::TEXTURE_SIZE.pow(2)])
                .map(|source| source.standing_in_for(procraft_engine::textures::stock_key(BLANK_GRAIN)))
        })
    });
    (None, BLANK.get(usize::from(inverted)).cloned().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    use procraft_engine::brush::Source;
    use procraft_engine::brushfile::{Pick, StandIn};
    use procraft_engine::stand_ins::{EMPTY_MARGIN, FAINT, sharpest};
    use procraft_engine::textures::{self, TEXTURE_SIZE};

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

    /// A stock grain whose spectrum or marks were measured stands in as noise or marks drawn from
    /// them, tiled at the stock image's own proportions: fixed to the canvas, as wide as the image
    /// times the file's scale over root two (as a brush file's own image is); moving, read as the
    /// image is, stamp by stamp. Its big picture is as big as the image (as far as its spectrum was
    /// measured), and it is the grain the engine draws, inverted for a brush that inverts it.
    ///
    /// The stock brushes draw with the recreated stock picture where one ships (`stock_images`),
    /// so each is given its stand-in here, as a brush file naming its picture got it before: the
    /// stand-in is what a file naming a stock picture we don't ship draws with.
    #[test]
    fn a_grain_with_measured_spectrum_or_marks_stands_in_at_the_stock_image_s_proportions() {
        use procraft_engine::brush::GrainMode;
        let sets = crate::stock_library::shipped();
        let stood_in: Vec<procraft_engine::brush::Brush> = sets[crate::stock_library::LEGACY_SETS..]
            .iter()
            .zip(crate::stock_brushes::SETS)
            .flat_map(|(set, kept)| set.brushes.iter().zip(kept.brushes))
            .map(|(b, entry)| {
                assert_eq!(b.name, entry.name);
                let mut b = b.clone();
                if let Some(slot) = entry.grain.filter(|slot| slot.pick != Pick::Blank) {
                    (b.grain.image, b.grain.source) = drawn_grain(&slot);
                    b.grain_file = None;
                }
                b
            })
            .collect();
        let (mut fixed, mut moving, mut marked) = (0, 0, 0);
        for b in &stood_in {
            let Some(source) = &b.grain.source else { continue };
            let Some(key) = source.stand_in_for else { continue };
            let Some(width) = textures::measured_stand_in_width(key) else { continue };
            assert!(b.grain.image.is_some(), "{}", b.name);
            // Worn paper draws on its octaves as a quarter-share tile, so a brush naming it
            // moves and fixes at that share of the stock image's width.
            let share = if b.grain.image == Some(textures::grain::WORN) { textures::OCTAVE_SHARE } else { 1.0 };
            if b.grain.mode == GrainMode::Moving {
                let tile = b.grain.scale * share;
                assert!(
                    (b.grain_tile() - tile).abs() <= 1e-3 * tile.max(1.0),
                    "{}: {} against {tile}",
                    b.name,
                    b.grain_tile()
                );
                moving += 1;
            } else {
                let tile = width * b.grain.file_scale() / std::f32::consts::SQRT_2 * share;
                assert!(
                    (b.grain_tile() - tile).abs() <= 1e-3 * tile.max(1.0),
                    "{}: {} against {tile}",
                    b.name,
                    b.grain_tile()
                );
                fixed += 1;
            }
            let image = b.grain.image.expect("the grain was drawn");
            let tones = textures::stock_grain_tones_of(key);
            // The engine's order of pictures in `stand_ins::drawn_grain_at_periods`: worn paper
            // and fixed patterns keep their own drawings instead of a measured spectrum.
            let most = if textures::stock_grain_marks_of(key).is_some() {
                marked += 1;
                sharpest(Some(width.round() as usize))
            } else if let Some(spectrum) = textures::spectral_stand_in(key)
                && image != textures::grain::WORN
                && !textures::drawn_to_stock_size(image)
            {
                sharpest(Some(spectrum.width.round() as usize)).min(spectrum.side.max(TEXTURE_SIZE))
            } else if textures::drawn_by_octaves(image)
                && let Some((octave_width, _)) = textures::stock_grain_octaves_of(key)
                && tones.is_some()
            {
                sharpest(Some((octave_width * share).round() as usize))
            } else if image < textures::GRAIN_COUNT && (textures::drawn_to_stock_size(image) || tones.is_some()) {
                if textures::grain_sharpens(image) { sharpest(textures::stock_grain_side(key)) } else { TEXTURE_SIZE }
            } else {
                panic!("{}: grain {image} has no picture", b.name);
            };
            assert_eq!(source.pixels.most_side(), most, "{}", b.name);
        }
        assert!(fixed > 20 && moving > 20 && marked > 0, "{fixed} fixed, {moving} moving, {marked} as marks");
        // drawn as the engine draws it, inverted for a brush that inverts it
        let first = |marks: bool| {
            crate::stock_brushes::SETS
                .iter()
                .flat_map(|set| set.brushes)
                .filter_map(|b| b.grain)
                .find(|s| {
                    matches!(s.pick, Pick::Ours(Some(_)))
                        && textures::stock_grain_marks_of(s.key).is_some() == marks
                        && textures::measured_stand_in_width(s.key).is_some()
                })
                .unwrap()
                .key
        };
        let key = first(false);
        let (spectrum, tones) =
            (textures::spectral_stand_in(key).unwrap(), textures::stock_grain_tones_of(key).unwrap());
        let spectral = textures::spectral_grain_at(&spectrum, &tones, TEXTURE_SIZE);
        let key_of_marks = first(true);
        let marks = textures::marks_grain_at(&textures::stock_grain_marks_of(key_of_marks).unwrap(), TEXTURE_SIZE);
        for (key, want) in [(key, spectral), (key_of_marks, marks)] {
            for inverted in [false, true] {
                let s = StandIn { pick: Pick::Ours(Some(textures::grain::MOTTLED)), key, inverted };
                let (_, source) = drawn_grain(&s);
                let got = source.unwrap().pixels.shared();
                let flipped: Vec<u8> = want.iter().map(|&v| if inverted { 255 - v } else { v }).collect();
                assert!(*got == flipped, "{key:016x} inverted {inverted}");
            }
        }
    }

    /// Every stock stand-in's picture, for looking at them beside what they stand in for:
    /// `<shape|grain>-<id>.png` at the size brushes hold and `<...>-big.png` at its big picture's side
    /// (at most `DUMP_BIG`, 1024 unless given), and `stand_ins.tsv`, a line for each brush (and
    /// second) with each picture it draws, the stock image it stands in for and, for a grain, its
    /// tile. `PROCRAFT_DUMP=dir cargo test -p procraft-core dump_stand_ins -- --ignored`
    #[test]
    #[ignore]
    fn dump_stand_ins() {
        let Ok(dir) = std::env::var("PROCRAFT_DUMP") else { return };
        let big: usize = std::env::var("DUMP_BIG").ok().and_then(|v| v.parse().ok()).unwrap_or(1024);
        let grey = |pixels: &[u8], side: usize| {
            let rgba: Vec<u8> = pixels.iter().flat_map(|&v| [v, v, v, 255]).collect();
            crate::project::rgba_png(side as u32, side as u32, &rgba)
        };
        let mut written = std::collections::HashSet::new();
        let mut rows =
            String::from("brush\tpart\tkind\tid\tstock\tindex\tmode\tscale\ttile\tfile_scale\tbig\tinverted\n");
        let sets = crate::stock_library::shipped();
        for (set, stock) in sets[crate::stock_library::LEGACY_SETS..].iter().zip(crate::stock_brushes::SETS) {
            for (first, kept) in set.brushes.iter().zip(stock.brushes) {
                let parts = std::iter::once(("first", first, kept));
                let seconds = first.secondary.as_deref().zip(kept.second).map(|(s, k)| ("second", s, k));
                for (part, b, k) in parts.chain(seconds) {
                    let looks = [
                        ("shape", &b.shape.source, b.shape.image, k.shape),
                        ("grain", &b.grain.source, b.grain.image, k.grain),
                    ];
                    for (kind, source, index, stand_in) in looks {
                        let Some(source) = source else { continue };
                        let side = source.pixels.most_side().min(big);
                        if written.insert((kind, source.id)) {
                            let pixels = source.pixels.shared();
                            std::fs::write(format!("{dir}/{kind}-{:016x}.png", source.id), grey(&pixels, 256)).unwrap();
                            if side > 256
                                && let Some(sharper) = source.pixels.sharper(side)
                            {
                                std::fs::write(
                                    format!("{dir}/{kind}-{:016x}-big.png", source.id),
                                    grey(&sharper, side),
                                )
                                .unwrap();
                            }
                        }
                        let (mode, scale, tile, file_scale) = if kind == "grain" {
                            (format!("{:?}", b.grain.mode), b.grain.scale, b.grain_tile(), b.grain.file_scale())
                        } else {
                            (String::new(), 0.0, 0.0, 0.0)
                        };
                        rows += &format!(
                            "{}\t{part}\t{kind}\t{:016x}\t{:016x}\t{}\t{mode}\t{scale}\t{tile}\t{file_scale}\t{side}\t{}\n",
                            b.name,
                            source.id,
                            source.stand_in_for.unwrap_or(0),
                            index.map_or(-1, i64::from),
                            stand_in.is_some_and(|s| s.inverted),
                        );
                    }
                }
            }
        }
        std::fs::write(format!("{dir}/stand_ins.tsv"), rows).unwrap();
    }
}
