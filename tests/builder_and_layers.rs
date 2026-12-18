use rmscene::*;
use std::collections::HashSet;

fn simple_line(tool: PenTool, color: PenColor, x0: f32, y0: f32, x1: f32, y1: f32) -> Line {
    Line {
        tool,
        color,
        thickness_scale: 1.5,
        starting_length: 0.0,
        points: vec![
            Point {
                x: x0,
                y: y0,
                speed: 40,
                direction: 32,
                width: 12,
                pressure: 200,
            },
            Point {
                x: x1,
                y: y1,
                speed: 44,
                direction: 36,
                width: 12,
                pressure: 210,
            },
        ],
        ..Line::default()
    }
}

fn assert_unique_item_ids(scene: &Scene) {
    let mut ids = HashSet::new();
    for block in &scene.blocks {
        match &block.data {
            BlockData::Group(g) => {
                assert!(
                    ids.insert(g.item.item_id),
                    "duplicate GroupItem CRDT ID {}",
                    g.item.item_id
                );
            }
            BlockData::Line(l) => {
                assert!(
                    ids.insert(l.item.item_id),
                    "duplicate LineItem CRDT ID {}",
                    l.item.item_id
                );
            }
            _ => {}
        }
    }
}

#[test]
fn scene_builder_roundtrips_through_data_writer_and_parse() {
    let custom_uuid = [0x11u8; 16];
    let unknown_block = Block::new(BlockData::Unknown {
        block_type: 7,
        bytes: vec![0xca, 0xfe, 0xba, 0xbe],
    });

    let build_scene = || {
        let mut builder = SceneBuilder::new()
            .author_uuid(custom_uuid)
            .extra_author(2, vec![0x22; 16])
            .is_device(true)
            .page_info(PageInfo {
                loads_count: 3,
                merges_count: 1,
                text_chars_count: 0,
                text_lines_count: 0,
                type_folio_use_count: Some(0),
            })
            .background_visible(false)
            .root_document_visible(true)
            .extra_block(unknown_block.clone());

        let mut layer1 = builder.add_layer("Layer 1");
        let l1_id = layer1.node_id();
        let l1_gid = layer1.group_item_id();
        let s1 = layer1.push_line(simple_line(
            PenTool::BALLPOINT,
            PenColor::BLACK,
            10.0,
            20.0,
            50.0,
            60.0,
        ));
        let s2 = layer1.push_line_with_extra(
            simple_line(PenTool::FINELINER, PenColor::BLUE, 60.0, 20.0, 90.0, 60.0),
            vec![0xaa, 0xbb],
        );
        layer1.extend_lines([simple_line(
            PenTool::PENCIL,
            PenColor::GRAY,
            100.0,
            20.0,
            120.0,
            60.0,
        )]);
        assert!(l1_id < l1_gid);
        assert!(l1_gid < s1);
        assert!(s1 < s2);

        let scene = builder
            .with_layer("Draft", |layer| {
                layer
                    .label("Sketch 日本語")
                    .visible(false)
                    .active()
                    .line(simple_line(
                        PenTool::MARKER,
                        PenColor::RED,
                        5.0,
                        5.0,
                        25.0,
                        25.0,
                    ))
                    .line_with_extra(
                        simple_line(PenTool::CALLIGRAPHY, PenColor::GREEN, 30.0, 5.0, 50.0, 25.0),
                        vec![0x01, 0x02],
                    );
            })
            .build();
        (scene, l1_id, l1_gid, s1, s2)
    };

    let (scene, l1_id, l1_gid, s1, s2) = build_scene();
    let (scene2, _, _, _, _) = build_scene();

    // Builder output is deterministic.
    let mut writer = DataWriter::new(Vec::new());
    writer.write_scene(&scene).unwrap();
    let bytes = writer.into_inner();
    assert_eq!(bytes, scene2.to_bytes().unwrap());

    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.to_bytes().unwrap(), bytes);
    assert_unique_item_ids(&parsed);

    // Verify AuthorIds, MigrationInfo, PageInfo, SceneInfo, root group, and layers.
    let authors = parsed
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Authors(a) => Some(a),
            _ => None,
        })
        .expect("Authors block");
    assert_eq!(authors.len(), 2);
    assert_eq!(authors[0].id, 1);
    assert_eq!(authors[0].uuid, custom_uuid);
    assert_eq!(authors[1].id, 2);

    let migration = parsed
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Migration(m) => Some(m),
            _ => None,
        })
        .expect("Migration block");
    assert_eq!(migration.migration_id, CrdtId::new(1, 1));
    assert!(migration.is_device);
    assert_eq!(migration.unknown, Some(false));

    let scene_info = parsed
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::SceneInfo(s) => Some(s),
            _ => None,
        })
        .expect("SceneInfo block");
    assert!(!scene_info.background_visible.value);
    assert!(scene_info.root_document_visible.value);

    // Root Node present with ROOT_NODE_ID.
    assert!(
        parsed
            .blocks
            .iter()
            .any(|b| matches!(&b.data, BlockData::Node(g) if g.node_id == ROOT_NODE_ID))
    );

    // Non-ASCII layer name clears value_is_ascii flag.
    let sketch_node = parsed
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Node(g) if g.label.value == "Sketch 日本語" => Some(g),
            _ => None,
        })
        .expect("Sketch node");
    assert!(!sketch_node.label.value_is_ascii);
    assert!(!sketch_node.visible.value);
    assert_eq!(scene_info.current_layer.value, sketch_node.node_id);

    // GroupItems are monotonically linked via left_id / right_id under ROOT_NODE_ID.
    let group_items: Vec<&GroupItem> = parsed
        .blocks
        .iter()
        .filter_map(|b| match &b.data {
            BlockData::Group(g) => Some(g),
            _ => None,
        })
        .collect();
    assert_eq!(group_items.len(), 2);
    assert_eq!(group_items[0].parent_id, ROOT_NODE_ID);
    assert_eq!(group_items[0].item.item_id, l1_gid);
    assert_eq!(group_items[0].item.left_id, END_MARKER);
    assert_eq!(group_items[0].item.right_id, END_MARKER);
    assert_eq!(group_items[0].item.value, Some(l1_id));
    assert_eq!(group_items[1].parent_id, ROOT_NODE_ID);
    assert_eq!(group_items[1].item.left_id, l1_gid);
    assert_eq!(group_items[1].item.right_id, END_MARKER);
    assert!(group_items[0].item.item_id < group_items[1].item.item_id);

    // LineItems in Layer 1 are monotonically linked via left_id / right_id.
    let l1_lines = parsed.layer_line_items(l1_id);
    assert_eq!(l1_lines.len(), 3);
    assert_eq!(l1_lines[0].item.item_id, s1);
    assert_eq!(l1_lines[0].item.left_id, END_MARKER);
    assert_eq!(l1_lines[0].item.right_id, END_MARKER);
    assert_eq!(l1_lines[1].item.item_id, s2);
    assert_eq!(l1_lines[1].item.left_id, s1);
    assert_eq!(l1_lines[1].item.right_id, END_MARKER);
    assert_eq!(l1_lines[1].extra_value_data, vec![0xaa, 0xbb]);
    assert_eq!(l1_lines[2].item.left_id, s2);
    assert_eq!(l1_lines[2].item.right_id, END_MARKER);

    // Extra unknown block preserved.
    assert!(parsed.blocks.iter().any(|b| matches!(
        &b.data,
        BlockData::Unknown { block_type: 7, bytes } if bytes == &[0xca, 0xfe, 0xba, 0xbe]
    )));

    // Author ID 0 avoids colliding with END_MARKER (0, 0) and ROOT_NODE_ID (0, 1).
    let zero_author_scene = SceneBuilder::with_author(0, DEFAULT_AUTHOR_UUID)
        .active_layer(ROOT_NODE_ID)
        .with_layer("Zero", |l| {
            l.line(simple_line(
                PenTool::FINELINER,
                PenColor::BLACK,
                0.0,
                0.0,
                10.0,
                10.0,
            ));
        })
        .build();
    let z_layers = zero_author_scene.layers();
    assert_eq!(z_layers.len(), 1);
    assert_ne!(z_layers[0].node_id, END_MARKER);
    assert_ne!(z_layers[0].node_id, ROOT_NODE_ID);
    assert_eq!(SceneBuilder::default().build().layers().len(), 0);
}

#[test]
fn pen_tool_and_pen_color_named_constants_cover_all_variants() {
    assert_eq!(CrdtId::ZERO, END_MARKER);
    assert_eq!(CrdtId::ROOT, ROOT_NODE_ID);
    assert_eq!(CrdtId::new(2, 9), CrdtId { part1: 2, part2: 9 });

    let colors = [
        (PenColor::BLACK, 0, "Black"),
        (PenColor::GRAY, 1, "Gray"),
        (PenColor::WHITE, 2, "White"),
        (PenColor::YELLOW, 3, "Yellow"),
        (PenColor::GREEN, 4, "Green"),
        (PenColor::PINK, 5, "Pink"),
        (PenColor::BLUE, 6, "Blue"),
        (PenColor::RED, 7, "Red"),
        (PenColor::GRAY_OVERLAP, 8, "GrayOverlap"),
        (PenColor::HIGHLIGHT, 9, "Highlight"),
        (PenColor::GREEN_2, 10, "Green2"),
        (PenColor::CYAN, 11, "Cyan"),
        (PenColor::MAGENTA, 12, "Magenta"),
        (PenColor::YELLOW_2, 13, "Yellow2"),
    ];
    for (c, raw, label) in colors {
        assert_eq!(c, PenColor::new(raw));
        assert_eq!(c.id(), raw);
        assert_eq!(c.to_string(), label);
    }

    let tools = [
        (PenTool::PAINTBRUSH_1, 0, PenKind::Paintbrush, false),
        (PenTool::PENCIL_1, 1, PenKind::Pencil, false),
        (PenTool::BALLPOINT_1, 2, PenKind::Ballpoint, false),
        (PenTool::MARKER_1, 3, PenKind::Marker, false),
        (PenTool::FINELINER_1, 4, PenKind::Fineliner, false),
        (PenTool::HIGHLIGHTER_1, 5, PenKind::Highlighter, true),
        (PenTool::ERASER, 6, PenKind::Eraser, false),
        (
            PenTool::MECHANICAL_PENCIL_1,
            7,
            PenKind::MechanicalPencil,
            false,
        ),
        (PenTool::ERASER_AREA, 8, PenKind::EraserArea, false),
        (PenTool::PAINTBRUSH_2, 12, PenKind::Paintbrush, false),
        (
            PenTool::MECHANICAL_PENCIL_2,
            13,
            PenKind::MechanicalPencil,
            false,
        ),
        (PenTool::PENCIL_2, 14, PenKind::Pencil, false),
        (PenTool::BALLPOINT_2, 15, PenKind::Ballpoint, false),
        (PenTool::MARKER_2, 16, PenKind::Marker, false),
        (PenTool::FINELINER_2, 17, PenKind::Fineliner, false),
        (PenTool::HIGHLIGHTER_2, 18, PenKind::Highlighter, true),
        (PenTool::CALLIGRAPHY, 21, PenKind::Calligraphy, false),
        (PenTool::SHADER, 23, PenKind::Shader, true),
    ];
    for (tool, raw, kind, is_hl) in tools {
        assert_eq!(tool, PenTool::new(raw));
        assert_eq!(tool.id(), raw);
        assert_eq!(tool.is_highlighter(), is_hl);
        assert_eq!(Pen::new(tool, PenColor::BLACK, 1.0).kind, kind);
    }
    assert_eq!(PenTool::PAINTBRUSH, PenTool::PAINTBRUSH_2);
    assert_eq!(PenTool::MECHANICAL_PENCIL, PenTool::MECHANICAL_PENCIL_2);
    assert_eq!(PenTool::PENCIL, PenTool::PENCIL_2);
    assert_eq!(PenTool::BALLPOINT, PenTool::BALLPOINT_2);
    assert_eq!(PenTool::MARKER, PenTool::MARKER_2);
    assert_eq!(PenTool::FINELINER, PenTool::FINELINER_2);
    assert_eq!(PenTool::HIGHLIGHTER, PenTool::HIGHLIGHTER_2);
}

#[test]
fn paper_pro_rgba_extension_roundtrips_symmetrically() {
    // Raw byte layout: [0x84, 0x01, B, G, R, A].
    assert_eq!(
        encode_highlighter_rgba(0x11, 0x22, 0x33, 0x80),
        [0x84, 0x01, 0x33, 0x22, 0x11, 0x80]
    );

    // Every intermediate alpha 1..=254 round-trips losslessly through Color.
    for a in 1u8..=254 {
        let color = Color::rgba(242, 158, 255, f64::from(a) / 255.0);
        let encoded = encode_highlighter_color(color);
        assert_eq!(encoded, [0x84, 0x01, 255, 158, 242, a]);
        let decoded = extract_highlighter_color(&encoded, DEFAULT_HIGHLIGHTER_COLOR);
        assert_eq!((decoded.r, decoded.g, decoded.b), (242, 158, 255));
        assert!((decoded.alpha - f64::from(a) / 255.0).abs() < 1e-12);
    }

    // Non-positive, NaN, and >= 1.0 alpha map to fallback-selecting 0 or 255.
    assert_eq!(
        encode_highlighter_color(Color::new(10, 20, 30)),
        [0x84, 0x01, 30, 20, 10, 0]
    );
    assert_eq!(
        encode_highlighter_color(Color::rgba(10, 20, 30, f64::NAN)),
        [0x84, 0x01, 30, 20, 10, 0]
    );
    assert_eq!(
        encode_highlighter_color(Color::rgba(10, 20, 30, 1.0)),
        [0x84, 0x01, 30, 20, 10, 255]
    );

    // Updating extra_value_data in place preserves surrounding unknown bytes and repairs truncated tags.
    let mut item = LineItem {
        extra_value_data: vec![0xaa, 0x84, 0x01, 1, 2, 3, 4, 0xbb],
        ..LineItem::default()
    };
    item.set_highlighter_rgba(100, 150, 200, 128);
    assert_eq!(
        item.extra_value_data,
        vec![0xaa, 0x84, 0x01, 200, 150, 100, 128, 0xbb]
    );
    let extracted = item.highlighter_color(DEFAULT_HIGHLIGHTER_COLOR);
    assert_eq!((extracted.r, extracted.g, extracted.b), (100, 150, 200));

    // Truncated trailing tag gets replaced cleanly instead of leaving a broken first tag.
    let mut truncated = LineItem {
        extra_value_data: vec![0x99, 0x84, 0x01, 0x55],
        ..LineItem::default()
    };
    truncated.set_highlighter_color(Color::rgba(12, 34, 56, 0.5));
    assert_eq!(
        truncated.extra_value_data,
        vec![0x99, 0x84, 0x01, 56, 34, 12, 128]
    );

    // Full binary round-trip: SceneBuilder -> write_scene -> parse -> extract_highlighter_color + SVG.
    let scene = SceneBuilder::new()
        .with_layer("Highlights", |layer| {
            layer
                .line_with_rgba(
                    simple_line(
                        PenTool::HIGHLIGHTER,
                        PenColor::HIGHLIGHT,
                        10.0,
                        10.0,
                        90.0,
                        10.0,
                    ),
                    242,
                    158,
                    255,
                    128,
                )
                .line_with_color(
                    simple_line(PenTool::SHADER, PenColor::HIGHLIGHT, 10.0, 30.0, 90.0, 30.0),
                    Color::rgba(139, 208, 229, 0.0),
                );
            let _ = layer.push_line_with_rgba(
                simple_line(
                    PenTool::HIGHLIGHTER,
                    PenColor::HIGHLIGHT,
                    10.0,
                    50.0,
                    90.0,
                    50.0,
                ),
                161,
                216,
                125,
                255,
            );
            let _ = layer.push_line_with_color(
                simple_line(
                    PenTool::HIGHLIGHTER,
                    PenColor::HIGHLIGHT,
                    10.0,
                    70.0,
                    90.0,
                    70.0,
                ),
                Color::rgba(255, 192, 203, 0.25),
            );
        })
        .build();

    let mut writer = DataWriter::new(Vec::new());
    writer.write_scene(&scene).unwrap();
    let parsed = parse(&writer.into_inner()).unwrap();
    let hl_items: Vec<&LineItem> = parsed.line_items().collect();
    assert_eq!(hl_items.len(), 4);

    let c0 = extract_highlighter_color(&hl_items[0].extra_value_data, DEFAULT_HIGHLIGHTER_COLOR);
    assert_eq!((c0.r, c0.g, c0.b), (242, 158, 255));
    assert!((c0.alpha - 128.0 / 255.0).abs() < 1e-9);

    let c1 = extract_highlighter_color(&hl_items[1].extra_value_data, DEFAULT_HIGHLIGHTER_COLOR);
    assert_eq!((c1.r, c1.g, c1.b), (139, 208, 229));
    assert!((c1.alpha - 0.45).abs() < 1e-9);

    let c2 = extract_highlighter_color(&hl_items[2].extra_value_data, Color::rgba(0, 0, 0, 0.60));
    assert_eq!((c2.r, c2.g, c2.b), (161, 216, 125));
    assert!((c2.alpha - 0.60).abs() < 1e-9);

    let svg = parsed.to_svg(&SvgOptions::default());
    assert!(svg.contains("stroke=\"rgb(242,158,255)\" stroke-opacity=\"0.50\""));
    assert!(
        svg.contains("stroke=\"rgb(139,208,229)\" stroke-opacity=\"0.45\" stroke-width=\"16.0\"")
    );
}

#[test]
fn layer_inspection_extraction_and_crdt_ordering_preserve_unknown_blocks() {
    let unknown = Block::new(BlockData::Unknown {
        block_type: 6,
        bytes: vec![1, 2, 3, 4],
    });
    let scene = SceneBuilder::new()
        .extra_block(unknown.clone())
        .with_layer("Background", |l| {
            l.line_with_rgba(
                simple_line(
                    PenTool::HIGHLIGHTER,
                    PenColor::HIGHLIGHT,
                    0.0,
                    0.0,
                    40.0,
                    0.0,
                ),
                255,
                235,
                59,
                128,
            );
        })
        .with_layer("Ink", |l| {
            l.line(simple_line(
                PenTool::FINELINER,
                PenColor::BLACK,
                0.0,
                10.0,
                40.0,
                10.0,
            ))
            .line(simple_line(
                PenTool::BALLPOINT,
                PenColor::BLUE,
                0.0,
                20.0,
                40.0,
                20.0,
            ));
        })
        .with_layer("Notes", |l| {
            l.visible(false).line(simple_line(
                PenTool::PENCIL,
                PenColor::RED,
                0.0,
                30.0,
                40.0,
                30.0,
            ));
        })
        .build();

    let layers = scene.layers();
    assert_eq!(layers.len(), 3);
    assert_eq!(layers[0].name, "Background");
    assert_eq!(layers[0].line_count, 0);
    assert_eq!(layers[0].highlighter_count, 1);
    assert_eq!(layers[0].stroke_count(), 1);
    assert!(layers[0].visible);

    assert_eq!(layers[1].name, "Ink");
    assert_eq!(layers[1].line_count, 2);
    assert_eq!(layers[1].highlighter_count, 0);
    assert_eq!(layers[1].stroke_count(), 2);

    assert_eq!(layers[2].name, "Notes");
    assert!(!layers[2].visible);
    assert_eq!(layers[2].stroke_count(), 1);

    assert_eq!(scene.layer_by_name("Ink"), Some(layers[1].clone()));
    assert_eq!(
        scene.layer_by_id(layers[2].node_id),
        Some(layers[2].clone())
    );
    assert!(scene.layer_by_name("Missing").is_none());
    assert!(scene.layer_by_id(CrdtId::new(9, 999)).is_none());
    assert!(scene.layer_line_items(CrdtId::new(9, 999)).is_empty());

    // Extract by name.
    let ink_only = scene.extract_layer_by_name("Ink").unwrap();
    let parsed_ink = parse(&ink_only.to_bytes().unwrap()).unwrap();
    assert_eq!(parsed_ink.layers().len(), 1);
    assert_eq!(parsed_ink.layers()[0].name, "Ink");
    assert_eq!(parsed_ink.lines().count(), 2);
    assert_eq!(parsed_ink.highlighters().count(), 0);
    assert!(parsed_ink.blocks.iter().any(|b| b.data == unknown.data));

    // Extracted layer GroupItem has clean END_MARKER neighbors (no dangling sibling refs).
    let extracted_group = parsed_ink
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Group(g) => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(extracted_group.item.left_id, END_MARKER);
    assert_eq!(extracted_group.item.right_id, END_MARKER);

    // SceneInfo current_layer updated to extracted layer.
    let info = parsed_ink
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::SceneInfo(s) => Some(s),
            _ => None,
        })
        .unwrap();
    assert_eq!(info.current_layer.value, layers[1].node_id);

    // Extract by ID and missing targets.
    let notes_only = scene.extract_layer_by_id(layers[2].node_id).unwrap();
    assert_eq!(notes_only.layers().len(), 1);
    assert_eq!(notes_only.layers()[0].name, "Notes");
    assert!(scene.extract_layer_by_name("Nope").is_none());
    assert!(scene.extract_layer_by_id(CrdtId::new(9, 99)).is_none());
}

#[test]
fn layer_merge_replace_and_remove_preserve_non_target_layers_and_ordering() {
    let unknown_base = Block::new(BlockData::Unknown {
        block_type: 6,
        bytes: vec![0xde, 0xad, 0xbe, 0xef],
    });
    let unknown_overlay = Block::new(BlockData::Unknown {
        block_type: 7,
        bytes: vec![0xfe, 0xed],
    });

    let base = SceneBuilder::new()
        .extra_block(unknown_base.clone())
        .with_layer("Sketch", |l| {
            l.line(simple_line(
                PenTool::PENCIL,
                PenColor::GRAY,
                0.0,
                0.0,
                20.0,
                20.0,
            ));
        })
        .with_layer("Ink", |l| {
            l.line(simple_line(
                PenTool::FINELINER,
                PenColor::BLACK,
                0.0,
                10.0,
                20.0,
                10.0,
            ));
        })
        .with_layer("Highlights", |l| {
            l.line_with_rgba(
                simple_line(
                    PenTool::HIGHLIGHTER,
                    PenColor::HIGHLIGHT,
                    0.0,
                    20.0,
                    20.0,
                    20.0,
                ),
                255,
                235,
                59,
                128,
            );
        })
        .build();

    // Replacement built from fresh SceneBuilder::new() has overlapping raw CRDT IDs!
    let replacement_ink = SceneBuilder::new()
        .with_layer("Ink", |l| {
            l.visible(false)
                .line(simple_line(
                    PenTool::BALLPOINT,
                    PenColor::BLUE,
                    1.0,
                    1.0,
                    30.0,
                    30.0,
                ))
                .line(simple_line(
                    PenTool::MARKER,
                    PenColor::RED,
                    2.0,
                    2.0,
                    40.0,
                    40.0,
                ))
                .line_with_rgba(
                    simple_line(PenTool::SHADER, PenColor::HIGHLIGHT, 3.0, 3.0, 50.0, 50.0),
                    242,
                    158,
                    255,
                    100,
                );
        })
        .build();

    let replaced = base.replace_layer_by_name("Ink", &replacement_ink).unwrap();
    let parsed_replaced = parse(&replaced.to_bytes().unwrap()).unwrap();
    assert_unique_item_ids(&parsed_replaced);

    let names: Vec<String> = parsed_replaced
        .layers()
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(names, vec!["Sketch", "Ink", "Highlights"]);
    assert_eq!(
        parsed_replaced
            .layer_by_name("Sketch")
            .unwrap()
            .stroke_count(),
        1
    );
    let ink_info = parsed_replaced.layer_by_name("Ink").unwrap();
    assert!(!ink_info.visible);
    assert_eq!(ink_info.line_count, 2);
    assert_eq!(ink_info.highlighter_count, 1);
    assert_eq!(
        parsed_replaced
            .layer_by_name("Highlights")
            .unwrap()
            .stroke_count(),
        1
    );
    assert!(
        parsed_replaced
            .blocks
            .iter()
            .any(|b| b.data == unknown_base.data)
    );

    // Replaced Ink layer keeps its original node_id and GroupItem linkage, and Paper Pro color survived.
    assert_eq!(ink_info.node_id, base.layer_by_name("Ink").unwrap().node_id);
    let ink_lines = parsed_replaced.layer_line_items(ink_info.node_id);
    assert_eq!(ink_lines.len(), 3);
    assert_eq!(ink_lines[0].item.left_id, END_MARKER);
    assert_eq!(ink_lines[1].item.left_id, ink_lines[0].item.item_id);
    assert_eq!(ink_lines[2].item.left_id, ink_lines[1].item.item_id);
    let shader_color = ink_lines[2].highlighter_color(DEFAULT_HIGHLIGHTER_COLOR);
    assert_eq!(
        (shader_color.r, shader_color.g, shader_color.b),
        (242, 158, 255)
    );

    // Replace by ID (both inferred single-layer source and explicit source ID).
    let sketch_id = base.layer_by_name("Sketch").unwrap().node_id;
    let renamed_single = SceneBuilder::new()
        .with_layer("Sketch v2", |l| {
            l.line(simple_line(
                PenTool::PENCIL,
                PenColor::BLACK,
                0.0,
                0.0,
                5.0,
                5.0,
            ));
        })
        .build();
    let by_id = base
        .replace_layer_by_id(sketch_id, &renamed_single, None)
        .unwrap();
    assert_eq!(by_id.layers()[0].name, "Sketch v2");
    assert!(base.replace_layer_by_id(sketch_id, &base, None).is_some());
    assert!(
        base.replace_layer_by_id(CrdtId::new(9, 9), &renamed_single, None)
            .is_none()
    );
    assert!(
        base.replace_layer_by_id(sketch_id, &renamed_single, Some(CrdtId::new(9, 9)))
            .is_none()
    );
    assert!(
        base.replace_layer_by_name("Missing", &replacement_ink)
            .is_none()
    );

    // Merge layer: appends when new, replaces in place when existing.
    let overlay = SceneBuilder::new()
        .extra_block(unknown_base.clone()) // duplicate of base unknown block should not duplicate
        .extra_block(unknown_overlay.clone())
        .with_layer("Ink", |l| {
            l.line(simple_line(
                PenTool::FINELINER,
                PenColor::GREEN,
                0.0,
                0.0,
                10.0,
                10.0,
            ));
        })
        .with_layer("Annotations", |l| {
            l.line(simple_line(
                PenTool::MARKER,
                PenColor::RED,
                5.0,
                5.0,
                15.0,
                15.0,
            ));
        })
        .build();

    let appended = base.merge_layer(&overlay, "Annotations").unwrap();
    let parsed_appended = parse(&appended.to_bytes().unwrap()).unwrap();
    assert_unique_item_ids(&parsed_appended);
    let appended_names: Vec<String> = parsed_appended
        .layers()
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(
        appended_names,
        vec!["Sketch", "Ink", "Highlights", "Annotations"]
    );
    // Verify CRDT left_id of appended layer points to previous last layer ("Highlights").
    let hl_gid = base
        .layer_by_name("Highlights")
        .unwrap()
        .group_item_id
        .unwrap();
    let ann_gid = parsed_appended
        .layer_by_name("Annotations")
        .unwrap()
        .group_item_id
        .unwrap();
    let ann_group_item = parsed_appended
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Group(g) if g.item.item_id == ann_gid => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(ann_group_item.item.left_id, hl_gid);
    assert_eq!(ann_group_item.item.right_id, END_MARKER);

    // Unknown block deduplication works even across parsed scenes with different stream offsets.
    assert_eq!(
        parsed_appended
            .blocks
            .iter()
            .filter(|b| b.data == unknown_base.data)
            .count(),
        1
    );
    assert_eq!(
        parsed_appended
            .blocks
            .iter()
            .filter(|b| b.data == unknown_overlay.data)
            .count(),
        1
    );
    // Extract -> serialize -> parse (shifts BlockInfo.offset) -> merge back into parsed base: no duplicate!
    let parsed_base = parse(&base.to_bytes().unwrap()).unwrap();
    let reparsed_extracted = parse(
        &parsed_base
            .extract_layer_by_name("Ink")
            .unwrap()
            .to_bytes()
            .unwrap(),
    )
    .unwrap();
    let roundtrip_merged = parsed_base.merge_layer(&reparsed_extracted, "Ink").unwrap();
    assert_eq!(
        roundtrip_merged
            .blocks
            .iter()
            .filter(|b| b.data == unknown_base.data)
            .count(),
        1
    );

    // merge_layer on existing name replaces in place, and missing name returns None.
    let updated_ink = base.merge_layer(&overlay, "Ink").unwrap();
    assert_eq!(
        updated_ink
            .layers()
            .into_iter()
            .map(|l| l.name)
            .collect::<Vec<_>>(),
        vec!["Sketch", "Ink", "Highlights"]
    );
    assert!(base.merge_layer(&overlay, "NotInOverlay").is_none());

    // merge_scene applies both replacements and appends in order.
    let merged_all = base.merge_scene(&overlay);
    let parsed_merged = parse(&merged_all.to_bytes().unwrap()).unwrap();
    assert_unique_item_ids(&parsed_merged);
    assert_eq!(
        parsed_merged
            .layers()
            .into_iter()
            .map(|l| l.name)
            .collect::<Vec<_>>(),
        vec!["Sketch", "Ink", "Highlights", "Annotations"]
    );

    // Merging into an empty Scene synthesizes valid Authors, Migration, and root Node.
    let into_empty = Scene::default().merge_scene(&replacement_ink);
    let parsed_empty_merge = parse(&into_empty.to_bytes().unwrap()).unwrap();
    assert_eq!(parsed_empty_merge.layers().len(), 1);
    assert_eq!(parsed_empty_merge.layers()[0].name, "Ink");
    assert_eq!(parsed_empty_merge.layers()[0].stroke_count(), 3);

    // remove_layer_by_name relinks sibling GroupItem left_id cleanly.
    let without_ink = base.remove_layer_by_name("Ink").unwrap();
    let parsed_removed = parse(&without_ink.to_bytes().unwrap()).unwrap();
    let remaining_layers = parsed_removed.layers();
    assert_eq!(
        remaining_layers
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Sketch", "Highlights"]
    );
    let sketch_gid = remaining_layers[0].group_item_id.unwrap();
    let hl_group = parsed_removed
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Group(g) if g.item.value == Some(remaining_layers[1].node_id) => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(hl_group.item.left_id, sketch_gid);
    assert!(
        parsed_removed
            .blocks
            .iter()
            .any(|b| b.data == unknown_base.data)
    );

    // Removing the active first layer updates SceneInfo.current_layer.
    let without_sketch = base.remove_layer_by_id(sketch_id).unwrap();
    let info_after_remove = without_sketch
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::SceneInfo(s) => Some(s),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        info_after_remove.current_layer.value,
        base.layer_by_name("Ink").unwrap().node_id
    );
    assert!(base.remove_layer_by_name("Nope").is_none());
}

#[test]
fn crdt_ordering_subgroups_and_lww_resolution_handle_complex_scenes() {
    // Construct a scene with out-of-order GroupItems, mid-list insertion, prepended item,
    // LWW label update, a deleted tombstone, an orphan Node, and a nested subgroup inside a layer.
    let n_a = CrdtId::new(1, 10);
    let n_b = CrdtId::new(1, 11);
    let n_mid = CrdtId::new(1, 12);
    let n_pre = CrdtId::new(1, 13);
    let n_sub = CrdtId::new(1, 14);
    let n_orphan = CrdtId::new(1, 15);

    let g_a = CrdtId::new(1, 20);
    let g_b = CrdtId::new(1, 21);
    let g_mid = CrdtId::new(1, 22);
    let g_pre = CrdtId::new(1, 23);

    let make_node = |id, name: &str, ts: u64, vis: bool| {
        Block::new(BlockData::Node(Box::new(Group {
            node_id: id,
            label: LwwValue {
                timestamp: CrdtId::new(1, ts),
                value: name.to_owned(),
                ..LwwValue::default()
            },
            visible: LwwValue {
                timestamp: CrdtId::new(1, ts),
                value: vis,
                ..LwwValue::default()
            },
            ..Group::default()
        })))
    };
    let make_group = |parent, item_id, left, right, val: Option<CrdtId>, del| {
        Block::new(BlockData::Group(GroupItem {
            parent_id: parent,
            item: Item {
                item_id,
                left_id: left,
                right_id: right,
                deleted_length: del,
                value: val,
            },
            extra_value_data: Vec::new(),
        }))
    };

    let complex = Scene {
        blocks: vec![
            make_node(ROOT_NODE_ID, "", 1, true),
            // Older and newer LWW updates for n_a.
            make_node(n_a, "Old A", 2, false),
            make_node(n_a, "A", 5, true),
            make_node(n_b, "B", 3, true),
            make_node(n_mid, "Mid", 4, true),
            make_node(n_pre, "Pre", 6, true),
            make_node(n_sub, "Subgroup", 7, true),
            make_node(n_orphan, "Orphan", 8, true),
            Block::new(BlockData::Tree(SceneTree {
                tree_id: n_sub,
                node_id: END_MARKER,
                is_update: true,
                parent_id: n_a,
                parent_extra_data: Vec::new(),
            })),
            // Intentionally stored out of CRDT order: B, Mid(A..B), Pre(..A), A, plus deleted tombstone.
            make_group(ROOT_NODE_ID, g_b, g_a, END_MARKER, Some(n_b), 0),
            make_group(ROOT_NODE_ID, g_mid, g_a, g_b, Some(n_mid), 0),
            make_group(ROOT_NODE_ID, g_pre, END_MARKER, g_a, Some(n_pre), 0),
            make_group(ROOT_NODE_ID, g_a, END_MARKER, END_MARKER, Some(n_a), 0),
            make_group(ROOT_NODE_ID, CrdtId::new(1, 24), g_b, END_MARKER, None, 1),
            make_group(
                n_a,
                CrdtId::new(1, 25),
                END_MARKER,
                END_MARKER,
                Some(n_sub),
                0,
            ),
            // Stroke inside nested subgroup n_sub belongs to top-level layer n_a!
            Block::new(BlockData::Line(LineItem {
                parent_id: n_sub,
                item: Item {
                    item_id: CrdtId::new(1, 30),
                    left_id: END_MARKER,
                    right_id: END_MARKER,
                    deleted_length: 0,
                    value: Some(simple_line(
                        PenTool::FINELINER,
                        PenColor::BLUE,
                        0.0,
                        0.0,
                        10.0,
                        10.0,
                    )),
                },
                extra_value_data: Vec::new(),
            })),
            // Deleted tombstone line should not be counted.
            Block::new(BlockData::Line(LineItem {
                parent_id: n_a,
                item: Item {
                    item_id: CrdtId::new(1, 31),
                    left_id: END_MARKER,
                    right_id: END_MARKER,
                    deleted_length: 1,
                    value: None,
                },
                extra_value_data: Vec::new(),
            })),
        ],
    };

    let layers = complex.layers();
    let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, vec!["Pre", "A", "Mid", "B", "Orphan"]);
    assert!(layers[1].visible);
    assert_eq!(layers[1].line_count, 1);
    assert_eq!(complex.layer_line_items(n_a).len(), 1);

    // Extracting layer A preserves its nested subgroup and stroke.
    let extracted_a = complex.extract_layer_by_id(n_a).unwrap();
    let parsed_a = parse(&extracted_a.to_bytes().unwrap()).unwrap();
    assert_eq!(parsed_a.layers().len(), 1);
    assert_eq!(parsed_a.layers()[0].name, "A");
    assert_eq!(parsed_a.layers()[0].line_count, 1);

    // Merging complex layer A into a clean scene preserves the nested subgroup stroke.
    let fresh = SceneBuilder::new()
        .with_layer("A", |l| {
            l.line(simple_line(
                PenTool::PENCIL,
                PenColor::BLACK,
                0.0,
                0.0,
                5.0,
                5.0,
            ));
        })
        .build();
    let merged = fresh.replace_layer_by_name("A", &complex).unwrap();
    let parsed_merged = parse(&merged.to_bytes().unwrap()).unwrap();
    assert_unique_item_ids(&parsed_merged);
    assert_eq!(parsed_merged.layers().len(), 1);
    assert_eq!(parsed_merged.layers()[0].line_count, 1);
    assert_eq!(parsed_merged.lines().count(), 1);

    // Replacing a layer that ALREADY has nested subgroups removes the old subgroup cleanly.
    let replaced_nested = complex.replace_layer_by_name("A", &fresh).unwrap();
    assert_eq!(replaced_nested.layer_by_name("A").unwrap().line_count, 1);

    // Removing a layer referenced by another layer's right_id relinks right_id cleanly.
    let removed_a = complex.remove_layer_by_name("A").unwrap();
    let pre_group = removed_a
        .blocks
        .iter()
        .find_map(|b| match &b.data {
            BlockData::Group(g) if g.item.item_id == g_pre => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(pre_group.item.right_id, g_mid);

    // Merging a minimal scene without Authors/Migration into an empty Scene synthesizes both.
    let minimal_source = Scene {
        blocks: vec![make_node(n_a, "Minimal", 2, true)],
    };
    let synthesized = Scene::default().merge_scene(&minimal_source);
    let parsed_synth = parse(&synthesized.to_bytes().unwrap()).unwrap();
    assert!(
        parsed_synth
            .blocks
            .iter()
            .any(|b| matches!(b.data, BlockData::Authors(_)))
    );
    assert!(
        parsed_synth
            .blocks
            .iter()
            .any(|b| matches!(b.data, BlockData::Migration(_)))
    );
    assert_eq!(parsed_synth.layers().len(), 1);
    assert_eq!(parsed_synth.layers()[0].name, "Minimal");

    // Cyclic GroupItem references terminate safely without panicking or dropping layers.
    let c1 = CrdtId::new(1, 50);
    let c2 = CrdtId::new(1, 51);
    let cyclic = Scene {
        blocks: vec![
            make_node(CrdtId::new(1, 60), "Cycle1", 1, true),
            make_node(CrdtId::new(1, 61), "Cycle2", 1, true),
            make_group(
                ROOT_NODE_ID,
                c1,
                c2,
                END_MARKER,
                Some(CrdtId::new(1, 60)),
                0,
            ),
            make_group(
                ROOT_NODE_ID,
                c2,
                c1,
                END_MARKER,
                Some(CrdtId::new(1, 61)),
                0,
            ),
        ],
    };
    assert_eq!(cyclic.layers().len(), 2);
}

#[test]
fn layer_filtered_svg_export_preserves_painter_order_and_golden_output() {
    // Golden output contract: LayerFilter::All matches go-scene.svg byte-for-byte.
    let go_scene = parse(include_bytes!("fixtures/go-scene.rm")).unwrap();
    let golden = include_str!("fixtures/go-scene.svg");
    assert_eq!(
        render_to_svg_filtered(&go_scene, &SvgOptions::default(), &LayerFilter::All),
        golden
    );
    assert_eq!(
        go_scene.to_svg_filtered(&SvgOptions::default(), &LayerFilter::VisibleOnly),
        golden
    );

    // Empty scene returns empty root <svg></svg> for any filter.
    let empty_svg =
        Scene::default().to_svg_filtered(&SvgOptions::default(), &LayerFilter::VisibleOnly);
    assert!(empty_svg.ends_with("></svg>"));

    let mut builder = SceneBuilder::new();
    let mut visible_layer = builder.add_layer("Visible");
    let visible_id = visible_layer.node_id();
    visible_layer
        .line(simple_line(
            PenTool::FINELINER,
            PenColor::BLUE,
            0.0,
            0.0,
            50.0,
            0.0,
        ))
        .line_with_rgba(
            simple_line(
                PenTool::HIGHLIGHTER,
                PenColor::HIGHLIGHT,
                0.0,
                10.0,
                50.0,
                10.0,
            ),
            242,
            158,
            255,
            128,
        );

    let mut hidden_layer = builder.add_layer("Hidden");
    let hidden_id = hidden_layer.node_id();
    hidden_layer
        .visible(false)
        .line(simple_line(
            PenTool::FINELINER,
            PenColor::RED,
            0.0,
            20.0,
            50.0,
            20.0,
        ))
        .line_with_rgba(
            simple_line(
                PenTool::HIGHLIGHTER,
                PenColor::HIGHLIGHT,
                0.0,
                30.0,
                50.0,
                30.0,
            ),
            139,
            208,
            229,
            128,
        );

    let mut extra_layer = builder.add_layer("Extra");
    let extra_id = extra_layer.node_id();
    extra_layer.line(simple_line(
        PenTool::FINELINER,
        PenColor::GREEN,
        0.0,
        40.0,
        50.0,
        40.0,
    ));

    let scene = builder.build();
    let opts = SvgOptions::default();

    // All includes every stroke and highlighter, with highlighters before pen_strokes.
    let svg_all = scene.to_svg_filtered(&opts, &LayerFilter::All);
    assert_eq!(svg_all, scene.to_svg(&opts));
    assert!(
        svg_all.find("id=\"highlighters\"").unwrap() < svg_all.find("id=\"pen_strokes\"").unwrap()
    );
    assert!(svg_all.contains("rgb(78,105,201)")); // Blue
    assert!(svg_all.contains("rgb(242,158,255)")); // Visible magenta highlighter
    assert!(svg_all.contains("rgb(179,62,57)")); // Red
    assert!(svg_all.contains("rgb(139,208,229)")); // Hidden cyan highlighter
    assert!(svg_all.contains("rgb(0,255,0)")); // Green

    // VisibleOnly omits Hidden strokes and highlighters.
    let svg_visible = scene.to_svg_filtered(&opts, &LayerFilter::VisibleOnly);
    assert!(
        svg_visible.find("id=\"highlighters\"").unwrap()
            < svg_visible.find("id=\"pen_strokes\"").unwrap()
    );
    assert!(svg_visible.contains("rgb(78,105,201)"));
    assert!(svg_visible.contains("rgb(242,158,255)"));
    assert!(svg_visible.contains("rgb(0,255,0)"));
    assert!(!svg_visible.contains("rgb(179,62,57)"));
    assert!(!svg_visible.contains("rgb(139,208,229)"));

    // ByNames single & multiple.
    let svg_hidden_only = scene.to_svg_filtered(&opts, &LayerFilter::by_name("Hidden"));
    assert!(svg_hidden_only.contains("rgb(179,62,57)"));
    assert!(svg_hidden_only.contains("rgb(139,208,229)"));
    assert!(!svg_hidden_only.contains("rgb(78,105,201)"));
    assert!(!svg_hidden_only.contains("rgb(0,255,0)"));

    let svg_two_names = scene.to_svg_filtered(&opts, &LayerFilter::by_names(["Visible", "Extra"]));
    assert_eq!(svg_two_names, svg_visible);

    // ByIds single & multiple.
    let svg_by_id = scene.to_svg_filtered(&opts, &LayerFilter::by_id(extra_id));
    assert!(svg_by_id.contains("rgb(0,255,0)"));
    assert!(!svg_by_id.contains("rgb(78,105,201)"));
    assert!(!svg_by_id.contains("rgb(179,62,57)"));

    let svg_by_ids = scene.to_svg_filtered(&opts, &LayerFilter::by_ids([visible_id, hidden_id]));
    assert!(svg_by_ids.contains("rgb(78,105,201)"));
    assert!(svg_by_ids.contains("rgb(179,62,57)"));
    assert!(!svg_by_ids.contains("rgb(0,255,0)"));
}
