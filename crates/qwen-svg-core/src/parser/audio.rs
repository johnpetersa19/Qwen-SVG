//! CodeAudio parsing: cosine and band windows.

use crate::types::*;
use roxmltree::Node;

use super::elements::parse_time;
use super::{ParseError, Result};

/// Parses a `<cosine>` element, adding any enclosing `<g gainDb="...">` base gain.
pub(crate) fn parse_cosine_window(node: Node, base_gain_db: f32) -> Result<Option<CosineWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_offset_db = parse_optional_f32(node, "gainOffsetDb")?;
    let bins_str = node.attribute("bins").unwrap_or("");
    let bins = parse_cosine_bins(bins_str)?;
    Ok(Some(CosineWindow {
        at_seconds: at,
        gain_offset_db: base_gain_db + gain_offset_db,
        bins,
    }))
}

/// Parses a `<band>` element.
pub(crate) fn parse_band_window(node: Node) -> Result<Option<BandWindow>> {
    let at = parse_time(node.attribute("at")).unwrap_or(0.0);
    let gain_db = parse_optional_f32(node, "gainDb")?;
    let envelope_str = node.attribute("envelope").unwrap_or("");
    let mut envelope = Vec::new();
    for token in envelope_str.split_whitespace() {
        let (idx_str, energy_str) = token.split_once(':').ok_or_else(|| {
            ParseError::InvalidAttribute(format!("invalid band envelope entry '{token}'"))
        })?;
        let index: u32 = idx_str.parse().map_err(|_| {
            ParseError::InvalidAttribute(format!("invalid band bin index '{idx_str}'"))
        })?;
        let energy: f32 = energy_str.parse().map_err(|_| {
            ParseError::InvalidAttribute(format!("invalid band energy '{energy_str}'"))
        })?;
        envelope.push(BandBin { index, energy });
    }
    Ok(Some(BandWindow {
        at_seconds: at,
        gain_db,
        envelope,
    }))
}

/// Parses `bins` tokens: single pairs (`21:6`) or consecutive runs (`21:6,9,6`).
fn parse_cosine_bins(input: &str) -> Result<Vec<CosineBin>> {
    let mut bins = Vec::new();
    for token in input.split_whitespace() {
        let (start_str, coeffs_str) = token.split_once(':').ok_or_else(|| {
            ParseError::InvalidAttribute(format!("invalid cosine bin entry '{token}'"))
        })?;
        let start_index: u32 = start_str.parse().map_err(|_| {
            ParseError::InvalidAttribute(format!("invalid cosine bin index '{start_str}'"))
        })?;
        for (offset, coeff_str) in coeffs_str.split(',').enumerate() {
            let coefficient: i16 = coeff_str.parse().map_err(|_| {
                ParseError::InvalidAttribute(format!(
                    "invalid cosine coefficient '{coeff_str}' in '{token}'"
                ))
            })?;
            let index = start_index.checked_add(offset as u32).ok_or_else(|| {
                ParseError::InvalidAttribute(format!("cosine bin index overflow in '{token}'"))
            })?;
            bins.push(CosineBin { index, coefficient });
        }
    }
    Ok(bins)
}

pub(crate) fn parse_optional_f32(node: Node, attr: &str) -> Result<f32> {
    match node.attribute(attr) {
        Some(raw) => raw.parse::<f32>().map_err(|_| {
            ParseError::InvalidAttribute(format!("invalid numeric value '{raw}' for '{attr}'"))
        }),
        None => Ok(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_qwen_svg;

    #[test]
    fn parses_nested_audio_group_gain_and_rle_bins() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" data-qwen-code-audio="true">
            <audio rate="16000">
                <g at="0.512s" gainDb="-13">
                    <cosine at="0.96s" gainOffsetDb="2" bins="21:6,9 44:-3"/>
                </g>
            </audio>
        </svg>"#;

        let doc = parse_qwen_svg(svg).expect("audio svg should parse");
        match doc {
            QwenSvgDocument::Audio(audio) => {
                assert_eq!(audio.sample_rate, 16000);
                assert_eq!(audio.cosines.len(), 1);
                let cos = &audio.cosines[0];
                assert!((cos.gain_offset_db - (-11.0)).abs() < 1e-6);
                assert_eq!(cos.bins.len(), 3);
                assert_eq!(
                    cos.bins[0],
                    CosineBin {
                        index: 21,
                        coefficient: 6
                    }
                );
                assert_eq!(
                    cos.bins[1],
                    CosineBin {
                        index: 22,
                        coefficient: 9
                    }
                );
                assert_eq!(
                    cos.bins[2],
                    CosineBin {
                        index: 44,
                        coefficient: -3
                    }
                );
            }
            _ => panic!("expected audio document"),
        }
    }

    #[test]
    fn rejects_malformed_cosine_and_band_entries() {
        let bad_cosine = r#"<svg xmlns="http://www.w3.org/2000/svg" data-qwen-code-audio="true">
            <cosine at="0s" bins="21:notnum"/>
        </svg>"#;
        assert!(parse_qwen_svg(bad_cosine).is_err());

        let bad_band = r#"<svg xmlns="http://www.w3.org/2000/svg" data-qwen-code-audio="true">
            <band at="0s" envelope="missing_colon"/>
        </svg>"#;
        assert!(parse_qwen_svg(bad_band).is_err());
    }
}
