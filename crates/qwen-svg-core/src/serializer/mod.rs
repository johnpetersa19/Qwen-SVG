//! SVG serialization: `QwenSvgDocument` to SVG text.

use crate::types::*;
use quick_xml::events::Event;
use quick_xml::Writer;
use std::io::Cursor;

mod audio;
mod common;
mod defs;
mod language;
mod multimodal;
mod video;

use self::audio::write_code_audio;
use self::common::write_code_image;
use self::language::write_code_language;
use self::multimodal::write_multimodal;
use self::video::write_code_video;

pub fn document_to_svg(doc: &QwenSvgDocument) -> String {
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    writer
        .write_event(Event::Decl(quick_xml::events::BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            None,
        )))
        .unwrap();

    match doc {
        QwenSvgDocument::Image(img) => write_code_image(&mut writer, img),
        QwenSvgDocument::Video(vid) => write_code_video(&mut writer, vid),
        QwenSvgDocument::Language(lang) => write_code_language(&mut writer, lang),
        QwenSvgDocument::Audio(audio) => write_code_audio(&mut writer, audio),
        QwenSvgDocument::MultiModal { .. } => write_multimodal(&mut writer, doc),
    }
    .unwrap();

    String::from_utf8(writer.into_inner().into_inner()).unwrap()
}
