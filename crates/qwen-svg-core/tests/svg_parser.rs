//! Integration tests for the Qwen-SVG parser and serializer.

use qwen_svg_core::{
    create_document, document_to_svg, parse_path_data, parse_qwen_svg, CodeAudio, CodeImage,
    CreateDocumentOptions, DocumentKind, Element, ElementId, PathCommand, QwenSvgDocument, Style,
    ViewBox,
};

#[test]
fn image_round_trip_preserves_canvas_and_shape() {
    let mut image = CodeImage {
        width: 320.0,
        height: 240.0,
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: 240.0,
        },
        ..CodeImage::default()
    };
    image.layers[0].elements.push(Element::Rect {
        id: ElementId::new("rect-1"),
        x: 10.0,
        y: 20.0,
        width: 100.0,
        height: 50.0,
        rx: None,
        ry: None,
        style: Style::default(),
    });

    let svg = document_to_svg(&QwenSvgDocument::Image(image));
    assert!(svg.contains("data-qwen-code-image=\"true\""));
    assert!(svg.contains("id=\"rect-1\""));

    let parsed = parse_qwen_svg(&svg).expect("serialized image should parse");
    let QwenSvgDocument::Image(parsed) = parsed else {
        panic!("expected an image document");
    };

    assert_eq!(parsed.width, 320.0);
    assert_eq!(parsed.height, 240.0);
    assert_eq!(parsed.view_box.width, 320.0);
    assert_eq!(parsed.layers.len(), 1);

    let Element::Group { children, .. } = &parsed.layers[0].elements[0] else {
        panic!("expected the serialized layer to be parsed as a group");
    };
    assert!(matches!(children[0], Element::Rect { .. }));
}

#[test]
fn modality_markers_survive_serialization() {
    let video = create_document(&CreateDocumentOptions {
        kind: DocumentKind::Video,
        width: 640,
        height: 360,
        ..CreateDocumentOptions::default()
    });
    let video_svg = document_to_svg(&video);
    assert!(video_svg.contains("data-qwen-code-video=\"true\""));
    assert!(matches!(
        parse_qwen_svg(&video_svg).expect("video should parse"),
        QwenSvgDocument::Video(_)
    ));

    let language = create_document(&CreateDocumentOptions {
        kind: DocumentKind::Text,
        ..CreateDocumentOptions::default()
    });
    let language_svg = document_to_svg(&language);
    assert!(language_svg.contains("data-qwen-code-language=\"true\""));
    assert!(matches!(
        parse_qwen_svg(&language_svg).expect("language document should parse"),
        QwenSvgDocument::Language(_)
    ));
}

#[test]
fn multimodal_round_trip_preserves_modalities() {
    let audio = CodeAudio {
        sample_rate: 24_000,
        window_ms: 48.0,
        hop_ms: 24.0,
        ..CodeAudio::default()
    };

    let document = QwenSvgDocument::MultiModal {
        images: vec![CodeImage::default()],
        videos: vec![],
        languages: vec![],
        audios: vec![audio],
    };

    let svg = document_to_svg(&document);
    assert!(svg.contains("data-qwen-code-multimodal=\"true\""));

    let parsed = parse_qwen_svg(&svg).expect("multimodal document should parse");
    let QwenSvgDocument::MultiModal {
        images,
        videos,
        languages,
        audios,
    } = parsed
    else {
        panic!("expected a multimodal document");
    };

    assert_eq!(images.len(), 1);
    assert_eq!(videos.len(), 0);
    assert_eq!(languages.len(), 0);
    assert_eq!(audios.len(), 1);
    assert_eq!(audios[0].sample_rate, 24_000);
    assert_eq!(audios[0].window_ms, 48.0);
    assert_eq!(audios[0].hop_ms, 24.0);
}

#[test]
fn path_data_parses_structured_commands() {
    let path = parse_path_data("M 10 20 L 30 40 Z").expect("path should parse");

    assert_eq!(path.commands.len(), 3);
    assert!(matches!(
        path.commands[0],
        PathCommand::Move {
            x: 10.0,
            y: 20.0,
            relative: false
        }
    ));
    assert!(matches!(
        path.commands[1],
        PathCommand::Line {
            x: 30.0,
            y: 40.0,
            relative: false
        }
    ));
    assert!(matches!(path.commands[2], PathCommand::Close));
}

#[test]
fn path_data_accepts_implicit_separators_and_exponents() {
    let path = parse_path_data("M10-20L1.5e2 3").expect("path should parse");

    assert!(matches!(
        path.commands[0],
        PathCommand::Move {
            x: 10.0,
            y: -20.0,
            relative: false
        }
    ));
    assert!(matches!(
        path.commands[1],
        PathCommand::Line {
            x: 150.0,
            y: 3.0,
            relative: false
        }
    ));
}

#[test]
fn transparent_newtypes_keep_their_json_representation() {
    let transform = qwen_svg_core::Transform::identity();
    assert_eq!(
        serde_json::to_value(transform).expect("transform should serialize"),
        serde_json::json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    );

    let id = ElementId::new("shape-1");
    assert_eq!(
        serde_json::to_value(&id).expect("element id should serialize"),
        serde_json::json!("shape-1")
    );
    assert_eq!(
        serde_json::from_value::<ElementId>(serde_json::json!("shape-1"))
            .expect("element id should deserialize"),
        id
    );
}

#[test]
fn parser_rejects_non_svg_root() {
    let error = parse_qwen_svg("<html><body /></html>").expect_err("HTML should be rejected");
    assert!(error.to_string().contains("Root element must be <svg>"));
}
