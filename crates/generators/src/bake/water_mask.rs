//! The lake water mask of a tile of L (GEN-167, architect D17/D18/D20; design section 13): which cells of a tile's core are the water of which lake, decided at bake time on the final surface `zl = B + L`.
//!
//! The rule is a function of the cell alone (GEN-206; before it the ring was reached by a breadth-first pass of at most [`RING_STEPS`] steps from the water, and a cell of the bowl was never wet), so two tiles that
//! meet at an edge or a corner decide the cells next to it the same way in any order and on any thread count (CON-14): a cell is wet for a lake when its H1 parent is
//! - a water cell of the lake ([`Status::Water`]),
//! - a cell of its ring ([`Status::Ring`]: the H1 cells next to the water that drain into this lake and belong to no other basin), or
//! - a basin cell of its bowl ([`Status::Bowl`]: the basin above the level at the producer's resolution, whose cells the 102 m surface can still put under it)
//!
//! and `zl` is under the lake's level. A cell of the zone at or above the level is dry ground inside it; a cell outside the zone is dry (the lake's rim: K7 keeps it above the level, GEN-206).
//!
//! A cell is in one lake's zone only (the producer's lists give a cell one lake), so one label per cell needs no tie-break.
//!
//! The mask is stored as runs per row in the tile record's water section ([`encode`], [`decode`]): `n lakes (u8) | lake ids (u64 LE each) | per row: run count (u16 LE), runs (start u16, length u16, lake index u8)`.

/// One H1 cell in local cells at most: the reach of the bowl's dry shore ([`SHORE_MARGIN_CELLS`]) and the least halo of a window (before GEN-206 also the depth of the ring, which is now a rule of the cell).
pub const RING_STEPS: u8 = 8;
/// No lake: the label of a dry cell.
pub const NO_LAKE: u64 = u64::MAX;
/// The most lakes one tile lists (the run label is a byte).
pub const MAX_LAKES_PER_TILE: usize = 255;

/// What the lake producer says about an H1 cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not water and not in a ring: nothing here is wet.
    Dry,
    /// A water cell of the lake (basin cell under the level, or a shore cell that drains into it).
    Water(u64),
    /// A cell next to the lake's water that drains into the lake and is in no other basin.
    Ring(u64),
    /// A basin cell of the lake that is not water: the bowl above the level, up to the spill rim (the lake's own label). It is no ring; a cell of it with `zl` under the level is wet (GEN-206), the rest is dry bowl; the bowl mask (`lake_bowl`) holds it.
    Bowl(u64),
}

/// The window the rule reads: `zl` is `w x w` heights of the final surface, cell `(0, 0)` is the face's local cell `origin`; `ratio` local cells make one H1 cell.
/// A window at a face edge holds cells outside the face (negative or past the edge): `zl` there is the surface read across the seam on the neighbouring face, and `status` must answer for the H1 cell
/// the same way (resolved on the neighbouring face); a window quadrant at a cube corner with no face cells reads as dry. The caller (the writer) owns that contract.
pub struct Window<'a> {
    pub zl: &'a [f64],
    pub w: usize,
    pub origin: (i64, i64),
    pub ratio: i64,
}

/// The mask of the core of a tile: the label of every cell of the core (`core x core` cells at `halo` in from the window's edge), [`NO_LAKE`] for a dry one.
/// `status` answers for an H1 cell `(i, j)` (face cell-index space of the H1 grid), `level` for a lake id. A cell is wet when its H1 parent is a water, ring or bowl cell of a lake (GEN-206) and its `zl` is under that
/// lake's level: a rule of the cell alone, so the mask of a tile does not depend on the window round it (the halo is read by [`lake_bowl`], not here).
pub fn lake_mask(win: &Window, halo: usize, core: usize, status: &dyn Fn(i64, i64) -> Status, level: &dyn Fn(u64) -> f64) -> Vec<u64> {
    lake_mask_beds(win, halo, core, status, level, &[], &|_, _| false)
}

/// [`lake_mask`] with the beds of the lakes (GEN-214): `beds` is the window's labels of the cells a lake's bed holds beyond its zone (`w x w`, [`NO_LAKE`] elsewhere; empty for none). A bed cell is wet with its label.
/// `dry(i, j)` names the zone cells the level stage left dry (GEN-219: a part of the lake's zone that drains is not water): such a cell is not wet by the zone rule.
pub fn lake_mask_beds(
    win: &Window,
    halo: usize,
    core: usize,
    status: &dyn Fn(i64, i64) -> Status,
    level: &dyn Fn(u64) -> f64,
    beds: &[u64],
    dry: &dyn Fn(i64, i64) -> bool,
) -> Vec<u64> {
    let w = win.w;
    assert!(beds.is_empty() || beds.len() == w * w, "the beds are w x w or none");
    assert_eq!(win.zl.len(), w * w, "the window is w x w");
    assert!(win.ratio > 0, "local cells per H1 cell is positive, it is {}", win.ratio);
    assert!(halo + core + halo == w, "a window is the core with a halo around it");
    assert!(halo >= usize::from(RING_STEPS), "the halo reaches at least the shore margin ({RING_STEPS} cells), it is {halo}");
    let mut out = Vec::with_capacity(core * core);
    for y in 0..core {
        for x in 0..core {
            let (cx, cy) = (halo + x, halo + y);
            let (gi, gj) = (win.origin.0 + cx as i64, win.origin.1 + cy as i64);
            if !beds.is_empty() && beds[cy * w + cx] != NO_LAKE {
                out.push(beds[cy * w + cx]);
                continue;
            }
            out.push(match status(gi.div_euclid(win.ratio), gj.div_euclid(win.ratio)) {
                Status::Water(l) | Status::Ring(l) | Status::Bowl(l) if win.zl[cy * w + cx] < level(l) && !dry(gi, gj) => l,
                _ => NO_LAKE,
            });
        }
    }
    out
}

/// The lake ids of a mask, sorted and without repeats (the tile's lake list).
pub fn lakes_of(labels: &[u64]) -> Vec<u64> {
    let mut v: Vec<u64> = labels.iter().copied().filter(|&l| l != NO_LAKE).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Why a mask could not be encoded or decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskError(pub String);

impl std::fmt::Display for MaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// How far beyond the bowl's H1 cells the dry shore reaches, in local cells: one H1 cell (the ring's depth). A bay dug into a bank across the basin's label edge floods inside it.
pub const SHORE_MARGIN_CELLS: usize = RING_STEPS as usize;

/// How many 8-neighbour steps the flood of the holes walks from a lake's wet cells, in local cells (GEN-209): a constant of the rule, whatever the tile layout.
pub const HOLE_REACH_CELLS: usize = 64;

/// The most cells across a pocket may be, either way, to be filled (GEN-209): the reach less the shore margin and one cell, so the pocket, its ring and their shore margin lie in the halo.
pub const POCKET_MAX_CELLS: usize = HOLE_REACH_CELLS - SHORE_MARGIN_CELLS - 1;

/// The halo a window needs for the holes: the reach of the flood (which also holds the pocket, its shore margin and its ring). The bake refuses a smaller one for a tile that touches a lake.
pub const HOLE_HALO_CELLS: usize = HOLE_REACH_CELLS;

/// The bowl of the lakes over the core of a tile (REND-065, GEN-167): the label of every cell whose H1 parent is a water cell, a ring cell or a basin cell of a lake ([`Status::Water`], [`Status::Ring`],
/// [`Status::Bowl`]), whatever the surface does there, and the dry shore beyond them: a cell within [`SHORE_MARGIN_CELLS`] of such a cell (8 neighbours, either axis) whose height is at or above that lake's
/// level, so a bay dug across the edge of the basin's label into a bank floods. [`NO_LAKE`] elsewhere. The bowl holds the wet cells of [`lake_mask`] with the same label. Where two lakes reach a cell the lower
/// id is taken; a pure function of the window, so tiles agree in any order (CON-14).
///
/// The holes (GEN-209): a cell under lake l's level that is in no bowl and joins l's wet cells through cells under that level (8 neighbours, none of another lake's zone) within [`HOLE_REACH_CELLS`] steps
/// is bowl of l as well, the lowest id where two lakes reach it. It is bowl, not wet: [`lake_mask`] wets cells of the zone only. A pocket under the level that no such
/// path joins to the water (a depression behind a ridge) stays out, as does a cell farther than the reach. A pocket under the level that one lake's bowl closes round (the rim floor of GEN-206 is all that
/// holds it off the water) is bowl as well ([`close_pockets`]). Every read lies within a halo of [`HOLE_HALO_CELLS`] cells, which the window must have, so tiles agree (CON-30).
pub fn lake_bowl(win: &Window, halo: usize, core: usize, status: &dyn Fn(i64, i64) -> Status, level: &dyn Fn(u64) -> f64) -> Vec<u64> {
    let w = win.w;
    assert_eq!(win.zl.len(), w * w, "the window is w x w");
    assert!(win.ratio > 0, "local cells per H1 cell is positive, it is {}", win.ratio);
    assert!(halo + core + halo == w, "a window is the core with a halo around it");
    assert!(halo >= HOLE_HALO_CELLS, "the holes of the bowl read {HOLE_HALO_CELLS} cells round the tile: the halo is {halo}");
    // The zone and the dry shore over the whole window: the label every cell of it has before the holes.
    let masked = bowl_block(win, 0, w, status, level);
    let mut out: Vec<u64> = (0..core * core).map(|k| masked[(halo + k / core) * w + halo + k % core]).collect();
    let zone: Vec<u64> = (0..w * w)
        .map(|c| {
            let (gi, gj) = (win.origin.0 + (c % w) as i64, win.origin.1 + (c / w) as i64);
            match status(gi.div_euclid(win.ratio), gj.div_euclid(win.ratio)) {
                Status::Water(l) | Status::Ring(l) | Status::Bowl(l) => l,
                Status::Dry => NO_LAKE,
            }
        })
        .collect();
    // The lakes with a wet cell in the window.
    let mut lakes: Vec<u64> = (0..w * w).filter(|&c| zone[c] != NO_LAKE && win.zl[c] < level(zone[c])).map(|c| zone[c]).collect();
    lakes.sort_unstable();
    lakes.dedup();
    let mut dist = vec![u16::MAX; w * w];
    let mut queue: Vec<u32> = Vec::new();
    for &l in &lakes {
        let lv = level(l);
        dist.fill(u16::MAX);
        queue.clear();
        for c in 0..w * w {
            if zone[c] == l && win.zl[c] < lv {
                dist[c] = 0;
                queue.push(c as u32);
            }
        }
        let mut head = 0;
        while head < queue.len() {
            let c = queue[head] as usize;
            head += 1;
            let d = dist[c];
            if usize::from(d) >= HOLE_REACH_CELLS {
                continue;
            }
            let (x, y) = (c % w, c / w);
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= w as i64 {
                    continue;
                }
                let n = ny as usize * w + nx as usize;
                // the flood crosses cells under the level that no other lake's mask holds (its zone or its dry shore)
                if dist[n] == u16::MAX && win.zl[n] < lv && (masked[n] == NO_LAKE || masked[n] == l) {
                    dist[n] = d + 1;
                    queue.push(n as u32);
                }
            }
        }
        // the lowest id first: a cell another lake or an earlier id took keeps its label
        for y in 0..core {
            for x in 0..core {
                if dist[(halo + y) * w + halo + x] != u16::MAX && out[y * core + x] == NO_LAKE {
                    out[y * core + x] = l;
                }
            }
        }
    }
    close_pockets(win, halo, core, level, &masked, &mut out);
    out
}

/// The bowl of GEN-167 and GEN-214: the zone, the dry shore, the beds' cells (`beds` as in [`lake_mask_beds`]; a bed cell takes its bed's label whatever the shore says) and the pockets that one lake's bowl closes
/// round (GEN-209). There is no flood: the cells the 64-step flood of version 3 added are bed cells now. With `pockets` off (a window whose halo is under [`HOLE_HALO_CELLS`], a fixture) the bowl is the shore and the beds.
pub fn lake_bowl_beds(
    win: &Window,
    halo: usize,
    core: usize,
    status: &dyn Fn(i64, i64) -> Status,
    level: &dyn Fn(u64) -> f64,
    beds: &[u64],
    pockets: bool,
) -> Vec<u64> {
    let w = win.w;
    assert_eq!(win.zl.len(), w * w, "the window is w x w");
    assert!(beds.is_empty() || beds.len() == w * w, "the beds are w x w or none");
    assert!(halo + core + halo == w, "a window is the core with a halo around it");
    if !pockets {
        let mut out = lake_bowl_shore(win, halo, core, status, level);
        if !beds.is_empty() {
            for y in 0..core {
                for x in 0..core {
                    let b = beds[(halo + y) * w + halo + x];
                    if b != NO_LAKE {
                        out[y * core + x] = b;
                    }
                }
            }
        }
        return out;
    }
    assert!(halo >= HOLE_HALO_CELLS, "the pockets of the bowl read {HOLE_HALO_CELLS} cells round the tile: the halo is {halo}");
    let mut masked = bowl_block(win, 0, w, status, level);
    if !beds.is_empty() {
        for (m, &b) in masked.iter_mut().zip(beds) {
            if b != NO_LAKE {
                *m = b;
            }
        }
    }
    let mut out: Vec<u64> = (0..core * core).map(|k| masked[(halo + k / core) * w + halo + k % core]).collect();
    close_pockets(win, halo, core, level, &masked, &mut out);
    out
}

/// The bowl without its holes (a bake with the holes off, `LBake::holes`: a test fixture whose halo is under [`HOLE_HALO_CELLS`], and a read of the bowl as it was before GEN-209): the zone and the dry shore.
pub fn lake_bowl_shore(
    win: &Window,
    halo: usize,
    core: usize,
    status: &dyn Fn(i64, i64) -> Status,
    level: &dyn Fn(u64) -> f64,
) -> Vec<u64> {
    assert_eq!(win.zl.len(), win.w * win.w, "the window is w x w");
    assert!(halo + core + halo == win.w, "a window is the core with a halo around it");
    assert!(halo >= SHORE_MARGIN_CELLS, "the halo reaches at least the shore margin ({SHORE_MARGIN_CELLS} cells), it is {halo}");
    bowl_block(win, halo, core, status, level)
}

/// The pockets of the bowl (GEN-209): the cells under a lake's level in a piece of ground that no mask holds (8 neighbours) and that one lake's bowl closes round (every cell beside the piece is that lake's
/// bowl) are bowl of that lake. A piece more than [`POCKET_MAX_CELLS`] cells across (either way), or one that touches the edge of the window, is open: a depression behind a ridge stays dry. The piece is judged
/// whole, so a pocket is filled whole or not at all, and a piece of that size that holds a core cell lies in the window with its ring. Only the cells of the piece under the level change.
fn close_pockets(win: &Window, halo: usize, core: usize, level: &dyn Fn(u64) -> f64, masked: &[u64], out: &mut [u64]) {
    let w = win.w;
    if masked.iter().all(|&l| l == NO_LAKE) {
        return;
    }
    let mut piece = vec![u32::MAX; w * w];
    // per piece: the bounding box (x0, y0, x1, y1) in window cells, and the lake that closes it (`NO_LAKE` when open)
    let mut boxes: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut closing: Vec<u64> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..w * w {
        if masked[s] != NO_LAKE || piece[s] != u32::MAX {
            continue;
        }
        let id = boxes.len() as u32;
        piece[s] = id;
        stack.push(s);
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let (mut open, mut lake) = (false, NO_LAKE);
        while let Some(c) = stack.pop() {
            let (x, y) = (c % w, c / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= w as i64 {
                        open = true;
                        continue;
                    }
                    let n = ny as usize * w + nx as usize;
                    if masked[n] == NO_LAKE {
                        if piece[n] == u32::MAX {
                            piece[n] = id;
                            stack.push(n);
                        }
                    } else if lake == NO_LAKE {
                        lake = masked[n];
                    } else if lake != masked[n] {
                        open = true;
                    }
                }
            }
        }
        boxes.push((x0, y0, x1, y1));
        closing.push(if open { NO_LAKE } else { lake });
    }
    for y in 0..core {
        for x in 0..core {
            if out[y * core + x] != NO_LAKE {
                continue;
            }
            let (wx, wy) = (halo + x, halo + y);
            let p = piece[wy * w + wx];
            if p == u32::MAX {
                continue;
            }
            let (l, (x0, y0, x1, y1)) = (closing[p as usize], boxes[p as usize]);
            // the piece as a whole is judged (a piece wider than the limit is open, whichever cell asks), so a pocket is never filled in part
            if l != NO_LAKE && win.zl[wy * w + wx] < level(l) && x1 - x0 < POCKET_MAX_CELLS && y1 - y0 < POCKET_MAX_CELLS {
                out[y * core + x] = l;
            }
        }
    }
}

/// The bowl without the flooded holes over the square block of `block` cells whose corner is the window cell `(start, start)`: the zone's cells and the dry shore beyond them. The zone is read from `status`
/// beyond the window, and the shore only at the block's own cells' heights.
fn bowl_block(win: &Window, start: usize, block: usize, status: &dyn Fn(i64, i64) -> Status, level: &dyn Fn(u64) -> f64) -> Vec<u64> {
    let w = win.w;
    let (halo, core) = (start, block);
    let m = SHORE_MARGIN_CELLS;
    assert!(start + block <= w, "the block lies in the window");
    let (lo, side) = (start as i64 - m as i64, core + 2 * m);
    // The labels of the H1 blocks over the core and the margin round it.
    let mut base = vec![NO_LAKE; side * side];
    for y in 0..side {
        for x in 0..side {
            let (gi, gj) = (win.origin.0 + lo + x as i64, win.origin.1 + lo + y as i64);
            if let Status::Water(l) | Status::Ring(l) | Status::Bowl(l) = status(gi.div_euclid(win.ratio), gj.div_euclid(win.ratio)) {
                base[y * side + x] = l;
            }
        }
    }
    // The lowest label within the margin of each core cell: along the rows over the core's columns, then down the columns.
    let mut rows = vec![NO_LAKE; side * core];
    for y in 0..side {
        for x in 0..core {
            rows[y * core + x] = (x..=x + 2 * m).map(|k| base[y * side + k]).min().unwrap_or(NO_LAKE);
        }
    }
    let mut out = Vec::with_capacity(core * core);
    for y in 0..core {
        for x in 0..core {
            let inside = base[(y + m) * side + x + m];
            if inside != NO_LAKE {
                out.push(inside);
                continue;
            }
            let near = (y..=y + 2 * m).map(|k| rows[k * core + x]).min().unwrap_or(NO_LAKE);
            out.push(if near != NO_LAKE && win.zl[(halo + y) * w + halo + x] >= level(near) { near } else { NO_LAKE });
        }
    }
    out
}

/// The water section of a tile: empty when no cell is wet, else the runs of the mask (`labels` is `core x core`). Refused above [`MAX_LAKES_PER_TILE`] lakes or for a core wider than a `u16` run.
pub fn encode(labels: &[u64], core: usize) -> Result<Vec<u8>, MaskError> {
    assert_eq!(labels.len(), core * core, "a mask is core x core");
    let lakes = lakes_of(labels);
    if lakes.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = list_bytes(&lakes, core)?;
    encode_rows(labels, core, &lakes, &mut out);
    Ok(out)
}

/// The water section with the bowl: the layout of [`encode`] (the lake list of the bowl, then the rows of the wet cells), followed by the rows of the bowl labels in the same form. A tile whose bowl is its
/// water has the form of [`encode`] alone (the reader takes the bowl for the water); a tile with no bowl cell has an empty section. A wet cell must lie in the bowl with its own label.
pub fn encode_with_bowl(wet: &[u64], bowl: &[u64], core: usize) -> Result<Vec<u8>, MaskError> {
    assert!(wet.len() == core * core && bowl.len() == core * core, "a mask is core x core");
    if let Some(k) = (0..wet.len()).find(|&k| wet[k] != NO_LAKE && bowl[k] != wet[k]) {
        return Err(MaskError(format!(
            "the wet cell {k} of lake {:016x} is not in its lake's bowl (the bowl has {:016x})",
            wet[k], bowl[k]
        )));
    }
    if wet == bowl {
        return encode(wet, core);
    }
    let lakes = lakes_of(bowl);
    if lakes.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = list_bytes(&lakes, core)?;
    encode_rows(wet, core, &lakes, &mut out);
    encode_rows(bowl, core, &lakes, &mut out);
    Ok(out)
}

/// The lake list of a section: the count and the ids, after the checks every encoding makes.
fn list_bytes(lakes: &[u64], core: usize) -> Result<Vec<u8>, MaskError> {
    if lakes.len() > MAX_LAKES_PER_TILE {
        return Err(MaskError(format!("the tile lists {} lakes, at most {MAX_LAKES_PER_TILE} (a run label is a byte)", lakes.len())));
    }
    if core > usize::from(u16::MAX) {
        return Err(MaskError(format!("a core of {core} cells a side does not fit the u16 run starts")));
    }
    let mut out = vec![lakes.len() as u8];
    for l in lakes {
        out.extend(l.to_le_bytes());
    }
    Ok(out)
}

/// The rows of a mask as runs: per row the run count (u16 LE) and the runs (start u16, length u16, lake index u8).
fn encode_rows(labels: &[u64], core: usize, lakes: &[u64], out: &mut Vec<u8>) {
    for row in labels.chunks(core) {
        let mut runs: Vec<(u16, u16, u8)> = Vec::new();
        let mut x = 0;
        while x < core {
            if row[x] == NO_LAKE {
                x += 1;
                continue;
            }
            let l = row[x];
            let start = x;
            while x < core && row[x] == l {
                x += 1;
            }
            let idx = lakes.binary_search(&l).expect("a listed lake") as u8;
            runs.push((start as u16, (x - start) as u16, idx));
        }
        out.extend((runs.len() as u16).to_le_bytes());
        for (s, n, i) in runs {
            out.extend(s.to_le_bytes());
            out.extend(n.to_le_bytes());
            out.push(i);
        }
    }
}

/// The mask of a stored water section (`core x core` labels): an empty section is all dry. A section that does not fit the layout is an error naming what was found. A section with a bowl is refused here:
/// read it with [`decode_with_bowl`].
pub fn decode(bytes: &[u8], core: usize) -> Result<Vec<u64>, MaskError> {
    let mut labels = vec![NO_LAKE; core * core];
    if bytes.is_empty() {
        return Ok(labels);
    }
    let (lakes, at) = read_list(bytes)?;
    let at = decode_rows(bytes, at, core, &lakes, &mut labels)?;
    if at != bytes.len() {
        return Err(MaskError(format!("water section of {} bytes: {} bytes follow the last row", bytes.len(), bytes.len() - at)));
    }
    Ok(labels)
}

/// The wet mask and the bowl of a stored water section: an empty section is dry; a section with the rows of the wet cells only has the bowl of its water.
pub fn decode_with_bowl(bytes: &[u8], core: usize) -> Result<(Vec<u64>, Vec<u64>), MaskError> {
    let mut wet = vec![NO_LAKE; core * core];
    if bytes.is_empty() {
        return Ok((wet.clone(), wet));
    }
    let (lakes, at) = read_list(bytes)?;
    let at = decode_rows(bytes, at, core, &lakes, &mut wet)?;
    if at == bytes.len() {
        let bowl = wet.clone();
        return Ok((wet, bowl));
    }
    let mut bowl = vec![NO_LAKE; core * core];
    let at = decode_rows(bytes, at, core, &lakes, &mut bowl)?;
    if at != bytes.len() {
        return Err(MaskError(format!(
            "water section of {} bytes: {} bytes follow the last row of the bowl",
            bytes.len(),
            bytes.len() - at
        )));
    }
    if bowl == wet {
        return Err(MaskError(format!(
            "water section of {} bytes: the rows of the bowl equal the rows of the water (the one-part form is the canonical one)",
            bytes.len()
        )));
    }
    if (0..wet.len()).any(|k| wet[k] != NO_LAKE && bowl[k] != wet[k]) {
        return Err(MaskError(format!("water section of {} bytes: a wet cell is not in its lake's bowl", bytes.len())));
    }
    Ok((wet, bowl))
}

/// The lake list at the start of a section and the offset of its first row.
fn read_list(bytes: &[u8]) -> Result<(Vec<u64>, usize), MaskError> {
    // Canonical form only: the lake ids strictly increasing, the runs of a row in order, apart and not adjacent for one lake, so that a damaged section is not read as another valid mask.
    let bad = |why: String| MaskError(format!("water section of {} bytes: {why}", bytes.len()));
    let n = usize::from(bytes[0]);
    let at = 1 + 8 * n;
    if n == 0 || bytes.len() < at {
        return Err(bad(format!("it lists {n} lakes but holds {} bytes", bytes.len())));
    }
    let lakes: Vec<u64> = (0..n).map(|k| u64::from_le_bytes(bytes[1 + 8 * k..9 + 8 * k].try_into().expect("eight bytes"))).collect();
    if lakes.windows(2).any(|p| p[0] >= p[1]) || lakes.contains(&NO_LAKE) {
        return Err(bad("its lake list is not strictly increasing or holds the dry label".into()));
    }
    Ok((lakes, at))
}

/// Reads the `core` rows at `at` into `labels` and returns the offset after them.
fn decode_rows(bytes: &[u8], mut at: usize, core: usize, lakes: &[u64], labels: &mut [u64]) -> Result<usize, MaskError> {
    let bad = |why: String| MaskError(format!("water section of {} bytes: {why}", bytes.len()));
    let n = lakes.len();
    for y in 0..core {
        if at + 2 > bytes.len() {
            return Err(bad(format!("row {y} has no run count")));
        }
        let runs = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        at += 2;
        if at + 5 * runs > bytes.len() {
            return Err(bad(format!("row {y} claims {runs} runs, {} bytes are left", bytes.len() - at)));
        }
        let mut prev: Option<(usize, usize)> = None; // end and lake of the previous run
        for _ in 0..runs {
            let s = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
            let len = usize::from(u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]));
            let idx = usize::from(bytes[at + 4]);
            at += 5;
            if idx >= n || s + len > core || len == 0 {
                return Err(bad(format!(
                    "row {y} has a run (start {s}, length {len}, lake {idx}) outside the tile or the list of {n} lakes"
                )));
            }
            if prev.is_some_and(|(end, l)| s < end || (s == end && l == idx)) {
                return Err(bad(format!("row {y} has runs that overlap, are out of order or could be one run (start {s})")));
            }
            prev = Some((s + len, idx));
            labels[y * core + s..y * core + s + len].fill(lakes[idx]);
        }
    }
    Ok(at)
}

/// The diagnostic of design section 13 (D20 point 2), reported and not gated: the wet cells of each lake that are not 8-connected, inside the tile, to the lake's largest wet component, as
/// `(lake id, cells)`; the area is the cells times the cell area.
pub fn disconnected_wet(labels: &[u64], core: usize) -> Vec<(u64, usize)> {
    let mut comp = vec![u32::MAX; labels.len()];
    let mut sizes: Vec<(u64, usize)> = Vec::new(); // per component: lake and size
    for start in 0..labels.len() {
        if labels[start] == NO_LAKE || comp[start] != u32::MAX {
            continue;
        }
        let id = sizes.len() as u32;
        let mut size = 0;
        let mut stack = vec![start];
        comp[start] = id;
        while let Some(c) = stack.pop() {
            size += 1;
            let (x, y) = ((c % core) as i64, (c / core) as i64);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= core as i64 || ny >= core as i64 {
                        continue;
                    }
                    let n = ny as usize * core + nx as usize;
                    if comp[n] == u32::MAX && labels[n] == labels[start] {
                        comp[n] = id;
                        stack.push(n);
                    }
                }
            }
        }
        sizes.push((labels[start], size));
    }
    let mut out: Vec<(u64, usize)> = Vec::new();
    for lake in lakes_of(labels) {
        let (total, largest) = sizes.iter().filter(|s| s.0 == lake).fold((0, 0), |(t, m), s| (t + s.1, m.max(s.1)));
        if total > largest {
            out.push((lake, total - largest));
        }
    }
    out
}
