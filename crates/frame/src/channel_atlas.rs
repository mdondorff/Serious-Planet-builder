//! The fine-channel atlas of a frame (STRM-090): the plan names, for each node at levels 11 to 13 that has the plane's cells, the slot of the atlas it reads and its slot word, and carries the texels of the slots to write this
//! frame. The renderer executes it (CON-03): it writes the texels, puts the word in the node's tile reference and decides nothing. A slot keeps its texels across frames (the node keeps its slot while it is drawn), so only a
//! node that has just been given a slot carries them.

/// One node's atlas entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasNode {
    /// Index into the terrain plan's nodes.
    pub node: u32,
    /// The slot of the atlas the node reads.
    pub slot: u32,
    /// The slot word of the node (`planet_cache::channel_atlas::slot_word`): bit 31 set, the slot, `n` and the mip bit.
    pub word: u32,
    /// The Rgba8 texels of the slot (`SLOT_BYTES`) when the slot is written this frame; `None` when it holds the node's texels already.
    pub texels: Option<Vec<u8>>,
}

/// The atlas of one frame.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ChannelAtlasPlan {
    pub nodes: Vec<AtlasNode>,
    /// Nodes that had cells but got no slot because the atlas was full (never silent: the plan text carries it).
    pub dropped: u32,
}

impl ChannelAtlasPlan {
    /// The text of the plan's atlas part, the lines of the frame plan text (no trailing newline).
    pub fn to_text(&self) -> String {
        let mut s = format!("atlas {}\n", self.dropped);
        for n in &self.nodes {
            let hex = n.texels.as_ref().map_or_else(|| "-".to_string(), |t| t.iter().map(|c| format!("{c:02x}")).collect());
            s += &format!("anode {} {} {:08x} {hex}\n", n.node, n.slot, n.word);
        }
        s.pop();
        s
    }

    /// Reads the lines [`to_text`](ChannelAtlasPlan::to_text) writes (the first is the `atlas` line).
    pub fn from_lines(lines: &[Vec<&str>]) -> Result<ChannelAtlasPlan, String> {
        let mut plan: Option<ChannelAtlasPlan> = None;
        for t in lines {
            match t.as_slice() {
                ["atlas", dropped] => {
                    plan = Some(ChannelAtlasPlan {
                        nodes: Vec::new(),
                        dropped: dropped.parse().map_err(|e| format!("bad dropped count '{dropped}': {e}"))?,
                    })
                }
                ["anode", node, slot, word, hex] => {
                    let p = plan.as_mut().ok_or("an anode line before the atlas line")?;
                    let texels = if *hex == "-" {
                        None
                    } else {
                        if hex.len() % 2 != 0 {
                            return Err(format!("anode {node}: an odd number of hex digits"));
                        }
                        Some(
                            (0..hex.len() / 2)
                                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|e| format!("anode {node}: bad hex: {e}")))
                                .collect::<Result<Vec<u8>, String>>()?,
                        )
                    };
                    p.nodes.push(AtlasNode {
                        node: node.parse().map_err(|e| format!("bad node index '{node}': {e}"))?,
                        slot: slot.parse().map_err(|e| format!("bad slot '{slot}': {e}"))?,
                        word: u32::from_str_radix(word, 16).map_err(|e| format!("bad slot word '{word}': {e}"))?,
                        texels,
                    });
                }
                other => return Err(format!("cannot parse atlas line {other:?}")),
            }
        }
        plan.ok_or_else(|| "no atlas line".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: STRM-090
    #[test]
    fn the_atlas_part_of_a_plan_round_trips_through_its_text_with_and_without_texels() {
        let plan = ChannelAtlasPlan {
            nodes: vec![
                AtlasNode { node: 3, slot: 17, word: 0x8110_0011, texels: Some(vec![0, 1, 2, 255, 16, 32, 64, 128]) },
                AtlasNode { node: 9, slot: 2, word: 0x8118_0002, texels: None },
            ],
            dropped: 4,
        };
        let text = plan.to_text();
        assert!(text.starts_with("atlas 4\nanode 3 17 81100011 000102ff10204080\nanode 9 2 81180002 -"), "{text}");
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
        assert_eq!(ChannelAtlasPlan::from_lines(&lines).unwrap(), plan);
        // An anode before the atlas line, an odd hex string and a stray line are refused naming what is wrong.
        assert!(ChannelAtlasPlan::from_lines(&[vec!["anode", "1", "1", "80000001", "-"]]).unwrap_err().contains("before"));
        assert!(ChannelAtlasPlan::from_lines(&[vec!["atlas", "0"], vec!["anode", "1", "1", "80000001", "abc"]])
            .unwrap_err()
            .contains("odd"));
        assert!(ChannelAtlasPlan::from_lines(&[vec!["atlas", "0"], vec!["xyz"]]).is_err());
    }
}
