//! Integration tests for the Qwen-SVG parser and serializer.

use qwen_svg_core::{
    create_document, document_to_svg, parse_path_data, parse_qwen_svg, path_data_to_string,
    validate_document, CodeAudio, CodeImage, Color, CreateDocumentOptions, DocumentKind, Element,
    ElementId, ImageMetadata, Layer, Paint, PathCommand, PathData, QwenSvgDocument, Style, ViewBox,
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

    assert!(matches!(parsed.layers[0].elements[0], Element::Rect { .. }));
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
fn text_document_keeps_title_and_language_separate() {
    let document = create_document(&CreateDocumentOptions {
        kind: DocumentKind::Text,
        title: Some("Title".to_string()),
        description: Some("Description".to_string()),
        language: Some("pt-BR".to_string()),
        ..CreateDocumentOptions::default()
    });

    let QwenSvgDocument::Language(language) = document else {
        panic!("expected a language document");
    };
    assert_eq!(language.metadata.title.as_deref(), Some("Title"));
    assert_eq!(
        language.metadata.description.as_deref(),
        Some("Description")
    );
    assert_eq!(language.metadata.primary_language.as_deref(), Some("pt-BR"));
    assert_eq!(language.base_image.metadata.title.as_deref(), Some("Title"));
}

#[test]
fn layers_metadata_and_hidden_state_round_trip() {
    let image = CodeImage {
        width: 320.0,
        height: 200.0,
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: 200.0,
        },
        layers: vec![
            Layer {
                id: ElementId::new("hidden"),
                name: "Hidden & <layer>".to_string(),
                visible: false,
                locked: true,
                opacity: 0.5,
                elements: vec![Element::Circle {
                    id: ElementId::new("circle-1"),
                    cx: 10.0,
                    cy: 10.0,
                    r: 4.0,
                    style: Style::default(),
                }],
            },
            Layer {
                id: ElementId::new("visible"),
                name: "Visible".to_string(),
                visible: true,
                locked: false,
                opacity: 1.0,
                elements: vec![Element::Rect {
                    id: ElementId::new("rect-1"),
                    x: 1.0,
                    y: 2.0,
                    width: 30.0,
                    height: 40.0,
                    rx: None,
                    ry: None,
                    style: Style::default(),
                }],
            },
        ],
        metadata: ImageMetadata {
            title: Some("Title & <meta>".to_string()),
            description: Some("Description".to_string()),
            creator: Some("Creator".to_string()),
            created: Some("2026-01-01".to_string()),
            modified: Some("2026-01-02".to_string()),
        },
        ..CodeImage::default()
    };

    let svg = document_to_svg(&QwenSvgDocument::Image(image.clone()));
    assert!(svg.contains("data-qwen-layer=\"true\""));
    assert!(svg.contains("display=\"none\""));

    let parsed = parse_qwen_svg(&svg).expect("serialized image should parse");
    let QwenSvgDocument::Image(parsed) = parsed else {
        panic!("expected an image document");
    };
    assert_eq!(parsed.metadata, image.metadata);
    assert_eq!(parsed.layers, image.layers);

    // A second round-trip must not nest layer groups inside each other.
    let reparsed = parse_qwen_svg(&document_to_svg(&QwenSvgDocument::Image(parsed.clone())))
        .expect("re-serialized image should parse");
    let QwenSvgDocument::Image(reparsed) = reparsed else {
        panic!("expected an image document");
    };
    assert_eq!(reparsed.layers, parsed.layers);
}

#[test]
fn gradients_styles_and_percentage_lengths_round_trip() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0,0,200,100">
        <defs>
            <linearGradient id="grad" x1="0" y1="0" x2="1" y2="1" gradientUnits="userSpaceOnUse" spreadMethod="reflect" gradientTransform="translate(2,3) scale(2,2)">
                <stop offset="50%" style="stop-color: rgb(255,0,0); stop-opacity: 0.5"/>
                <stop offset="0.25" stop-color="#00ff00"/>
            </linearGradient>
        </defs>
        <rect id="r" width="50%" height="50%" fill="url(#grad)" stroke="blue" stroke-width="2" style="fill: red; stroke: green; stroke-dasharray: 4 2"/>
    </svg>"##;

    let parsed = parse_qwen_svg(svg).expect("SVG should parse");
    let QwenSvgDocument::Image(image) = &parsed else {
        panic!("expected an image document");
    };
    let gradient = image
        .defs
        .linear_gradients
        .get(&ElementId::new("grad"))
        .expect("gradient should be parsed");
    assert_eq!(
        gradient.gradient_units,
        qwen_svg_core::GradientUnits::UserSpaceOnUse
    );
    assert_eq!(gradient.spread_method, qwen_svg_core::SpreadMethod::Reflect);
    assert_eq!(
        gradient.gradient_transform.0,
        [2.0, 0.0, 0.0, 2.0, 2.0, 3.0]
    );
    assert_eq!(gradient.stops.len(), 2);
    assert_eq!(gradient.stops[0].offset, 0.5);
    assert_eq!(gradient.stops[0].color, Color::Rgb(255, 0, 0));
    assert_eq!(gradient.stops[0].opacity, 0.5);
    assert_eq!(gradient.stops[1].offset, 0.25);
    assert_eq!(gradient.stops[1].color, Color::Hex("#00ff00".to_string()));

    let Element::Rect {
        width,
        height,
        style,
        ..
    } = &image.layers[0].elements[0]
    else {
        panic!("expected a rectangle");
    };
    assert_eq!(*width, 100.0);
    assert_eq!(*height, 50.0);
    assert_eq!(style.fill, Paint::Color(Color::Named("red".to_string())));
    assert_eq!(
        style.stroke,
        Paint::Color(Color::Named("green".to_string()))
    );
    assert_eq!(style.stroke_width, 2.0);
    assert_eq!(style.stroke_dasharray, vec![4.0, 2.0]);

    let serialized = document_to_svg(&parsed);
    assert!(serialized.contains("gradientUnits=\"userSpaceOnUse\""));
    assert!(!serialized.contains("gradientUnits=\"userspaceonuse\""));
    let reparsed = parse_qwen_svg(&serialized).expect("round-trip SVG should parse");
    assert_eq!(reparsed, parsed);
}

#[test]
fn transform_lists_are_parsed_and_invalid_transforms_rejected() {
    let svg = r#"<svg width="100" height="100" viewBox="0 0 100 100">
        <rect id="r" width="10" height="10" transform="translate(10,20) rotate(90) scale(2)"/>
    </svg>"#;
    let parsed = parse_qwen_svg(svg).expect("transform list should parse");
    let QwenSvgDocument::Image(image) = parsed else {
        panic!("expected an image document");
    };
    let Element::Rect { style, .. } = &image.layers[0].elements[0] else {
        panic!("expected a rectangle");
    };
    let expected = [0.0, 2.0, -2.0, 0.0, 10.0, 20.0];
    for (actual, expected) in style.transform.0.iter().zip(expected) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    let invalid = r#"<svg width="100" height="100" viewBox="0 0 100 100">
        <rect id="r" width="10" height="10" transform="translate(10"/>
    </svg>"#;
    assert!(parse_qwen_svg(invalid).is_err());
}

#[test]
fn view_box_and_percentage_lengths_are_resolved() {
    let svg = r#"<svg width="50%" height="50%" viewBox="0, 0, 400, 200">
        <rect id="r" x="10%" y="20%" width="50%" height="25%"/>
    </svg>"#;
    let parsed = parse_qwen_svg(svg).expect("percentage lengths should parse");
    let QwenSvgDocument::Image(image) = parsed else {
        panic!("expected an image document");
    };
    assert_eq!(image.width, 200.0);
    assert_eq!(image.height, 100.0);
    let Element::Rect {
        x,
        y,
        width,
        height,
        ..
    } = &image.layers[0].elements[0]
    else {
        panic!("expected a rectangle");
    };
    assert_eq!((*x, *y, *width, *height), (40.0, 40.0, 200.0, 50.0));

    assert!(parse_qwen_svg(r#"<svg viewBox="0 0 10"><rect /></svg>"#).is_err());
    assert!(
        parse_qwen_svg(r#"<svg width="100" height="100"><rect width="not-a-length" /></svg>"#)
            .is_err()
    );
}

#[test]
fn path_data_supports_implicit_commands_compact_flags_and_mutation() {
    let path = parse_path_data("M0 0 10 10 20 20").expect("implicit lines should parse");
    assert_eq!(path.commands.len(), 3);
    assert!(matches!(
        path.commands[0],
        PathCommand::Move { x: 0.0, y: 0.0, .. }
    ));
    assert!(matches!(
        path.commands[1],
        PathCommand::Line {
            x: 10.0,
            y: 10.0,
            ..
        }
    ));
    assert!(matches!(
        path.commands[2],
        PathCommand::Line {
            x: 20.0,
            y: 20.0,
            ..
        }
    ));

    let arc = parse_path_data("M0 0 A10 10 0 0110 20").expect("compact arc flags should parse");
    assert!(matches!(
        arc.commands[1],
        PathCommand::Arc {
            rx: 10.0,
            ry: 10.0,
            x_axis_rotation: 0.0,
            large_arc: false,
            sweep: true,
            x: 10.0,
            y: 20.0,
            relative: false,
        }
    ));

    let numbers = parse_path_data("M0 0 L1e-2 .5e1 L1.2.3").expect("numbers should parse");
    assert!(
        matches!(numbers.commands[1], PathCommand::Line { x, y, .. } if (x - 0.01).abs() < 1e-6 && (y - 5.0).abs() < 1e-6)
    );
    assert!(
        matches!(numbers.commands[2], PathCommand::Line { x, y, .. } if (x - 1.2).abs() < 1e-6 && (y - 0.3).abs() < 1e-6)
    );

    assert!(parse_path_data("M0 0 L1e 2").is_err());
    assert!(parse_path_data("M0 0 A10 10 0 21 10 20").is_err());

    let mut mutated = parse_path_data("M 0 0 L 10 10").expect("path should parse");
    mutated.commands[1] = PathCommand::Line {
        x: 20.0,
        y: 30.0,
        relative: false,
    };
    let serialized = path_data_to_string(&mutated);
    assert!(serialized.contains("20 30"));
    assert!(!serialized.contains("10 10"));
}

#[test]
fn strict_validation_detects_duplicates_references_and_animation_targets() {
    let svg = r##"<svg width="100" height="100" viewBox="0 0 100 100">
        <defs>
            <linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient>
        </defs>
        <rect id="dup" fill="url(#g)"/>
        <circle id="dup" cx="5" cy="5" r="2" clip-path="url(#missing)"/>
        <use id="u" href="#nope"/>
    </svg>"##;
    let document = parse_qwen_svg(svg).expect("SVG should parse");
    assert!(validate_document(&document, false).is_valid());
    let report = validate_document(&document, true);
    assert!(!report.is_valid());
    assert!(report
        .errors
        .iter()
        .any(|error| error.contains("duplicate element id 'dup'")));
    assert!(report
        .errors
        .iter()
        .any(|error| error.contains("unresolved reference '#missing'")));
    assert!(report
        .errors
        .iter()
        .any(|error| error.contains("references unknown id 'nope'")));

    let video_svg = r##"<svg data-qwen-code-video="true" width="100" height="100" viewBox="0 0 100 100" data-qwen-fps="30" data-qwen-duration="5">
        <g id="layer-1" data-qwen-layer="true" data-qwen-layer-name="Main">
            <rect id="r" width="10" height="10"/>
        </g>
        <animate id="a" href="#missing" attributeName="opacity" from="0" to="1" dur="1s"/>
    </svg>"##;
    let video = parse_qwen_svg(video_svg).expect("video should parse");
    assert!(validate_document(&video, false).is_valid());
    let report = validate_document(&video, true);
    assert!(!report.is_valid());
    assert!(report
        .errors
        .iter()
        .any(|error| error.contains("targets unknown element 'missing'")));
}

#[test]
fn video_round_trip_preserves_timeline_animations_and_keyframes() {
    use qwen_svg_core::{
        AnimatedAttribute, Animation, AnimationTiming, AnimationValues, CodeVideo, EasingFunction,
        FillMode, Keyframe, KeyframeRule, PlaybackDirection, RepeatCount, StepPosition, Timeline,
        VideoMetadata,
    };
    use std::collections::HashMap;

    let base_image = CodeImage {
        width: 200.0,
        height: 100.0,
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        },
        layers: vec![Layer {
            id: ElementId::new("layer-1"),
            name: "Main".to_string(),
            visible: true,
            locked: false,
            opacity: 1.0,
            elements: vec![Element::Rect {
                id: ElementId::new("rect-1"),
                x: 0.0,
                y: 0.0,
                width: 20.0,
                height: 20.0,
                rx: None,
                ry: None,
                style: Style::default(),
            }],
        }],
        metadata: ImageMetadata {
            title: Some("Video".to_string()),
            description: Some("Clip".to_string()),
            ..ImageMetadata::default()
        },
        ..CodeImage::default()
    };
    let mut properties = HashMap::new();
    properties.insert("opacity".to_string(), "0".to_string());
    properties.insert("fill".to_string(), "red".to_string());
    let video = CodeVideo {
        base_image,
        animations: vec![
            Animation {
                id: ElementId::new("anim-1"),
                target: ElementId::new("rect-1"),
                attribute: AnimatedAttribute::Opacity,
                values: AnimationValues::FromTo {
                    from: "0".to_string(),
                    to: "1".to_string(),
                },
                timing: AnimationTiming {
                    begin: 0.5,
                    dur: 2.0,
                    end: Some(3.0),
                    repeat_count: RepeatCount::Count(2),
                    fill: FillMode::Forwards,
                    easing: EasingFunction::EaseInOut,
                    direction: PlaybackDirection::Alternate,
                },
            },
            Animation {
                id: ElementId::new("anim-2"),
                target: ElementId::new("rect-1"),
                attribute: AnimatedAttribute::Custom("data-x".to_string()),
                values: AnimationValues::Values {
                    values: vec!["a".to_string(), "b".to_string()],
                },
                timing: AnimationTiming {
                    begin: 0.0,
                    dur: 1.0,
                    end: None,
                    repeat_count: RepeatCount::Indefinite,
                    fill: FillMode::Remove,
                    easing: EasingFunction::Steps(3, StepPosition::JumpStart),
                    direction: PlaybackDirection::Reverse,
                },
            },
            Animation {
                id: ElementId::new("anim-3"),
                target: ElementId::new("rect-1"),
                attribute: AnimatedAttribute::Transform,
                values: AnimationValues::Keyframes {
                    keyframes_ref: "kf".to_string(),
                },
                timing: AnimationTiming {
                    begin: 0.0,
                    dur: 1.0,
                    end: None,
                    repeat_count: RepeatCount::Count(1),
                    fill: FillMode::Both,
                    easing: EasingFunction::CubicBezier(0.1, 0.2, 0.3, 1.0),
                    direction: PlaybackDirection::AlternateReverse,
                },
            },
        ],
        keyframes: vec![KeyframeRule {
            name: "kf".to_string(),
            keyframes: vec![
                Keyframe {
                    offset: 0.0,
                    values: properties.clone(),
                    easing: Some(EasingFunction::Ease),
                },
                Keyframe {
                    offset: 1.0,
                    values: HashMap::new(),
                    easing: None,
                },
            ],
        }],
        timeline: Timeline {
            fps: 24,
            duration: 4.5,
            current_time: 1.25,
        },
        metadata: VideoMetadata {
            title: Some("Video".to_string()),
            description: Some("Clip".to_string()),
            loop_video: true,
            autoplay: true,
        },
    };

    let svg = document_to_svg(&QwenSvgDocument::Video(video.clone()));
    let parsed = parse_qwen_svg(&svg).expect("video round-trip should parse");
    let QwenSvgDocument::Video(parsed) = parsed else {
        panic!("expected a video document");
    };
    assert_eq!(parsed, video);
}

#[test]
fn language_round_trip_preserves_text_glyphs_and_fonts() {
    use qwen_svg_core::{
        CodeLanguage, FontFace, FontSource, FontStretch, FontStyle, FontWeight, GlyphPath,
        LanguageMetadata, TextAlign, TextDirection, TextElement, TextLayout, VerticalAlign,
        WritingMode,
    };

    let ink = PathData {
        commands: vec![
            PathCommand::Move {
                x: 0.0,
                y: 0.0,
                relative: false,
            },
            PathCommand::Line {
                x: 10.0,
                y: 10.0,
                relative: false,
            },
        ],
        raw: None,
    };
    let language = CodeLanguage {
        base_image: CodeImage {
            width: 256.0,
            height: 128.0,
            view_box: ViewBox {
                x: 0.0,
                y: 0.0,
                width: 256.0,
                height: 128.0,
            },
            metadata: ImageMetadata {
                title: Some("Text".to_string()),
                description: Some("Layout".to_string()),
                ..ImageMetadata::default()
            },
            ..CodeImage::default()
        },
        text_elements: vec![TextElement {
            id: ElementId::new("text-1"),
            content: "Olá <mundo> & cia".to_string(),
            language: Some("pt-BR".to_string()),
            direction: TextDirection::Rtl,
            writing_mode: WritingMode::VerticalRl,
            layout: TextLayout {
                x: 12.0,
                y: 24.0,
                width: Some(200.0),
                height: Some(80.0),
                line_height: 1.5,
                letter_spacing: 0.25,
                word_spacing: 1.0,
                text_align: TextAlign::Center,
                vertical_align: VerticalAlign::TextBottom,
            },
            style: Style::default(),
        }],
        glyph_paths: vec![GlyphPath {
            id: ElementId::new("glyph-1"),
            char: "ع".to_string(),
            unicode: 0x0639,
            ink_path: ink.clone(),
            median_path: Some(ink),
            advance_width: 14.5,
            advance_height: 20.0,
            bounds: ViewBox {
                x: 1.0,
                y: 2.0,
                width: 10.0,
                height: 12.0,
            },
        }],
        font_faces: vec![
            FontFace {
                id: ElementId::new("font-1"),
                family: "Local Font".to_string(),
                weight: FontWeight::SemiBold,
                style: FontStyle::Italic,
                stretch: FontStretch::Condensed,
                src: FontSource::Local {
                    name: "Local Font".to_string(),
                },
                unicode_range: Some("U+0600-06FF".to_string()),
            },
            FontFace {
                id: ElementId::new("font-2"),
                family: "Web Font".to_string(),
                weight: FontWeight::Weight(600),
                style: FontStyle::Oblique,
                stretch: FontStretch::Expanded,
                src: FontSource::Url {
                    url: "https://example.com/font.woff2?a=1&b=2".to_string(),
                    format: Some("woff2".to_string()),
                },
                unicode_range: None,
            },
            FontFace {
                id: ElementId::new("font-3"),
                family: "Embedded".to_string(),
                weight: FontWeight::Bold,
                style: FontStyle::Normal,
                stretch: FontStretch::Normal,
                src: FontSource::Data {
                    data: vec![0, 1, 2, 255],
                    format: "truetype".to_string(),
                },
                unicode_range: None,
            },
        ],
        metadata: LanguageMetadata {
            primary_language: Some("ar".to_string()),
            languages: vec!["ar".to_string(), "en".to_string()],
            has_calligraphy: true,
            title: Some("Text".to_string()),
            description: Some("Layout".to_string()),
        },
    };

    let svg = document_to_svg(&QwenSvgDocument::Language(language.clone()));
    assert!(svg.contains("data-qwen-primary-language=\"ar\""));
    let parsed = parse_qwen_svg(&svg).expect("language round-trip should parse");
    let QwenSvgDocument::Language(parsed) = parsed else {
        panic!("expected a language document");
    };
    assert_eq!(parsed.metadata, language.metadata);
    assert_eq!(parsed.text_elements, language.text_elements);
    assert_eq!(parsed.font_faces, language.font_faces);
    assert_eq!(parsed.glyph_paths.len(), 1);
    let parsed_glyph = &parsed.glyph_paths[0];
    let original_glyph = &language.glyph_paths[0];
    assert_eq!(parsed_glyph.id, original_glyph.id);
    assert_eq!(parsed_glyph.char, original_glyph.char);
    assert_eq!(parsed_glyph.unicode, original_glyph.unicode);
    assert_eq!(
        parsed_glyph.ink_path.commands,
        original_glyph.ink_path.commands
    );
    assert_eq!(
        parsed_glyph.median_path.as_ref().map(|path| &path.commands),
        original_glyph
            .median_path
            .as_ref()
            .map(|path| &path.commands)
    );
    assert_eq!(parsed_glyph.bounds, original_glyph.bounds);
}

#[test]
fn audio_round_trip_preserves_metadata_windows_and_script() {
    use qwen_svg_core::{AudioMetadata, BandBin, BandWindow, CosineBin, CosineWindow};

    let audio = CodeAudio {
        sample_rate: 48_000,
        window_ms: 32.0,
        hop_ms: 16.0,
        cosines: vec![CosineWindow {
            at_seconds: 0.25,
            gain_offset_db: -3.0,
            bins: vec![
                CosineBin {
                    index: 4,
                    coefficient: 1200,
                },
                CosineBin {
                    index: 8,
                    coefficient: -400,
                },
            ],
        }],
        bands: vec![BandWindow {
            at_seconds: 0.5,
            gain_db: -6.0,
            envelope: vec![BandBin {
                index: 2,
                energy: 0.75,
            }],
        }],
        decoder_js: "if (a < b && c > d) { return \"ok\"; }".to_string(),
        metadata: AudioMetadata {
            title: Some("Audio".to_string()),
            description: Some("Tone".to_string()),
            artist: Some("Artist".to_string()),
            duration: Some(1.5),
            channels: 2,
            bit_depth: 16,
        },
    };

    let svg = document_to_svg(&QwenSvgDocument::Audio(audio.clone()));
    let parsed = parse_qwen_svg(&svg).expect("audio round-trip should parse");
    let QwenSvgDocument::Audio(parsed) = parsed else {
        panic!("expected an audio document");
    };
    assert_eq!(parsed, audio);
}

#[test]
fn document_kind_names_are_lowercase() {
    assert_eq!(
        create_document(&CreateDocumentOptions::default()).kind_name(),
        "image"
    );
    assert_eq!(
        create_document(&CreateDocumentOptions {
            kind: DocumentKind::Text,
            ..CreateDocumentOptions::default()
        })
        .kind_name(),
        "language"
    );
}

#[test]
fn parser_rejects_non_svg_root() {
    let error = parse_qwen_svg("<html><body /></html>").expect_err("HTML should be rejected");
    assert!(error.to_string().contains("Root element must be <svg>"));
}
