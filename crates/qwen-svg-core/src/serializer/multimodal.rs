//! Multimodal document serialization.

use crate::types::*;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Writer;

use super::audio::write_code_audio;
use super::common::write_code_image;
use super::language::write_code_language;
use super::video::write_code_video;

pub(crate) fn write_multimodal<W: std::io::Write>(
    writer: &mut Writer<W>,
    doc: &QwenSvgDocument,
) -> quick_xml::Result<()> {
    let mut svg = BytesStart::new("svg");
    svg.push_attribute(("xmlns", "http://www.w3.org/2000/svg"));
    svg.push_attribute(("data-qwen-code-multimodal", "true"));
    writer.write_event(Event::Start(svg))?;

    if let QwenSvgDocument::MultiModal {
        images,
        videos,
        languages,
        audios,
    } = doc
    {
        for image in images {
            write_code_image(writer, image)?;
        }
        for video in videos {
            write_code_video(writer, video)?;
        }
        for language in languages {
            write_code_language(writer, language)?;
        }
        for audio in audios {
            write_code_audio(writer, audio)?;
        }
    }

    writer.write_event(Event::End(BytesEnd::new("svg")))?;
    Ok(())
}
