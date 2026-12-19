//! CodeAudio serialization.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;

use super::common::{push_attr_escaped, write_text_content_element};

pub(crate) fn write_code_audio<W: std::io::Write>(
    writer: &mut Writer<W>,
    audio: &CodeAudio,
) -> quick_xml::Result<()> {
    let mut svg = BytesStart::new("svg");
    svg.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg.push_attribute(("data-qwen-code-audio", "true"));
    svg.push_attribute((
        "data-qwen-sample-rate",
        audio.sample_rate.to_string().as_str(),
    ));
    svg.push_attribute(("data-qwen-window-ms", audio.window_ms.to_string().as_str()));
    svg.push_attribute(("data-qwen-hop-ms", audio.hop_ms.to_string().as_str()));
    if let Some(artist) = &audio.metadata.artist {
        push_attr_escaped(&mut svg, "data-qwen-artist", artist);
    }
    if let Some(duration) = audio.metadata.duration {
        svg.push_attribute(("data-qwen-duration", duration.to_string().as_str()));
    }
    if audio.metadata.channels != 0 {
        svg.push_attribute((
            "data-qwen-channels",
            audio.metadata.channels.to_string().as_str(),
        ));
    }
    if audio.metadata.bit_depth != 0 {
        svg.push_attribute((
            "data-qwen-bit-depth",
            audio.metadata.bit_depth.to_string().as_str(),
        ));
    }
    writer.write_event(Event::Start(svg))?;

    if let Some(title) = &audio.metadata.title {
        write_text_content_element(writer, "title", title)?;
    }
    if let Some(description) = &audio.metadata.description {
        write_text_content_element(writer, "desc", description)?;
    }

    for cos in &audio.cosines {
        let mut cos_elem = BytesStart::new("cosine");
        cos_elem.push_attribute(("at", format!("{}s", cos.at_seconds).as_str()));
        cos_elem.push_attribute(("gainOffsetDb", cos.gain_offset_db.to_string().as_str()));
        let mut bins_str = String::new();
        for (i, b) in cos.bins.iter().enumerate() {
            if i > 0 {
                bins_str.push(' ');
            }
            use std::fmt::Write;
            let _ = write!(bins_str, "{}:{}", b.index, b.coefficient);
        }
        cos_elem.push_attribute(("bins", bins_str.as_str()));
        writer.write_event(Event::Empty(cos_elem))?;
    }

    for band in &audio.bands {
        let mut band_elem = BytesStart::new("band");
        band_elem.push_attribute(("at", format!("{}s", band.at_seconds).as_str()));
        band_elem.push_attribute(("gainDb", band.gain_db.to_string().as_str()));
        let mut env_str = String::new();
        for (i, b) in band.envelope.iter().enumerate() {
            if i > 0 {
                env_str.push(' ');
            }
            use std::fmt::Write;
            let _ = write!(env_str, "{}:{}", b.index, b.energy);
        }
        band_elem.push_attribute(("envelope", env_str.as_str()));
        writer.write_event(Event::Empty(band_elem))?;
    }

    writer.write_event(Event::Start(BytesStart::new("script")))?;
    writer.write_event(Event::Text(BytesText::new(&audio.decoder_js)))?;
    writer.write_event(Event::End(BytesEnd::new("script")))?;

    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}
