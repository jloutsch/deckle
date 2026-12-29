// SPDX-License-Identifier: GPL-3.0-or-later
//! Typeset the jacket as an image so the library thumbnail carries the same design.
use super::{DISPLAY, Design, PLATES, ROMAN};
use crate::cover::{Canvas, width_of};
use ab_glyph::FontRef;
use image::{Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use std::f32::consts::TAU;

fn rosette(c: &mut Canvas, x: f32, y: f32, size: f32) {
    let point = |i: usize| {
        let angle = TAU * i as f32 / 240.;
        let radius = size * (0.65 + 0.35 * (angle * 8.).cos());
        (x + angle.cos() * radius, y + angle.sin() * radius)
    };
    for i in 0..240 {
        c.line(point(i), point(i + 1), 3., 0);
    }
    c.line((x, y), (x, y), size * 0.32, 0);
}

fn frame(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, t: f32) {
    let p = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
    for pair in p.windows(2) {
        c.line(pair[0], pair[1], t, 0);
    }
}

fn text(c: &mut Canvas, font: &FontRef, s: &str, max: f32, y: f32) {
    let size = max * (970. / width_of(font, max, s)).min(1.);
    c.centered(font, size, y, s, 0);
}

pub(super) fn render(title: &str, author: &str, d: &Design) -> Result<Vec<u8>, String> {
    let display = FontRef::try_from_slice(DISPLAY).unwrap();
    let roman = FontRef::try_from_slice(ROMAN).unwrap();
    let mut c = Canvas::new(1200, 1800);
    for (inset, t) in [(34., 3.), (48., 7.), (62., 2.), (91., 3.)] {
        frame(
            &mut c,
            inset,
            inset,
            1200. - 2. * inset,
            1800. - 2. * inset,
            t,
        );
    }
    for x in [91., 1109.] {
        for y in [91., 1709.] {
            c.fill(x - 29., y - 29., x + 29., y + 29., 255);
            rosette(&mut c, x, y, 44.);
        }
        for y in [485., 1350.] {
            rosette(&mut c, x, y, 26.);
        }
    }
    for y in [143., 1645.] {
        rosette(&mut c, 600., y, 38.);
        for side in [-1., 1.] {
            for i in 0..7 {
                let x = 600. + side * (62. + i as f32 * 54.);
                c.line((x, y), (x + side * 54., y), 2., 0);
                for sign in [-1., 1.] {
                    c.line((x, y), (x + side * 24., y + sign * 15.), 4., 0);
                    c.line(
                        (x + side * 24., y + sign * 15.),
                        (x + side * 31., y + sign * 12.),
                        3.,
                        0,
                    );
                }
            }
        }
    }
    text(
        &mut c,
        &roman,
        "T H E    D I R E C T O R ’ S    C U T",
        44.,
        248.,
    );
    text(&mut c, &display, title, 285., 502.);
    for (inset, t) in [(0., 6.), (12., 2.)] {
        frame(
            &mut c,
            119. + inset,
            580. + inset,
            962. - 2. * inset,
            658. - 2. * inset,
            t,
        );
    }
    for x in [119., 1081.] {
        for y in [580., 1238.] {
            rosette(&mut c, x, y, 26.);
        }
    }
    text(&mut c, &roman, &author.to_uppercase(), 94., 1400.);
    rosette(&mut c, 600., 1468., 20.);
    text(&mut c, &roman, &d.imprint.to_uppercase(), 40., 1558.);
    let plate = image::load_from_memory(PLATES[d.plate as usize])
        .map_err(|e| e.to_string())?
        .thumbnail(920, 614)
        .to_luma8();
    let mut img = RgbImage::new(1200, 1800);
    let cloth = if d.green {
        [12., 42., 36.]
    } else {
        [67., 10., 23.]
    };
    let gold = [244., 210., 139.];
    for (x, y, p) in img.enumerate_pixels_mut() {
        let alpha = 1. - f32::from(c.img.get_pixel(x, y)[0]) / 255.;
        let grain = ((x * 17 + y * 43 + x * y * 7) % 13) as f32 - 6.;
        *p = Rgb(std::array::from_fn(|i| {
            (cloth[i] + grain + (gold[i] - cloth[i]) * alpha) as u8
        }));
    }
    for (x, y, p) in plate.enumerate_pixels() {
        let light = f32::from(p[0]) / 255.;
        img.put_pixel(
            x + (1200 - plate.width()) / 2,
            y + 909 - plate.height() / 2,
            Rgb([
                (15. + 238. * light) as u8,
                (12. + 214. * light) as u8,
                (14. + 165. * light) as u8,
            ]),
        );
    }
    let mut jpg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpg, 91)
        .encode_image(&img)
        .map_err(|e| e.to_string())?;
    Ok(jpg)
}
