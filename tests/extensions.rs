use rmscene::*;
use std::error::Error as _;

#[test]
fn unknown_item_kinds_are_retained_as_opaque_blocks() {
    for kind in [4, 5] {
        let mut w = DataWriter::new(Vec::new());
        w.write_bytes(HEADER_V6).unwrap();
        w.write_raw_block(0, 1, 2, kind, |s| {
            for index in 1..=4 {
                s.write_id(index, CrdtId::default())?;
            }
            s.write_int(5, 0)?;
            s.write_subblock(6, |v| v.write_bytes(&[99, 0xab, 0xcd]))
        })
        .unwrap();
        let bytes = w.into_inner();
        let scene = parse(&bytes).unwrap();
        assert!(
            matches!(scene.blocks[0].data,BlockData::Unknown{block_type,..} if block_type==kind)
        );
        assert_eq!(scene.to_bytes().unwrap(), bytes);
    }
}

#[test]
fn string_encoding_flag_is_retained() {
    let mut w = DataWriter::new(Vec::new());
    w.write_bytes(HEADER_V6).unwrap();
    w.write_raw_block(0, 1, 2, 2, |s| {
        s.write_id(1, CrdtId::default())?;
        s.write_subblock(2, |l| {
            l.write_id(1, CrdtId { part1: 1, part2: 9 })?;
            l.write_subblock(2, |text| {
                text.write_varuint(3)?;
                text.write_bool(false)?;
                text.write_bytes("日".as_bytes())
            })
        })?;
        s.write_lww_bool(3, &LwwValue::default())
    })
    .unwrap();
    let bytes = w.into_inner();
    let scene = parse(&bytes).unwrap();
    assert_eq!(scene.to_bytes().unwrap(), bytes);
}

#[test]
fn parser_errors_have_context_and_io_sources() {
    let bad_header = parse(b"bad").unwrap_err();
    assert!(bad_header.to_string().contains("header"));
    assert!(bad_header.source().is_none());
    let mut r = DataStream::new(&[1, 2]);
    let eof = r.read_u32().unwrap_err();
    assert!(eof.to_string().contains("byte 0: need 4, have 2"));
    let tag = DataStream::new(&[0x14])
        .read_tag(2, TagType::Byte4)
        .unwrap_err();
    assert!(tag.to_string().contains("expected 0x24, got 0x14"));
    let overflow = DataStream::new(&[255; 10]).read_varuint().unwrap_err();
    assert!(overflow.to_string().contains("overflows u64"));
    let mut w = DataWriter::new(Vec::new());
    let length = w.write_tag(u64::MAX, TagType::Id).unwrap_err();
    assert!(length.to_string().contains("length"));
    w.write_subblock(1, |s| {
        s.write_varuint(1)?;
        s.write_bool(false)?;
        s.write_u8(255)
    })
    .unwrap();
    let utf8 = DataStream::new(&w.into_inner()).read_string(1).unwrap_err();
    assert!(utf8.to_string().contains("invalid scene string"));
    assert!(utf8.source().is_some());
    let mut writer = DataWriter::new(Vec::new());
    writer.write_int(1, 4).unwrap();
    writer.write_int(2, 0).unwrap();
    writer.write_double(3, 1.0).unwrap();
    writer.write_float(4, 0.0).unwrap();
    writer.write_subblock(5, |s| s.write_u8(0)).unwrap();
    let points = DataStream::new(&writer.into_inner())
        .read_line(2)
        .unwrap_err();
    assert!(points.to_string().contains("not divisible by 14"));
    let io_error = parse_reader(
        std::fs::File::open("Cargo.toml")
            .unwrap()
            .take(0)
            .chain(BrokenRead),
    )
    .unwrap_err();
    assert_eq!(io_error.to_string(), "broken");
    assert!(io_error.source().is_some());
}
struct BrokenRead;
impl std::io::Read for BrokenRead {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("broken"))
    }
}
use std::io::Read;

#[test]
fn decoded_identifiers_and_palette_render_to_human_values() {
    let mut w = DataWriter::new(Vec::new());
    w.write_crdt_id(CrdtId {
        part1: 1,
        part2: 512,
    })
    .unwrap();
    w.write_crdt_id(CrdtId::default()).unwrap();
    let bytes = w.into_inner();
    let mut r = DataStream::new(&bytes);
    let id = r.read_crdt_id().unwrap();
    assert_eq!(id.to_string(), "CrdtId(1, 512)");
    assert!(!id.is_zero());
    assert!(r.read_crdt_id().unwrap().is_zero());
    let expected = [
        ("Black", "#000000"),
        ("Gray", "#909090"),
        ("White", "#ffffff"),
        ("Yellow", "#fbf719"),
        ("Green", "#00ff00"),
        ("Pink", "#ffc0cb"),
        ("Blue", "#4e69c9"),
        ("Red", "#b33e39"),
        ("GrayOverlap", "#7d7d7d"),
        ("Highlight", "#fbf719"),
        ("Green2", "#a1d87d"),
        ("Cyan", "#8bd0e5"),
        ("Magenta", "#f29eff"),
        ("Yellow2", "#f7e851"),
    ];
    for (index, (name, hex)) in expected.iter().enumerate() {
        let line = Line {
            color: PenColor(index as i32),
            tool: PenTool(4),
            points: vec![Point::default()],
            ..Line::default()
        };
        let mut encoded = DataWriter::new(Vec::new());
        encoded.write_line(&line, 2).unwrap();
        let data = encoded.into_inner();
        let decoded = DataStream::new(&data).read_line(2).unwrap();
        assert_eq!(decoded.color.to_string(), *name);
        assert_eq!(decoded.color.rgb().hex(), *hex);
        let scene = Scene {
            blocks: vec![Block::new(BlockData::Line(LineItem {
                item: Item {
                    value: Some(decoded),
                    ..Item::default()
                },
                ..LineItem::default()
            }))],
        };
        assert!(
            scene
                .to_svg(&SvgOptions::default())
                .contains(&format!("stroke=\"{}\"", line.color.rgb()))
        );
    }
    let scene = parse(include_bytes!("fixtures/go-scene.rm")).unwrap();
    for line in scene.line_items().filter_map(|i| i.item.value.as_ref()) {
        let name = line.tool.to_string();
        assert!(!name.is_empty());
        if line.tool.0 == 99 {
            assert_eq!(name, "PenTool(99)");
        }
    }
    let mut w = DataWriter::new(Vec::new());
    w.write_line(
        &Line {
            color: PenColor(-1),
            ..Line::default()
        },
        2,
    )
    .unwrap();
    let bytes = w.into_inner();
    let decoded = DataStream::new(&bytes).read_line(2).unwrap();
    assert_eq!(decoded.color.to_string(), "PenColor(-1)");
    assert_eq!(decoded.color.rgb().hex(), "#000000");
}
