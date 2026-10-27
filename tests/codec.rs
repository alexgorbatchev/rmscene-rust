use rmscene::*;
use std::io::{self, Write};

fn id(n: u64) -> CrdtId {
    CrdtId { part1: 3, part2: n }
}
fn lww<T>(value: T) -> LwwValue<T> {
    LwwValue {
        timestamp: id(44),
        value,
        extra_data: vec![0xfe, 1],
        value_extra_data: Vec::new(),
        value_is_ascii: true,
    }
}

#[test]
fn all_typed_blocks_and_nested_extensions_survive_roundtrip() {
    let mut label = lww("Layer 日本語".to_owned());
    label.value_extra_data = vec![0xfa, 1, 2];
    let variants = vec![
        BlockData::Migration(MigrationInfo {
            migration_id: id(90),
            is_device: true,
            unknown: Some(false),
        }),
        BlockData::Tree(SceneTree {
            tree_id: id(1),
            node_id: id(2),
            is_update: true,
            parent_id: id(3),
            parent_extra_data: vec![0x91, 2],
        }),
        BlockData::Node(Box::new(Group {
            node_id: id(4),
            label,
            visible: lww(true),
            anchor_id: Some(lww(id(10))),
            anchor_type: Some(lww(7)),
            anchor_threshold: Some(lww(0.5)),
            anchor_origin_x: Some(lww(-12.25)),
        })),
        BlockData::Group(GroupItem {
            parent_id: id(3),
            item: Item {
                item_id: id(4),
                left_id: id(5),
                right_id: id(6),
                deleted_length: 2,
                value: Some(id(7)),
            },
            extra_value_data: vec![0xaa, 2],
        }),
        BlockData::Group(GroupItem::default()),
        BlockData::Line(LineItem::default()),
        BlockData::Authors(vec![
            Author {
                id: 77,
                uuid: vec![0, 255, 16],
                extra_data: vec![0xe1, 7],
            },
            Author {
                id: 77,
                uuid: vec![],
                extra_data: vec![],
            },
        ]),
        BlockData::Page(PageInfo {
            loads_count: 1,
            merges_count: 2,
            text_chars_count: 3,
            text_lines_count: 4,
            type_folio_use_count: Some(5),
        }),
        BlockData::Page(PageInfo::default()),
        BlockData::SceneInfo(SceneInfo {
            current_layer: lww(id(4)),
            background_visible: lww(false),
            root_document_visible: lww(true),
        }),
        BlockData::Unknown {
            block_type: 6,
            bytes: vec![0, 255, 34],
        },
    ];
    let scene = Scene {
        blocks: variants
            .into_iter()
            .map(|v| {
                let mut b = Block::new(v);
                b.extra_data = vec![0xde, 0xad];
                b
            })
            .collect(),
    };
    let bytes = scene.to_bytes().unwrap();
    let decoded = parse(&bytes).unwrap();
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    for (expected, actual) in scene.blocks.iter().zip(&decoded.blocks) {
        // Unknown payload extensions cannot be distinguished from their opaque data.
        if let BlockData::Unknown { bytes, .. } = &actual.data {
            let BlockData::Unknown {
                bytes: original, ..
            } = &expected.data
            else {
                panic!("opaque block")
            };
            assert_eq!(
                *bytes,
                [original.as_slice(), expected.extra_data.as_slice()].concat()
            );
        } else {
            assert_eq!(actual.data, expected.data);
            assert_eq!(actual.extra_data, expected.extra_data);
        }
    }
}

#[test]
fn points_roundtrip_for_both_versions() {
    for version in [1, 2, 3] {
        for direction in 0..=255 {
            let point = Point {
                x: -1.0,
                y: 22.25,
                speed: 65535,
                width: 65535,
                direction,
                pressure: direction,
            };
            let mut w = DataWriter::new(Vec::new());
            w.write_point(&point, version).unwrap();
            let bytes = w.into_inner();
            let mut r = DataStream::new(&bytes);
            assert_eq!(
                r.read_point(version).unwrap(),
                point,
                "v{version}, direction {direction}"
            );
            assert_eq!(r.remaining(), 0);
        }
    }
}

#[test]
fn malformed_inner_lengths_cannot_consume_next_block() {
    let mut w = DataWriter::new(Vec::new());
    w.write_raw_block(0, 1, 2, 2, |s| {
        s.write_id(1, id(1))?;
        s.write_tag(2, TagType::Length4)?;
        s.write_u32(100_000)
    })
    .unwrap();
    w.write_block(&Block::new(BlockData::Migration(MigrationInfo::default())))
        .unwrap();
    let bytes = w.into_inner();
    let mut r = DataStream::new(&bytes);
    assert!(r.read_block().is_err());
    assert!(matches!(
        r.read_block().unwrap().data,
        BlockData::Migration(_)
    ));
    assert_eq!(r.remaining(), 0);
}

#[test]
fn malformed_points_are_rejected_and_move_id_stays_in_value() {
    let mut w = DataWriter::new(Vec::new());
    w.write_int(1, 4).unwrap();
    w.write_int(2, 0).unwrap();
    w.write_double(3, 1.0).unwrap();
    w.write_float(4, 0.0).unwrap();
    w.write_subblock(5, |s| s.write_bytes(&[0; 13])).unwrap();
    w.write_id(6, id(1)).unwrap();
    assert!(matches!(
        DataStream::new(&w.into_inner()).read_line(2),
        Err(Error::InvalidPointData { .. })
    ));
    let mut w = DataWriter::new(Vec::new());
    w.write_bytes(HEADER_V6).unwrap();
    w.write_raw_block(0, 1, 2, 5, |s| {
        s.write_id(1, id(1))?;
        s.write_id(2, id(2))?;
        s.write_id(3, id(3))?;
        s.write_id(4, id(4))?;
        s.write_int(5, 0)?;
        s.write_subblock(6, |v| {
            v.write_u8(3)?;
            v.write_line(&Line::default(), 2)
        })?;
        s.write_id(7, id(7))
    })
    .unwrap();
    let scene = parse(&w.into_inner()).unwrap();
    let BlockData::Line(line) = &scene.blocks[0].data else {
        panic!("line")
    };
    assert_eq!(line.item.value.as_ref().unwrap().move_id, None);
    assert_eq!(scene.blocks[0].extra_data, vec![0x7f, 3, 7]);
}

struct PartialSink {
    bytes: Vec<u8>,
    fail_after: Option<usize>,
}
impl Write for PartialSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.fail_after.is_some_and(|n| self.bytes.len() >= n) {
            return Err(io::Error::other("sink failed"));
        }
        let count = buf.len().min(2);
        self.bytes.extend_from_slice(&buf[..count]);
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[test]
fn write_all_and_read_errors_are_not_silently_accepted() {
    let mut w = DataWriter::new(PartialSink {
        bytes: Vec::new(),
        fail_after: None,
    });
    w.write_bytes(HEADER_V6).unwrap();
    assert_eq!(w.into_inner().bytes, HEADER_V6);
    let mut w = DataWriter::new(PartialSink {
        bytes: Vec::new(),
        fail_after: Some(4),
    });
    assert!(matches!(w.write_bytes(HEADER_V6), Err(Error::Io(_))));
    let reader = io::Cursor::new(HEADER_V6).chain(FailingReader);
    assert!(matches!(parse_reader(reader), Err(Error::Io(_))));
    let mut w = DataWriter::new(Vec::new());
    assert!(
        w.write_subblock(1, |s| {
            s.write_u8(3)?;
            Err(Error::LengthOverflow)
        })
        .is_err()
    );
    assert!(w.into_inner().is_empty());
}
struct FailingReader;
impl io::Read for FailingReader {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("read failed"))
    }
}
use io::Read;
