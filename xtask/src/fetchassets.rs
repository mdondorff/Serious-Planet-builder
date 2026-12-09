//! `cargo xtask fetch-assets` (BUILD-XXX, ADR 0139): fetch the asset sets pinned in `docs/tools/library/pins.txt` into the local library
//! `SeriousPlanetData/library/assets/<source>/<set>/`, every file of the set's archive and a manifest of each file's URL, sha256 and size, the
//! licence and the fetch date. An archive whose hash differs from its pin stops the fetch. std only (xtask's rule): the sha256, the CRC-32, the
//! inflate and the zip reader are this module's own, each with known-answer tests.
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::Res;

/// The pins file, relative to the repository root.
pub const PINS: &str = "docs/tools/library/pins.txt";

/// One pinned set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub source: String,
    pub set: String,
    pub url: String,
    pub sha256: String,
    pub licence: String,
}

/// Where the archives come from.
pub enum Source {
    /// A local mirror: the file in this folder named by the URL's `file=` parameter, else its last path segment.
    Mirror(PathBuf),
    /// The URL, through the system's `curl`.
    Curl,
}

/// What the command did (or, in a dry run, would do) with a set.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Present,
    Fetched { files: usize },
    WouldFetch,
}

pub fn run(root: &Path, args: &[String]) -> Res {
    let (mut from, mut dest, mut pins_path, mut sets, mut dry) =
        (None::<PathBuf>, None::<PathBuf>, root.join(PINS), Vec::<String>::new(), false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => from = Some(PathBuf::from(it.next().ok_or("--from needs a folder")?)),
            "--dest" => dest = Some(PathBuf::from(it.next().ok_or("--dest needs a folder")?)),
            "--set" => sets.push(it.next().ok_or("--set needs a set name")?.clone()),
            "--pins" => pins_path = PathBuf::from(it.next().ok_or("--pins needs a file")?),
            "--dry-run" => dry = true,
            other => {
                return Err(format!(
                    "fetch-assets: unknown argument {other:?} (--from DIR, --dest DIR, --pins FILE, --set NAME, --dry-run)"
                ))
            }
        }
    }
    let pins_text = std::fs::read_to_string(&pins_path).map_err(|e| format!("fetch-assets: {}: {e}", pins_path.display()))?;
    let pins = parse_pins(&pins_text)?;
    let library = match dest {
        Some(d) => d,
        None => root
            .ancestors()
            .map(|a| a.join("SeriousPlanetData"))
            .find(|d| d.is_dir())
            .map(|d| d.join("library"))
            .ok_or("fetch-assets: no data root SeriousPlanetData above the repository (ADR 0121) and no --dest")?,
    };
    let source = match from {
        Some(d) => Source::Mirror(d),
        None => Source::Curl,
    };
    let outcomes = fetch(&pins, &library, &source, &sets, dry)?;
    for (pin, outcome) in outcomes {
        println!(
            "fetch-assets: {}/{}: {}",
            pin.source,
            pin.set,
            match outcome {
                Outcome::Present => "present (every file matches its manifest)".to_string(),
                Outcome::Fetched { files } => format!("fetched, {files} files"),
                Outcome::WouldFetch => "would fetch (dry run)".to_string(),
            }
        );
    }
    println!("fetch-assets: library {}", library.display());
    Ok(())
}

/// Parse the pins file: `source set url sha256 licence...`, `#` comments and blank lines ignored.
pub fn parse_pins(text: &str) -> Res<Vec<Pin>> {
    let mut pins: Vec<Pin> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            return Err(format!("{PINS} line {}: `source set url sha256 licence` expected, got {line:?}", n + 1));
        }
        let sha = f[3];
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(format!("{PINS} line {}: the sha256 {sha:?} is not 64 lowercase hex digits", n + 1));
        }
        let ok_name = |s: &str| {
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.') && s != "." && s != ".."
        };
        if !ok_name(f[0]) || !ok_name(f[1]) {
            return Err(format!("{PINS} line {}: the source {:?} or set {:?} is not a plain name", n + 1, f[0], f[1]));
        }
        if pins.iter().any(|p| p.source == f[0] && p.set == f[1]) {
            return Err(format!("{PINS} line {}: the set {}/{} is pinned twice", n + 1, f[0], f[1]));
        }
        pins.push(Pin { source: f[0].into(), set: f[1].into(), url: f[2].into(), sha256: sha.into(), licence: f[4..].join(" ") });
    }
    Ok(pins)
}

/// The archive's file name in a mirror: the URL's `file=` parameter, else its last path segment.
pub fn archive_name(url: &str) -> Res<String> {
    let name = match url.split_once("file=") {
        Some((_, rest)) => rest.split('&').next().unwrap_or(""),
        None => url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or(""),
    };
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == ".." {
        return Err(format!("the URL {url:?} names no archive file"));
    }
    Ok(name.to_string())
}

/// Fetch the pinned sets (all, or those named in `select`) into `library/assets/<source>/<set>/`.
pub fn fetch(pins: &[Pin], library: &Path, source: &Source, select: &[String], dry: bool) -> Res<Vec<(Pin, Outcome)>> {
    for s in select {
        if !pins.iter().any(|p| &p.set == s) {
            return Err(format!("fetch-assets: --set {s}: not pinned in {PINS}"));
        }
    }
    let mut out = Vec::new();
    for pin in pins.iter().filter(|p| select.is_empty() || select.contains(&p.set)) {
        let set_dir = library.join("assets").join(&pin.source).join(&pin.set);
        if set_dir.exists() {
            verify_present(&set_dir).map_err(|e| {
                format!("fetch-assets: {}/{}: {e} (the command never overwrites a set; remove it to fetch again)", pin.source, pin.set)
            })?;
            out.push((pin.clone(), Outcome::Present));
            continue;
        }
        if dry {
            out.push((pin.clone(), Outcome::WouldFetch));
            continue;
        }
        let name = archive_name(&pin.url)?;
        let partial = library.join(".partial");
        std::fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
        let download = partial.join(&name);
        let got = get_archive(pin, &name, &download, source);
        let _ = std::fs::remove_file(&download);
        let bytes = got?;
        let sha = sha256_hex(&bytes);
        if sha != pin.sha256 {
            return Err(format!(
                "fetch-assets: {}/{}: the archive's sha256 is {sha}, the pin is {}; nothing of the set is written and no further set is fetched (re-pinning is the owner's, ADR 0139)",
                pin.source, pin.set, pin.sha256
            ));
        }
        let members = unzip(&bytes).map_err(|e| format!("fetch-assets: {}/{}: {e}; nothing of the set is written", pin.source, pin.set))?;
        let files = write_set(pin, &set_dir, &members, &today_utc())?;
        out.push((pin.clone(), Outcome::Fetched { files }));
    }
    Ok(out)
}

fn get_archive(pin: &Pin, name: &str, download: &Path, source: &Source) -> Res<Vec<u8>> {
    match source {
        Source::Mirror(dir) => {
            let p = dir.join(name);
            std::fs::copy(&p, download)
                .map_err(|e| format!("fetch-assets: {}/{}: the mirror's {}: {e}", pin.source, pin.set, p.display()))?;
        }
        Source::Curl => {
            let status = Command::new("curl")
                .args(["--fail", "--location", "--silent", "--show-error", "--output"])
                .arg(download)
                .arg(&pin.url)
                .status()
                .map_err(|e| format!("fetch-assets: curl could not start: {e}"))?;
            if !status.success() {
                return Err(format!("fetch-assets: {}/{}: curl failed ({status}) on {}", pin.source, pin.set, pin.url));
            }
        }
    }
    std::fs::read(download).map_err(|e| format!("{}: {e}", download.display()))
}

/// Write the members and the manifest into `<set>.partial/`, then rename it to `<set>/`.
fn write_set(pin: &Pin, set_dir: &Path, members: &[(String, Vec<u8>)], date: &str) -> Res<usize> {
    let parent = set_dir.parent().ok_or("a set folder has a parent")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let tmp = parent.join(format!("{}.partial", pin.set));
    if tmp.exists() {
        // only this command writes `<set>.partial`: a leftover of an interrupted run
        std::fs::remove_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    let mut manifest = format!(
        "source {}\nset {}\nurl {}\narchive_sha256 {}\nlicence {}\nfetched {date}\n",
        pin.source, pin.set, pin.url, pin.sha256, pin.licence
    );
    let mut files = 0;
    for (name, data) in members {
        if name.ends_with('/') {
            continue;
        }
        let path = tmp.join(name);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
        manifest.push_str(&format!("file {} {} {}\n", sha256_hex(data), data.len(), name));
        files += 1;
    }
    std::fs::write(tmp.join("manifest.txt"), manifest).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, set_dir).map_err(|e| format!("{} -> {}: {e}", tmp.display(), set_dir.display()))?;
    Ok(files)
}

/// A present set: its manifest exists and every file it names matches its size and sha256.
pub fn verify_present(set_dir: &Path) -> Res {
    let text = std::fs::read_to_string(set_dir.join("manifest.txt")).map_err(|_| "the set folder has no manifest.txt".to_string())?;
    let mut n = 0;
    for line in text.lines().filter(|l| l.starts_with("file ")) {
        let mut f = line.splitn(4, ' ');
        let (_, sha, size, name) = (f.next(), f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
        let data = std::fs::read(set_dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if data.len().to_string() != size || sha256_hex(&data) != sha {
            return Err(format!("{name} differs from its manifest (size {} against {size})", data.len()));
        }
        n += 1;
    }
    if n == 0 {
        return Err("the manifest names no file".into());
    }
    Ok(())
}

/// Today's date in UTC, `YYYY-MM-DD` (the civil-from-days algorithm on the system clock).
pub fn today_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    civil_date((secs / 86_400) as i64)
}

pub fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------- sha256 (FIPS 180-4)

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
    0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
    0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
    0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
    0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
    0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut w = [0u32; 64];
    for chunk in msg.as_chunks::<64>().0 {
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- CRC-32 (IEEE 802.3, reflected 0xEDB88320)

pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

// ---------------------------------------------------------------- inflate (RFC 1951), after zlib's puff.c

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u32,
}

impl Bits<'_> {
    fn bits(&mut self, need: u32) -> Res<u32> {
        let mut val = self.buf;
        while self.cnt < need {
            let b = *self.data.get(self.pos).ok_or("the deflate stream ends early")?;
            self.pos += 1;
            val |= u32::from(b) << self.cnt;
            self.cnt += 8;
        }
        self.buf = if need >= 32 { 0 } else { val >> need };
        self.cnt -= need;
        Ok(if need >= 32 { val } else { val & ((1u32 << need) - 1) })
    }
}

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    /// The canonical code of `lengths`; an over-subscribed set is an error, an incomplete one is allowed (RFC 1951 permits one for a single distance code).
    fn new(lengths: &[u8]) -> Res<(Huffman, i32)> {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        let mut left: i32 = 1;
        for &c in count.iter().skip(1) {
            left <<= 1;
            left -= i32::from(c);
            if left < 0 {
                return Err("an over-subscribed Huffman code".into());
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + count[len];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok((Huffman { count, symbol }, left))
    }

    fn decode(&self, s: &mut Bits) -> Res<u16> {
        let (mut code, mut first, mut index): (i32, i32, i32) = (0, 0, 0);
        for len in 1..16 {
            code |= s.bits(1)? as i32;
            let count = i32::from(self.count[len]);
            if code - count < first {
                return self
                    .symbol
                    .get((index + (code - first)) as usize)
                    .copied()
                    .ok_or_else(|| "a Huffman code out of range".to_string());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("a Huffman code longer than 15 bits".into())
    }
}

const LBASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn codes(s: &mut Bits, out: &mut Vec<u8>, lencode: &Huffman, distcode: &Huffman, limit: usize) -> Res {
    loop {
        let sym = lencode.decode(s)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let i = (sym - 257) as usize;
            if i >= 29 {
                return Err("an invalid length symbol".into());
            }
            let len = LBASE[i] as usize + s.bits(u32::from(LEXT[i]))? as usize;
            let d = distcode.decode(s)? as usize;
            if d >= 30 {
                return Err("an invalid distance symbol".into());
            }
            let dist = DBASE[d] as usize + s.bits(u32::from(DEXT[d]))? as usize;
            if dist > out.len() {
                return Err("a distance before the start of the output".into());
            }
            for _ in 0..len {
                out.push(out[out.len() - dist]);
            }
        }
        if out.len() > limit {
            return Err(format!("the stream inflates to more than {limit} bytes"));
        }
    }
}

/// Inflate a raw deflate stream (no zlib or gzip header), at most `limit` bytes of output.
pub fn inflate(data: &[u8], limit: usize) -> Res<Vec<u8>> {
    let mut s = Bits { data, pos: 0, buf: 0, cnt: 0 };
    let mut out = Vec::new();
    loop {
        let last = s.bits(1)?;
        match s.bits(2)? {
            0 => {
                s.buf = 0;
                s.cnt = 0;
                let b = |i: usize| s.data.get(i).copied().ok_or_else(|| "a stored block ends early".to_string());
                let len = usize::from(b(s.pos)?) | usize::from(b(s.pos + 1)?) << 8;
                let nlen = usize::from(b(s.pos + 2)?) | usize::from(b(s.pos + 3)?) << 8;
                if len != (!nlen & 0xFFFF) {
                    return Err("a stored block's length does not match its complement".into());
                }
                let start = s.pos + 4;
                let block = s.data.get(start..start + len).ok_or("a stored block ends early")?;
                out.extend_from_slice(block);
                s.pos = start + len;
                if out.len() > limit {
                    return Err(format!("the stream inflates to more than {limit} bytes"));
                }
            }
            1 => {
                let mut lengths = [0u8; 288];
                for (i, l) in lengths.iter_mut().enumerate() {
                    *l = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let (lencode, _) = Huffman::new(&lengths)?;
                let (distcode, _) = Huffman::new(&[5u8; 30])?;
                codes(&mut s, &mut out, &lencode, &distcode, limit)?;
            }
            2 => {
                let nlen = s.bits(5)? as usize + 257;
                let ndist = s.bits(5)? as usize + 1;
                let ncode = s.bits(4)? as usize + 4;
                if nlen > 286 || ndist > 30 {
                    return Err("a dynamic block with too many codes".into());
                }
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for &o in ORDER.iter().take(ncode) {
                    cl[o] = s.bits(3)? as u8;
                }
                let (clcode, left) = Huffman::new(&cl)?;
                if left != 0 {
                    return Err("an incomplete code-length code".into());
                }
                let mut lengths = vec![0u8; nlen + ndist];
                let mut i = 0;
                while i < nlen + ndist {
                    let sym = clcode.decode(&mut s)?;
                    if sym < 16 {
                        lengths[i] = sym as u8;
                        i += 1;
                    } else {
                        let (val, rep) = match sym {
                            16 => {
                                if i == 0 {
                                    return Err("a repeat with no length before it".into());
                                }
                                (lengths[i - 1], 3 + s.bits(2)? as usize)
                            }
                            17 => (0, 3 + s.bits(3)? as usize),
                            _ => (0, 11 + s.bits(7)? as usize),
                        };
                        if i + rep > nlen + ndist {
                            return Err("a repeat past the end of the lengths".into());
                        }
                        for l in lengths.iter_mut().skip(i).take(rep) {
                            *l = val;
                        }
                        i += rep;
                    }
                }
                if lengths[256] == 0 {
                    return Err("a dynamic block with no end-of-block code".into());
                }
                let (lencode, left) = Huffman::new(&lengths[..nlen])?;
                if left > 0 && nlen - lengths[..nlen].iter().filter(|&&l| l == 0).count() != 1 {
                    return Err("an incomplete literal/length code".into());
                }
                let (distcode, left) = Huffman::new(&lengths[nlen..])?;
                if left > 0 && ndist - lengths[nlen..].iter().filter(|&&l| l == 0).count() != 1 {
                    return Err("an incomplete distance code".into());
                }
                codes(&mut s, &mut out, &lencode, &distcode, limit)?;
            }
            _ => return Err("a block of the reserved type 3".into()),
        }
        if last == 1 {
            return Ok(out);
        }
    }
}

// ---------------------------------------------------------------- zip (PKWARE APPNOTE: stored and deflated members, no ZIP64, no encryption)

fn u16_at(d: &[u8], i: usize) -> Res<u16> {
    d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(|| "the archive ends early".to_string())
}
fn u32_at(d: &[u8], i: usize) -> Res<u32> {
    d.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "the archive ends early".to_string())
}

/// A member path that stays inside the set's folder: relative, `/`-separated, no `..`, no drive, no backslash.
pub fn safe_member_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('\0')
        && name.split('/').all(|c| c != ".." && c != ".")
        && name != "manifest.txt"
}

/// Every member of a zip archive in the central directory's order, checked against its CRC-32 and size; a directory member ends in `/` and is empty.
pub fn unzip(d: &[u8]) -> Res<Vec<(String, Vec<u8>)>> {
    let eocd = (0..=d.len().saturating_sub(22))
        .rev()
        .take(65_536 + 22)
        .find(|&i| d[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or("no end of central directory: not a zip archive")?;
    let entries = u16_at(d, eocd + 10)? as usize;
    let cd_size = u32_at(d, eocd + 12)?;
    let cd_off = u32_at(d, eocd + 16)?;
    if entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF {
        return Err("a ZIP64 archive (not supported)".into());
    }
    let mut p = cd_off as usize;
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..entries {
        if u32_at(d, p)? != 0x0201_4b50 {
            return Err(format!("a broken central directory at byte {p}"));
        }
        let flags = u16_at(d, p + 8)?;
        let method = u16_at(d, p + 10)?;
        let crc = u32_at(d, p + 16)?;
        let csize = u32_at(d, p + 20)? as usize;
        let usize_ = u32_at(d, p + 24)? as usize;
        let (nlen, elen, clen) = (u16_at(d, p + 28)? as usize, u16_at(d, p + 30)? as usize, u16_at(d, p + 32)? as usize);
        let local = u32_at(d, p + 42)? as usize;
        let name = String::from_utf8(d.get(p + 46..p + 46 + nlen).ok_or("the archive ends early")?.to_vec())
            .map_err(|_| "a member name that is not UTF-8".to_string())?;
        p += 46 + nlen + elen + clen;
        if !safe_member_name(&name) {
            return Err(format!("the member {name:?} would leave the set's folder or replace its manifest"));
        }
        if flags & 1 != 0 {
            return Err(format!("the member {name:?} is encrypted"));
        }
        if csize == 0xFFFF_FFFF || usize_ == 0xFFFF_FFFF || local == 0xFFFF_FFFF {
            return Err(format!("the member {name:?} is ZIP64 (not supported)"));
        }
        let key = name.to_lowercase();
        if seen.contains(&key) {
            return Err(format!("two members named {name:?}"));
        }
        seen.push(key);
        if u32_at(d, local)? != 0x0403_4b50 {
            return Err(format!("the member {name:?} has no local header"));
        }
        let start = local + 30 + u16_at(d, local + 26)? as usize + u16_at(d, local + 28)? as usize;
        let raw = d.get(start..start + csize).ok_or_else(|| format!("the member {name:?} ends past the archive"))?;
        let data = match method {
            0 => raw.to_vec(),
            8 => inflate(raw, usize_.max(1) * 2 + 1024).map_err(|e| format!("the member {name:?}: {e}"))?,
            m => return Err(format!("the member {name:?} uses method {m} (only stored and deflated are supported)")),
        };
        if data.len() != usize_ {
            return Err(format!("the member {name:?} inflates to {} bytes, the directory says {usize_}", data.len()));
        }
        if crc32(&data) != crc {
            return Err(format!("the member {name:?} fails its CRC-32"));
        }
        out.push((name, data));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    // spec: BUILD-XXX (the codecs: FIPS 180-4 vectors)
    #[test]
    fn sha256_gives_the_fips_answers() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(sha256_hex(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    // spec: BUILD-XXX (the codecs)
    #[test]
    fn crc32_gives_the_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    // Raw deflate streams of zlib 1.2 (Python's `zlib.compressobj(level, DEFLATED, -15)`): a stored block (level 0), a fixed-Huffman block
    // (Z_FIXED) and a dynamic-Huffman block (level 9 over 2,463 bytes of words), with the inputs' CRC-32 and sha256.
    const STORED: &str = "011a00e5ff68656c6c6f2073746f726564206465666c61746520626c6f636b";
    const FIXED: &str = "4b4c4a4e44450a19a93939f9c82400";
    const DYNAMIC: &str = "85965d6ec3400884df7b0a5fcd4aadc8aa13ab767fd4db570136fbcd42d5173bbb0bec300c38b7fd98d7fb329d976359a68f79fb3ca763bfbc4dd7633ecfe96bdeb6e52716b7b0bdacc7fbe7e2666170def76ffa79207ffa8e5948505c161161c93be277bce0d66f6d302c8b735fb730f30dc922c29891b8c971b37adcd0f22e2829603aa8f5f5ba68a22d8a1f35475bb423c364fe9148e7ac40adbebeb27361b3a0dc83dfa4f2eefe57fd23627319df928c2c88c1b071db6b08c4c861e0ec61397065b0255537e8ca703a3b9314257164069a2e7a80bcaf0883d95e3b8606862e59610bc2759a2c897cf3c0f85017513ba559c8313f49e2d864e8cc281292ace6022a2c29fe3b50f20ca0688d9cc14d3b808a0b41a4a7456181140e842aa03b1d4335b2158502f5977ecf1522eb4b2c386620ebbeaec783c9e0d970e0814195cab1cdd320a71e3828b1af422dfa98f54226a45f3b8da6146bd170ded7bd9574cc70ab1ec72cab7c2a3a9b32260977e8768c767e780aee794ee95b98f22322c602a55a50a60513a04b58e48592b4e02ae5cbc64cadd439c97ccad8e2589132290bba4274c6aae2b377528db21cb30c8b36497f80d2e451ade18363315f7e01";

    // spec: BUILD-XXX (the codecs: stored, fixed and dynamic blocks of a reference compressor)
    #[test]
    fn inflate_reads_the_three_block_types_of_a_reference_compressor() {
        assert_eq!(inflate(&hex(STORED), 1 << 20).unwrap(), b"hello stored deflate block");
        assert_eq!(inflate(&hex(FIXED), 1 << 20).unwrap(), b"abcabcabcabcabcabc hello hello hello");
        let dynamic = hex(DYNAMIC);
        assert_eq!((dynamic[0] >> 1) & 3, 2, "the fixture's first block is dynamic");
        let out = inflate(&dynamic, 1 << 20).unwrap();
        assert_eq!(out.len(), 2463);
        assert_eq!(crc32(&out), 0xD87C_2F97);
        assert_eq!(sha256_hex(&out), "fe8063382863185fe336c40c30d83d0c99a84598310b3bc9dc2d46516e7e100c");
    }

    // spec: BUILD-XXX (a truncated or corrupt stream is an error, never a panic)
    #[test]
    fn inflate_refuses_truncated_and_corrupt_streams_without_panicking() {
        let d = hex(DYNAMIC);
        for cut in [0, 1, 5, 40, d.len() / 2, d.len() - 1] {
            assert!(inflate(&d[..cut], 1 << 20).is_err(), "a stream cut at {cut} bytes is an error");
        }
        assert!(inflate(&[0x07], 1 << 20).is_err(), "block type 3 is reserved");
        assert!(inflate(&hex("010500faff"), 1 << 20).is_err(), "a stored block whose complement is wrong");
        // flipped bytes and pseudo-random garbage: an error or an output, never a panic
        let mut x: u32 = 12345;
        for k in 0..2000 {
            let mut g = d.clone();
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let i = (x as usize) % g.len();
            g[i] ^= (x >> 24) as u8 | 1;
            let _ = inflate(&g, 1 << 16);
            let junk: Vec<u8> = (0..(k % 64 + 1)).map(|j| (x.rotate_left(j as u32) >> 8) as u8).collect();
            let _ = inflate(&junk, 1 << 16);
        }
        assert!(inflate(&hex(STORED), 4).is_err(), "the output limit holds");
    }

    /// A zip of `members`: (name, method, stored bytes, crc, uncompressed size).
    fn make_zip(members: &[(String, u16, Vec<u8>, u32, usize)]) -> Vec<u8> {
        let (mut body, mut cd) = (Vec::new(), Vec::new());
        for (name, method, data, crc, size) in members {
            let off = body.len() as u32;
            let n = name.as_bytes();
            let mut local = vec![0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0];
            local.extend_from_slice(&method.to_le_bytes());
            local.extend_from_slice(&[0, 0, 0, 0]);
            local.extend_from_slice(&crc.to_le_bytes());
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&(*size as u32).to_le_bytes());
            local.extend_from_slice(&(n.len() as u16).to_le_bytes());
            local.extend_from_slice(&[0, 0]);
            local.extend_from_slice(n);
            body.extend_from_slice(&local);
            body.extend_from_slice(data);
            let mut c = vec![0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0];
            c.extend_from_slice(&method.to_le_bytes());
            c.extend_from_slice(&[0, 0, 0, 0]);
            c.extend_from_slice(&crc.to_le_bytes());
            c.extend_from_slice(&(data.len() as u32).to_le_bytes());
            c.extend_from_slice(&(*size as u32).to_le_bytes());
            c.extend_from_slice(&(n.len() as u16).to_le_bytes());
            c.extend_from_slice(&[0; 12]);
            c.extend_from_slice(&off.to_le_bytes());
            c.extend_from_slice(n);
            cd.extend_from_slice(&c);
        }
        let cd_off = body.len() as u32;
        let mut z = body;
        z.extend_from_slice(&cd);
        z.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
        z.extend_from_slice(&(members.len() as u16).to_le_bytes());
        z.extend_from_slice(&(members.len() as u16).to_le_bytes());
        z.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z
    }

    fn stored(name: &str, data: &[u8]) -> (String, u16, Vec<u8>, u32, usize) {
        (name.to_string(), 0, data.to_vec(), crc32(data), data.len())
    }

    fn good_zip() -> Vec<u8> {
        let plain = b"abcabcabcabcabcabc hello hello hello";
        make_zip(&[
            stored("Set1_1K-PNG_Color.png", b"colour bytes"),
            ("Set1_1K-PNG_NormalGL.png".to_string(), 8, hex(FIXED), crc32(plain), plain.len()),
            stored("Set1.png", b"preview"),
        ])
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xtask-fetchassets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn pin_for(zip: &[u8]) -> Pin {
        Pin {
            source: "ambientcg".into(),
            set: "Set1".into(),
            url: "https://example.invalid/get?file=Set1_1K-PNG.zip".into(),
            sha256: sha256_hex(zip),
            licence: "CC0 1.0".into(),
        }
    }

    // spec: BUILD-XXX (the zip reader)
    #[test]
    fn unzip_reads_stored_and_deflated_members_and_checks_them() {
        let m = unzip(&good_zip()).unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[0], ("Set1_1K-PNG_Color.png".to_string(), b"colour bytes".to_vec()));
        assert_eq!(m[1].1, b"abcabcabcabcabcabc hello hello hello");
        let bad_crc = make_zip(&[("a.png".to_string(), 0, b"xyz".to_vec(), crc32(b"xyz") ^ 1, 3)]);
        assert!(unzip(&bad_crc).unwrap_err().contains("CRC-32"));
        let bad_method = make_zip(&[("a.png".to_string(), 12, b"xyz".to_vec(), crc32(b"xyz"), 3)]);
        assert!(unzip(&bad_method).unwrap_err().contains("method 12"));
        let twice = make_zip(&[stored("a.png", b"1"), stored("A.png", b"2")]);
        assert!(unzip(&twice).unwrap_err().contains("two members"));
        for bad in ["../x.png", "/abs.png", "C:/x.png", "a\\..\\b.png", "a/../b.png", "manifest.txt"] {
            let z = make_zip(&[stored(bad, b"1")]);
            assert!(unzip(&z).unwrap_err().contains("would leave"), "{bad} is refused");
        }
        assert!(unzip(b"not a zip at all").is_err());
    }

    // spec: BUILD-XXX (A pinned fetch from a mirror)
    #[test]
    fn a_pinned_fetch_from_a_mirror_writes_the_set_and_its_manifest_and_a_second_run_leaves_it() {
        let (mirror, lib) = (temp("mirror"), temp("lib"));
        let zip = good_zip();
        std::fs::write(mirror.join("Set1_1K-PNG.zip"), &zip).unwrap();
        let pins = vec![pin_for(&zip)];
        let src = Source::Mirror(mirror.clone());
        let r = fetch(&pins, &lib, &src, &[], false).unwrap();
        assert_eq!(r[0].1, Outcome::Fetched { files: 3 });
        let set = lib.join("assets/ambientcg/Set1");
        assert_eq!(std::fs::read(set.join("Set1_1K-PNG_Color.png")).unwrap(), b"colour bytes");
        let manifest = std::fs::read_to_string(set.join("manifest.txt")).unwrap();
        assert!(
            manifest.contains(&format!("archive_sha256 {}", sha256_hex(&zip)))
                && manifest.contains("licence CC0 1.0")
                && manifest.contains("url https://example.invalid/get?file=Set1_1K-PNG.zip")
        );
        assert!(manifest.contains(&format!("file {} 12 Set1_1K-PNG_Color.png", sha256_hex(b"colour bytes"))));
        assert!(manifest.lines().any(|l| l.starts_with("fetched 20") && l.len() == "fetched 2026-12-09".len()));
        assert!(!lib.join(".partial/Set1_1K-PNG.zip").exists(), "the download is removed");
        // the second run: present, nothing fetched (the mirror is gone, so a fetch would fail)
        std::fs::remove_dir_all(&mirror).unwrap();
        assert_eq!(fetch(&pins, &lib, &src, &[], false).unwrap()[0].1, Outcome::Present);
    }

    // spec: BUILD-XXX (A hash that differs)
    #[test]
    fn a_hash_that_differs_stops_the_fetch_and_writes_nothing() {
        let (mirror, lib) = (temp("mirror2"), temp("lib2"));
        let zip = good_zip();
        let mut pins = vec![pin_for(&zip)];
        let mut tampered = zip.clone();
        tampered[40] ^= 1;
        std::fs::write(mirror.join("Set1_1K-PNG.zip"), &tampered).unwrap();
        let mut second = pins[0].clone();
        second.set = "Set2".into();
        second.url = "https://example.invalid/get?file=Set2_1K-PNG.zip".into();
        std::fs::write(mirror.join("Set2_1K-PNG.zip"), &zip).unwrap();
        second.sha256 = sha256_hex(&zip);
        pins.push(second);
        let e = fetch(&pins, &lib, &Source::Mirror(mirror.clone()), &[], false).unwrap_err();
        assert!(e.contains(&sha256_hex(&tampered)) && e.contains(&sha256_hex(&zip)) && e.contains("ambientcg/Set1"), "{e}");
        assert!(
            !lib.join("assets/ambientcg/Set1").exists() && !lib.join("assets/ambientcg/Set2").exists(),
            "nothing of the set and no further set"
        );
        // a present set whose file differs from its manifest
        std::fs::write(mirror.join("Set1_1K-PNG.zip"), &zip).unwrap();
        fetch(&pins[..1], &lib, &Source::Mirror(mirror.clone()), &[], false).unwrap();
        std::fs::write(lib.join("assets/ambientcg/Set1/Set1.png"), b"changed").unwrap();
        let e = fetch(&pins[..1], &lib, &Source::Mirror(mirror), &[], false).unwrap_err();
        assert!(e.contains("Set1.png differs"), "{e}");
    }

    // spec: BUILD-XXX (A hostile or broken archive)
    #[test]
    fn a_hostile_archive_writes_nothing_of_the_set() {
        let (mirror, lib) = (temp("mirror3"), temp("lib3"));
        let zip = make_zip(&[stored("ok.png", b"1"), stored("../escape.png", b"2")]);
        std::fs::write(mirror.join("Set1_1K-PNG.zip"), &zip).unwrap();
        let e = fetch(&[pin_for(&zip)], &lib, &Source::Mirror(mirror), &[], false).unwrap_err();
        assert!(e.contains("../escape.png"), "{e}");
        assert!(
            !lib.join("assets/ambientcg/Set1").exists()
                && !lib.join("assets/ambientcg/Set1.partial").exists()
                && !lib.join("assets/escape.png").exists()
        );
    }

    // spec: BUILD-XXX (--dry-run, --set and the pins file)
    #[test]
    fn dry_run_writes_nothing_and_the_pins_file_is_checked() {
        let lib = temp("lib4");
        let zip = good_zip();
        let pins = vec![pin_for(&zip)];
        let r = fetch(&pins, &lib, &Source::Mirror(lib.join("none")), &[], true).unwrap();
        assert_eq!(r[0].1, Outcome::WouldFetch);
        assert!(std::fs::read_dir(&lib).unwrap().next().is_none(), "a dry run writes nothing");
        assert!(fetch(&pins, &lib, &Source::Curl, &["Other".into()], true).unwrap_err().contains("not pinned"));
        let text = format!("# c\n\nambientcg Rock030 https://x/get?file=Rock030_1K-PNG.zip {} CC0 1.0\n", "a".repeat(64));
        let p = parse_pins(&text).unwrap();
        assert_eq!((p[0].set.as_str(), p[0].licence.as_str()), ("Rock030", "CC0 1.0"));
        assert!(parse_pins("a b c d").is_err());
        assert!(parse_pins(&format!("a b u {} CC0", "A".repeat(64))).is_err(), "uppercase hex is refused");
        assert!(parse_pins(&format!("a ../b u {} CC0", "a".repeat(64))).is_err());
        let line = format!("a b u {} CC0\n", "a".repeat(64));
        assert!(parse_pins(&format!("{line}{line}")).unwrap_err().contains("twice"));
        assert_eq!(archive_name("https://ambientcg.com/get?file=Rock030_1K-PNG.zip").unwrap(), "Rock030_1K-PNG.zip");
        assert_eq!(archive_name("https://example.org/sets/Grass.zip").unwrap(), "Grass.zip");
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_796), "2026-12-09");
    }

    // spec: BUILD-XXX (the committed pins: SPIKE-32's five sets)
    #[test]
    fn the_committed_pins_are_spike_32s_five_sets() {
        let root = crate::util::repo_root();
        let pins = parse_pins(&std::fs::read_to_string(root.join(PINS)).unwrap()).unwrap();
        let sets: Vec<&str> = pins.iter().map(|p| p.set.as_str()).collect();
        assert_eq!(sets, ["Rock030", "Gravel026", "Snow006", "Grass004", "Ground037"]);
        assert!(pins.iter().all(|p| p.licence == "CC0 1.0"
            && p.source == "ambientcg"
            && archive_name(&p.url).unwrap() == format!("{}_1K-PNG.zip", p.set)));
    }
}
