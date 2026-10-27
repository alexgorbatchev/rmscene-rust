use rmscene::*;

#[test]
fn go_generated_scene_binary_and_svg_match() {
    let bytes = include_bytes!("fixtures/go-scene.rm");
    let scene = parse(bytes).unwrap();
    assert_eq!(scene.blocks.len(), 39);
    assert_eq!(scene.to_bytes().unwrap(), bytes);
    assert_eq!(
        scene.to_svg(&SvgOptions::default()),
        include_str!("fixtures/go-scene.svg")
    );
    assert_eq!(scene.lines().count(), 32);
    assert_eq!(scene.highlighters().count(), 6);
}

#[test]
fn svg_options_empty_scenes_and_negative_coordinates() {
    let options = SvgOptions {
        width_pt: 100.0,
        height_pt: 200.0,
        view_box: Some("0 0 100 200\"<&".to_owned()),
        highlighter_opacity: 0.2,
        highlighter_width: 8.0,
    };
    let empty = render_rm_to_svg(&[], &options).unwrap();
    assert!(empty.contains("width=\"100.000\""));
    assert!(empty.contains("viewBox=\"0 0 100 200&quot;&lt;&amp;\""));
    assert!(empty.ends_with("></svg>"));
    assert!(render_rm_to_svg(b"wrong header", &options).is_err());
    let mut line = Line {
        tool: PenTool(1),
        points: vec![
            Point {
                x: 1.0,
                y: 1.0,
                ..Point::default()
            },
            Point {
                x: -1.0,
                y: -1.0,
                ..Point::default()
            },
            Point {
                x: 2.0,
                y: 2.0,
                ..Point::default()
            },
        ],
        ..Line::default()
    };
    let item = |line: Line| {
        Block::new(BlockData::Line(LineItem {
            item: Item {
                value: Some(line),
                ..Item::default()
            },
            ..LineItem::default()
        }))
    };
    let svg = Scene {
        blocks: vec![item(line.clone())],
    }
    .to_svg(&options);
    assert_eq!(svg.matches("<polyline").count(), 2);
    assert_eq!(svg.matches("\" />").count(), 2);
    assert!(svg.contains("points=\"-0.319,-0.319 0.637,0.637 "));
    line.tool = PenTool(18);
    let svg = Scene {
        blocks: vec![item(line.clone())],
    }
    .to_svg(&options);
    assert!(svg.contains("stroke-opacity=\"0.20\""));
    assert!(svg.contains("stroke-width=\"8.0\""));
    line.points.clear();
    assert!(
        !Scene {
            blocks: vec![item(line)]
        }
        .to_svg(&options)
        .contains("<polyline")
    );
}
