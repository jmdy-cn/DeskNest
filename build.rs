use std::{env, fs, path::PathBuf};

// A pair of offset pages, tucked into a folded pocket. Sample in a 64-unit square.
fn mark(x: f32, y: f32) -> [u32; 4] {
    let round = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, k: f32| {
        (x - x.clamp(l + k, r - k)).hypot(y - y.clamp(t + k, b - k)) <= k
    };
    let tint = |start: [f32; 3], end: [f32; 3], a: f32| {
        let mut result = [255; 4];
        for c in 0..3 {
            result[c] = (start[c] + (end[c] - start[c]) * a.clamp(0., 1.)).round() as u32;
        }
        result
    };
    let pocket = round(x, y, 3., 15., 61., 59., 10.);
    // The flap seam runs down from both lips with a soft turn in the middle.
    let lip = 37. - 0.54 * ((x - 32.).powi(2) + 48.).sqrt() + 3.74;
    if pocket && y >= lip {
        if x > 32. && y < lip + (x - 32.) * 1.06 {
            return tint([107., 200., 255.], [43., 108., 231.], (y - 23.) / 29.);
        }
        return tint(
            [76., 165., 253.],
            [37., 75., 207.],
            (y - 23.) / 35. + (x - 24.) / 140.,
        );
    }
    let tilt = |a: f32| {
        (
            (x - 32.) * a.cos() + (y - 28.) * a.sin() + 32.,
            (y - 28.) * a.cos() - (x - 32.) * a.sin() + 28.,
        )
    };
    let (u, v) = tilt(0.15);
    if round(u, v, 15., 10., 53., 48., 5.) {
        return tint([254., 255., 255.], [176., 215., 251.], (v - 11.) / 28.);
    }
    let (u, v) = tilt(-0.20);
    if round(u, v, 11., 6., 46., 40., 5.) {
        return tint([123., 246., 214.], [18., 163., 172.], (v - 7.) / 18.);
    }
    if pocket {
        return [27, 65, 142, 255];
    }
    [0; 4]
}

fn pixels(n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * n * 4);
    let samples = if n < 64 { 8 } else { 4 };
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0; 4];
            for j in 0..samples {
                for i in 0..samples {
                    let coord = |x: usize, i: usize| {
                        ((samples * x + i) as f32 + 0.5) * 64. / (n * samples) as f32
                    };
                    let pixel = mark(coord(x, i), coord(y, j));
                    for (c, v) in pixel.iter().enumerate() {
                        sum[c] += *v
                    }
                }
            }
            for c in [2, 1, 0] {
                out.push((sum[c] * 255 / sum[3].max(1)) as u8)
            }
            out.push((sum[3] / (samples * samples) as u32) as u8);
        }
    }
    out
}
fn plane(n: usize, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for x in [
        40,
        n as u32,
        2 * n as u32,
        0x200001,
        0,
        (n * n * 4) as u32,
        0,
        0,
        0,
        0,
    ] {
        out.extend(x.to_le_bytes())
    }
    for row in pixels.chunks_exact(n * 4).rev() {
        out.extend(row)
    }
    let stride = n.div_ceil(32) * 4;
    for row in pixels.chunks_exact(n * 4).rev() {
        let mut mask = vec![0; stride];
        for i in 0..n {
            if row[i * 4 + 3] == 0 {
                mask[i / 8] |= 128 >> (i % 8)
            }
        }
        out.extend(mask)
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    let mut data = Vec::new();
    for n in sizes {
        let buf = pixels(n);
        if n == 128 {
            fs::write(dir.join("brand.bgra"), &buf).unwrap()
        }
        let bitmap = plane(n, &buf);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bitmap.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += bitmap.len() as u32;
        data.extend(bitmap)
    }
    ico.extend(data);
    fs::write(dir.join("desknest.ico"), ico).unwrap();
    let rc = dir.join("icon.rc");
    fs::write(&rc, "1 ICON \"desknest.ico\"\n").unwrap();
    embed_resource::compile(rc, embed_resource::ParamsIncludeDirs([dir]))
        .manifest_required()
        .unwrap();
}
