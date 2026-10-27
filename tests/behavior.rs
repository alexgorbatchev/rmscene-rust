use rmscene::*;

fn id(n: u64) -> CrdtId {
    CrdtId { part1: 1, part2: n }
}
fn stroke(tool: PenTool) -> LineItem {
    LineItem {
        parent_id: id(1),
        item: Item {
            item_id: id(2),
            left_id: id(0),
            right_id: id(3),
            deleted_length: 0,
            value: Some(Line {
                tool,
                color: PenColor(0),
                thickness_scale: 2.0,
                starting_length: 0.0,
                points: vec![Point {
                    x: 10.0,
                    y: 20.0,
                    speed: 8,
                    width: 12,
                    direction: 64,
                    pressure: 128,
                }],
                timestamp: id(90),
                move_id: Some(id(91)),
            }),
        },
        extra_value_data: vec![0x84, 1, 0x33, 0x22, 0x11, 128],
    }
}

#[test]
fn binary_scene_roundtrip_and_svg_layers() {
    let scene = Scene {
        blocks: vec![
            Block::new(BlockData::Line(stroke(PenTool(2)))),
            Block::new(BlockData::Line(stroke(PenTool(18)))),
        ],
    };
    let bytes = scene.to_bytes().unwrap();
    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.to_bytes().unwrap(), bytes);
    assert_eq!(parsed.lines().count(), 1);
    assert_eq!(parsed.highlighters().count(), 1);
    let svg = parsed.to_svg(&SvgOptions::default());
    assert!(svg.find("id=\"highlighters\"").unwrap() < svg.find("id=\"pen_strokes\"").unwrap());
    assert!(svg.contains("rgb(17,34,51)"));
    assert!(svg.contains("stroke-opacity=\"0.50\""));
    let BlockData::Line(item) = &parsed.blocks[0].data else {
        panic!("line block")
    };
    assert_eq!(item.item.value.as_ref().unwrap().timestamp, id(90));
    assert_eq!(item.item.value.as_ref().unwrap().move_id, Some(id(91)));
}

#[test]
fn stream_probe_rewinds_and_varuint_limits() {
    let mut writer = DataWriter::new(Vec::new());
    for n in [0, 127, 128, 1 << 32, u64::MAX] {
        writer.write_varuint(n).unwrap();
    }
    writer.write_tag(8, TagType::Byte4).unwrap();
    let bytes = writer.into_inner();
    let mut stream = DataStream::new(&bytes);
    for n in [0, 127, 128, 1 << 32, u64::MAX] {
        assert_eq!(stream.read_varuint().unwrap(), n);
    }
    let pos = stream.position();
    assert!(stream.read_tag(7, TagType::Byte4).is_err());
    assert_eq!(stream.position(), pos);
    stream.read_tag(8, TagType::Byte4).unwrap();
    let mut broken = DataStream::new(&[0x80]);
    assert!(broken.read_tag(8, TagType::Byte4).is_err());
    assert_eq!(broken.position(), 0);
    assert!(DataStream::new(&[255; 10]).read_varuint().is_err());
    assert!(
        DataStream::new(&[255, 255, 255, 255, 255, 255, 255, 255, 255, 2])
            .read_varuint()
            .is_err()
    );
}

#[test]
fn rejects_truncation_and_preserves_unknown_and_trailing_bytes() {
    let mut known = Block::new(BlockData::Migration(MigrationInfo {
        migration_id: id(9),
        is_device: true,
        unknown: Some(false),
    }));
    known.extra_data = vec![0x99, 0x88];
    let mut unknown = Block::new(BlockData::Unknown {
        block_type: 99,
        bytes: vec![1, 2, 3],
    });
    unknown.info.unknown = 7;
    let scene = Scene {
        blocks: vec![known, unknown],
    };
    let data = scene.to_bytes().unwrap();
    assert_eq!(parse(&data).unwrap().to_bytes().unwrap(), data);
    let first_end =
        HEADER_V6.len() + 8 + u32::from_le_bytes(data[43..47].try_into().unwrap()) as usize;
    for end in 0..data.len() {
        let result = parse(&data[..end]);
        if end == HEADER_V6.len() {
            assert_eq!(result.unwrap().blocks.len(), 0);
        } else if end == first_end {
            assert_eq!(result.unwrap().blocks.len(), 1);
        } else {
            assert!(result.is_err(), "accepted truncated scene at {end}");
        }
    }
    for prefix in 1..4 {
        let mut truncated = HEADER_V6.to_vec();
        truncated.extend_from_slice(&[1, 0, 0][..prefix]);
        assert!(parse(&truncated).is_err());
    }
    let mut invalid = data.clone();
    invalid[0] = 0;
    assert!(matches!(parse(&invalid), Err(Error::InvalidHeader)));
}

#[test]
fn brush_retains_palette_color_at_full_pressure() {
    let pen = Pen::new(PenTool(12), PenColor(7), 2.0);
    let full = Point {
        pressure: 255,
        ..Point::default()
    };
    assert_eq!(pen.segment_color(&full), PenColor(7).rgb());
    assert_eq!(
        pen.segment_color(&Point::default()),
        Color::new(255, 255, 255)
    );
}

#[test]
fn highlighter_color_and_pressure_dynamics() {
    let fallback = Color::new(255, 235, 59);
    assert_eq!(
        extract_highlighter_color(&[0x84, 1, 3, 2, 1, 0], fallback).hex(),
        "#010203"
    );
    assert_eq!(extract_highlighter_color(&[0x84, 1, 3], fallback), fallback);
    let pen = Pen::new(PenTool(2), PenColor(0), 2.0);
    let low = Point {
        width: 8,
        pressure: 10,
        ..Point::default()
    };
    let high = Point {
        pressure: 240,
        ..low
    };
    assert!(pen.segment_width(&high, 0.0) > pen.segment_width(&low, 0.0));
    assert!(pen.segment_color(&high).r < pen.segment_color(&low).r);
    assert!(PenTool(23).is_highlighter());
    assert!(!PenTool(6).is_highlighter());
}
