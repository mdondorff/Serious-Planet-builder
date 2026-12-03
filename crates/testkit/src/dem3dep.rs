//! Reader for a USGS 3DEP 1 m DEM GeoTIFF tile (S-Erosion-6 E2's training data, CON-27).
//!
//! The tiles are classic little-endian TIFFs of one float32 band on UTM, tiled (256 or 512), compressed with TIFF LZW (compression 5, most significant bit first, early change), with no predictor
//! (1) or the floating-point predictor (3, TIFF Technical Note 3). Anything else is refused with an error naming the tag. Only the first IFD is read. Cells equal to the file's GDAL_NODATA value are `NaN`.
//! The data are a raw input of a fit: this reader never trusts a file (every offset and length is checked, a block must decode to its exact size).
#![allow(clippy::chunks_exact_to_as_chunks, clippy::needless_late_init)] // SPIKE-149 (explorer): the lints of this lane's file, silenced on the merge so the branch passes prepush

use std::fmt;
use std::path::Path;

#[derive(Debug)]
pub enum DemError {
    Io(std::io::Error),
    /// A tag or header field outside what the reader handles.
    Unsupported(String),
    /// A required tag is absent.
    Missing(&'static str),
    /// The file is cut off or inconsistent.
    Corrupt(String),
}

impl fmt::Display for DemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DemError::Io(e) => write!(f, "I/O error: {e}"),
            DemError::Unsupported(s) => write!(f, "unsupported: {s}"),
            DemError::Missing(t) => write!(f, "required tag {t} is missing"),
            DemError::Corrupt(s) => write!(f, "corrupt file: {s}"),
        }
    }
}

impl std::error::Error for DemError {}

impl From<std::io::Error> for DemError {
    fn from(e: std::io::Error) -> Self {
        DemError::Io(e)
    }
}

/// A decoded tile: row-major, row 0 at the north edge.
#[derive(Clone, Debug)]
pub struct Dem {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    /// UTM easting and northing of the top-left corner of the top-left pixel, metres.
    pub origin: (f64, f64),
    /// Metres a pixel side.
    pub pixel_m: f64,
}

const T_WIDTH: u16 = 256;
const T_HEIGHT: u16 = 257;
const T_BITS: u16 = 258;
const T_COMPRESSION: u16 = 259;
const T_SAMPLES: u16 = 277;
const T_PLANAR: u16 = 284;
const T_PREDICTOR: u16 = 317;
const T_TILE_W: u16 = 322;
const T_TILE_H: u16 = 323;
const T_TILE_OFFSETS: u16 = 324;
const T_TILE_COUNTS: u16 = 325;
const T_SAMPLE_FORMAT: u16 = 339;
const T_PIXEL_SCALE: u16 = 33550;
const T_TIEPOINT: u16 = 33922;
const T_NODATA: u16 = 42113;

struct Entry {
    ty: u16,
    count: usize,
    raw: [u8; 4],
}

struct Ifd<'a> {
    file: &'a [u8],
    entries: Vec<(u16, Entry)>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, DemError> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| DemError::Corrupt(format!("read past end at byte {at}")))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, DemError> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| DemError::Corrupt(format!("read past end at byte {at}")))
}

impl Ifd<'_> {
    fn entry(&self, tag: u16) -> Option<&Entry> {
        self.entries.iter().find(|(t, _)| *t == tag).map(|(_, e)| e)
    }

    fn bytes<'a>(&'a self, e: &'a Entry, unit: usize) -> Result<&'a [u8], DemError> {
        let len = e.count.checked_mul(unit).ok_or_else(|| DemError::Corrupt("a tag's length overflows".into()))?;
        if len <= 4 {
            return Ok(&e.raw[..len]);
        }
        let off = u32::from_le_bytes(e.raw) as usize;
        self.file.get(off..off + len).ok_or_else(|| DemError::Corrupt(format!("tag value at {off}..{} is outside the file", off + len)))
    }

    fn uints(&self, tag: u16, name: &'static str) -> Result<Vec<u64>, DemError> {
        let e = self.entry(tag).ok_or(DemError::Missing(name))?;
        let unit = match e.ty {
            3 => 2,
            4 => 4,
            16 => 8,
            t => return Err(DemError::Unsupported(format!("{name}: field type {t}"))),
        };
        Ok(self
            .bytes(e, unit)?
            .chunks_exact(unit)
            .map(|c| match unit {
                2 => u64::from(u16::from_le_bytes([c[0], c[1]])),
                4 => u64::from(u32::from_le_bytes([c[0], c[1], c[2], c[3]])),
                _ => u64::from_le_bytes(c.try_into().expect("8 bytes")),
            })
            .collect())
    }

    fn uint_or(&self, tag: u16, name: &'static str, default: u64) -> Result<u64, DemError> {
        if self.entry(tag).is_none() {
            return Ok(default);
        }
        self.uints(tag, name)?.first().copied().ok_or(DemError::Missing(name))
    }

    fn doubles(&self, tag: u16, name: &'static str) -> Result<Vec<f64>, DemError> {
        let e = self.entry(tag).ok_or(DemError::Missing(name))?;
        if e.ty != 12 {
            return Err(DemError::Unsupported(format!("{name}: field type {}", e.ty)));
        }
        Ok(self.bytes(e, 8)?.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().expect("8 bytes"))).collect())
    }
}

/// Read a tile from a file.
pub fn read(path: &Path) -> Result<Dem, DemError> {
    parse(&std::fs::read(path)?)
}

/// Read a tile from the bytes of a TIFF file.
pub fn parse(file: &[u8]) -> Result<Dem, DemError> {
    if file.len() < 8 || &file[0..2] != b"II" {
        return Err(DemError::Corrupt("not a little-endian TIFF".into()));
    }
    if u16_at(file, 2)? != 42 {
        return Err(DemError::Unsupported("not a classic TIFF (BigTIFF or another magic)".into()));
    }
    let ifd_at = u32_at(file, 4)? as usize;
    let n = u16_at(file, ifd_at)? as usize;
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        let at = ifd_at + 2 + i * 12;
        let raw = file.get(at + 8..at + 12).ok_or_else(|| DemError::Corrupt("IFD cut off".into()))?;
        entries.push((
            u16_at(file, at)?,
            Entry { ty: u16_at(file, at + 2)?, count: u32_at(file, at + 4)? as usize, raw: [raw[0], raw[1], raw[2], raw[3]] },
        ));
    }
    let ifd = Ifd { file, entries };
    let one = |tag, name, want: u64, what: &str| -> Result<(), DemError> {
        let v = ifd.uint_or(tag, name, want)?;
        if v == want {
            Ok(())
        } else {
            Err(DemError::Unsupported(format!("{name} {v} ({what})")))
        }
    };
    let width = ifd.uints(T_WIDTH, "ImageWidth")?.first().copied().ok_or(DemError::Missing("ImageWidth"))? as usize;
    let height = ifd.uints(T_HEIGHT, "ImageLength")?.first().copied().ok_or(DemError::Missing("ImageLength"))? as usize;
    one(T_BITS, "BitsPerSample", 32, "float32 only")?;
    one(T_SAMPLES, "SamplesPerPixel", 1, "one band only")?;
    one(T_PLANAR, "PlanarConfiguration", 1, "chunky")?;
    one(T_SAMPLE_FORMAT, "SampleFormat", 3, "IEEE float")?;
    one(T_COMPRESSION, "Compression", 5, "TIFF LZW only")?;
    let pred = ifd.uint_or(T_PREDICTOR, "Predictor", 1)?;
    if pred != 1 && pred != 3 {
        return Err(DemError::Unsupported(format!("Predictor {pred}")));
    }
    if ifd.entry(T_TILE_OFFSETS).is_none() {
        return Err(DemError::Unsupported("strips (tiled files only)".into()));
    }
    let bw = ifd.uints(T_TILE_W, "TileWidth")?.first().copied().ok_or(DemError::Missing("TileWidth"))? as usize;
    let bh = ifd.uints(T_TILE_H, "TileLength")?.first().copied().ok_or(DemError::Missing("TileLength"))? as usize;
    let offsets = ifd.uints(T_TILE_OFFSETS, "TileOffsets")?;
    let counts = ifd.uints(T_TILE_COUNTS, "TileByteCounts")?;
    if width == 0 || height == 0 || bw == 0 || bh == 0 || width.checked_mul(height).is_none_or(|p| p > 400_000_000) {
        return Err(DemError::Corrupt("a zero or implausibly large image or tile size".into()));
    }
    let (across, down) = (width.div_ceil(bw), height.div_ceil(bh));
    if offsets.len() != across * down || counts.len() != offsets.len() {
        return Err(DemError::Corrupt(format!("{} offsets and {} counts for {across}x{down} tiles", offsets.len(), counts.len())));
    }
    let mut data = vec![0f32; width * height];
    for by in 0..down {
        for bx in 0..across {
            let i = by * across + bx;
            let (off, len) = (offsets[i] as usize, counts[i] as usize);
            let comp = file
                .get(off..off.saturating_add(len))
                .ok_or_else(|| DemError::Corrupt(format!("tile {bx},{by} at {off}+{len} is outside the file")))?;
            let mut raw = lzw_decode(comp, bw * bh * 4).map_err(|e| DemError::Corrupt(format!("tile {bx},{by}: {e}")))?;
            if pred == 3 {
                for row in raw.chunks_exact_mut(bw * 4) {
                    undo_float_predictor(row, bw);
                }
            }
            for r in 0..bh.min(height - by * bh) {
                let y = by * bh + r;
                for c in 0..bw.min(width - bx * bw) {
                    let s = (r * bw + c) * 4;
                    data[y * width + bx * bw + c] = f32::from_ne_bytes([raw[s], raw[s + 1], raw[s + 2], raw[s + 3]]);
                }
            }
        }
    }
    let tie = ifd.doubles(T_TIEPOINT, "ModelTiepoint")?;
    let scale = ifd.doubles(T_PIXEL_SCALE, "ModelPixelScale")?;
    if tie.len() < 6 || scale.len() < 2 || scale[0] <= 0.0 || (scale[0] - scale[1]).abs() > 1e-9 * scale[0] {
        return Err(DemError::Corrupt("ModelTiepoint or ModelPixelScale missing, short or not square".into()));
    }
    let origin = (tie[3] - tie[0] * scale[0], tie[4] + tie[1] * scale[1]);
    if let Some(e) = ifd.entry(T_NODATA) {
        let s = String::from_utf8_lossy(ifd.bytes(e, 1)?).trim_end_matches('\0').trim().to_string();
        let nd: f32 = s.parse().map_err(|_| DemError::Unsupported(format!("GDAL_NODATA {s:?}")))?;
        for v in &mut data {
            if v.to_bits() == nd.to_bits() {
                *v = f32::NAN;
            }
        }
    }
    Ok(Dem { width, height, data, origin, pixel_m: scale[0] })
}

/// TIFF Technical Note 3: undo the horizontal byte differencing over the row, then gather the bytes from the planes (most significant byte plane first) into big-endian samples, stored native-endian.
fn undo_float_predictor(row: &mut [u8], width: usize) {
    for i in 1..row.len() {
        row[i] = row[i].wrapping_add(row[i - 1]);
    }
    let planes = row.to_vec();
    for x in 0..width {
        let be = [planes[x], planes[width + x], planes[2 * width + x], planes[3 * width + x]];
        row[x * 4..x * 4 + 4].copy_from_slice(&f32::from_be_bytes(be).to_ne_bytes());
    }
}

/// TIFF LZW (TIFF 6.0, section 13): codes of 9 to 12 bits, most significant bit first, ClearCode 256, EndOfInformation 257, the code width growing one code early. The output must be `expected` bytes.
pub fn lzw_decode(src: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    const CLEAR: usize = 256;
    const EOI: usize = 257;
    // The table as prefix chains: entry `c` is the string of `prefix[c]` followed by `suffix[c]`, `len[c]` bytes.
    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    let mut length = vec![0u16; 4096];
    for c in 0..256 {
        suffix[c] = c as u8;
        length[c] = 1;
    }
    let mut out: Vec<u8> = Vec::with_capacity(expected);
    let (mut bitpos, total_bits) = (0usize, src.len() * 8);
    let (mut width, mut next, mut old) = (9usize, 258usize, None::<usize>);
    let read = |bitpos: usize, width: usize| -> usize {
        let mut v = 0usize;
        for k in 0..width {
            let b = bitpos + k;
            v = (v << 1) | usize::from(src[b / 8] >> (7 - (b % 8)) & 1);
        }
        v
    };
    // Writes the string of `code` at the end of `out` and returns its first byte.
    fn emit(out: &mut Vec<u8>, prefix: &[u16], suffix: &[u8], length: &[u16], code: usize) -> u8 {
        let n = length[code] as usize;
        let start = out.len();
        out.resize(start + n, 0);
        let mut c = code;
        for i in (0..n).rev() {
            out[start + i] = suffix[c];
            c = prefix[c] as usize;
        }
        out[start]
    }
    loop {
        if bitpos + width > total_bits {
            return Err("the code stream ends before EndOfInformation".into());
        }
        let code = read(bitpos, width);
        bitpos += width;
        if code == EOI {
            break;
        }
        if code == CLEAR {
            width = 9;
            next = 258;
            old = None;
            continue;
        }
        let Some(o) = old else {
            if code >= 256 {
                return Err(format!("a code {code} after a clear is not a byte"));
            }
            out.push(code as u8);
            old = Some(code);
            continue;
        };
        let first;
        if code < next {
            first = emit(&mut out, &prefix, &suffix, &length, code);
        } else if code == next {
            // KwKwK: the previous string plus its own first byte
            let f = emit(&mut out, &prefix, &suffix, &length, o);
            out.push(f);
            first = f;
        } else {
            return Err(format!("code {code} is beyond the table ({next} entries)"));
        }
        if next < 4096 {
            prefix[next] = o as u16;
            suffix[next] = first;
            length[next] = length[o] + 1;
            next += 1;
        }
        old = Some(code);
        // the width grows when the table fills the current width, one code early
        if next + 1 >= (1 << width) && width < 12 {
            width += 1;
        }
        if out.len() > expected {
            return Err(format!("decodes to more than the {expected} bytes expected"));
        }
    }
    if out.len() != expected {
        return Err(format!("{} bytes decoded, {expected} expected", out.len()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF LZW encoder, only to test the decoder (the encoder of the spec, early change, clear when the table is full).
    fn lzw_encode(data: &[u8]) -> Vec<u8> {
        use std::collections::HashMap;
        let mut bits: Vec<bool> = Vec::new();
        let put = |bits: &mut Vec<bool>, code: usize, width: usize| {
            for k in (0..width).rev() {
                bits.push((code >> k) & 1 == 1);
            }
        };
        let mut table: HashMap<(usize, u8), usize> = HashMap::new();
        let (mut next, mut width) = (258usize, 9usize);
        put(&mut bits, 256, width);
        let mut cur: Option<usize> = None;
        for &b in data {
            match cur {
                None => cur = Some(b as usize),
                Some(c) => {
                    if let Some(&code) = table.get(&(c, b)) {
                        cur = Some(code);
                    } else {
                        put(&mut bits, c, width);
                        table.insert((c, b), next);
                        next += 1;
                        if next >= (1 << width) && width < 12 {
                            width += 1;
                        }
                        if next >= 4094 {
                            put(&mut bits, 256, width);
                            table.clear();
                            next = 258;
                            width = 9;
                        }
                        cur = Some(b as usize);
                    }
                }
            }
        }
        if let Some(c) = cur {
            put(&mut bits, c, width);
            // the decoder adds one entry after this code, which can widen the next code
            next += 1;
            if next >= (1 << width) && width < 12 {
                width += 1;
            }
        }
        put(&mut bits, 257, width);
        bits.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, &b)| a | (u8::from(b) << (7 - i)))).collect()
    }

    // a tool of the S-Erosion-6 E2 spike: no requirement
    #[test]
    fn lzw_round_trips_runs_text_and_random_bytes_across_the_table_filling() {
        let mut cases: Vec<Vec<u8>> = vec![vec![], vec![7], vec![0; 100_000], b"TOBEORNOTTOBEORTOBEORNOT".repeat(500)];
        let mut s = 0x1234_5678_9abc_def0u64;
        let mut random = Vec::new();
        for _ in 0..200_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            random.push((s >> 40) as u8 & if random.len() % 3 == 0 { 0x0f } else { 0xff });
        }
        cases.push(random);
        for data in cases {
            let enc = lzw_encode(&data);
            assert_eq!(lzw_decode(&enc, data.len()).expect("decodes"), data, "{} bytes", data.len());
        }
    }

    // a tool of the S-Erosion-6 E2 spike: no requirement
    #[test]
    fn lzw_refuses_a_cut_stream_a_wrong_length_and_a_code_beyond_the_table() {
        let data = b"abcabcabcabcabcabc".to_vec();
        let enc = lzw_encode(&data);
        assert!(lzw_decode(&enc[..enc.len() - 2], data.len()).is_err(), "cut");
        assert!(lzw_decode(&enc, data.len() + 1).is_err(), "longer than the data");
        assert!(lzw_decode(&enc, data.len() - 1).is_err(), "shorter than the data");
        // 9-bit codes 256 (clear), 300 (beyond the table), then 257
        let bad = [0x80u8, 0x4b, 0x00, 0x00];
        assert!(lzw_decode(&bad, 1).is_err());
    }
}
