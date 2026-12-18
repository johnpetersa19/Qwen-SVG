//! CodeAudio parsing: cosine and band windows.

use crate::types::*;
use roxmltree::Node;

use super::elements::parse_time;
use super::Result;

pub(crate) fn parse_cosine_window(node: Node) -> Result<Option<CosineWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_offset_db = node
        .attribute("gainOffsetDb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let bins_str = node.attribute("bins").unwrap_or("");
    let bins = bins_str
        .split(' ')
        .filter_map(|b| {
            let parts: Vec<&str> = b.split(':').collect();
            if parts.len() == 2 {
                Some(CosineBin {
                    index: parts[0].parse().ok()?,
                    coefficient: parts[1].parse().ok()?,
                })
            } else {
                None
            }
        })
        .collect();
    Ok(Some(CosineWindow {
        at_seconds: at,
        gain_offset_db,
        bins,
    }))
}

pub(crate) fn parse_band_window(node: Node) -> Result<Option<BandWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_db = node
        .attribute("gainDb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let envelope_str = node.attribute("envelope").unwrap_or("");
    let envelope = envelope_str
        .split(' ')
        .filter_map(|b| {
            let parts: Vec<&str> = b.split(':').collect();
            if parts.len() == 2 {
                Some(BandBin {
                    index: parts[0].parse().ok()?,
                    energy: parts[1].parse().ok()?,
                })
            } else {
                None
            }
        })
        .collect();
    Ok(Some(BandWindow {
        at_seconds: at,
        gain_db,
        envelope,
    }))
}
