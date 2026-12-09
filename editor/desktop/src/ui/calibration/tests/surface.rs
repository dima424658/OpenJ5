use super::*;
use crate::demo::SAMPLE;
use janvar_editor::firmware::TableCell;

#[test]
fn projected_point_selects_the_same_node_for_editing_and_reopening() {
    let parameter = Parameter::Ignition;
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let projector = Projector {
        center: Pos2::ZERO,
        scale: 300.0,
        azimuth: (-0.55_f32).sin_cos(),
        elevation: 0.64_f32.sin_cos(),
    };
    let values: Vec<_> = (0..parameter.count())
        .map(|index| image.value(parameter, index).unwrap())
        .collect();
    let (min, max) = theme::value_range(&values);
    let points: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(index, &value)| {
            node_position(
                &projector,
                [16, 16],
                index,
                theme::normalize(value, min, max),
            )
            .0
        })
        .collect();
    let chosen = TableCell::new(1, 1, parameter).unwrap().index();
    let selected = hit_node(points.iter().copied(), points[chosen]).unwrap();
    assert_eq!(selected, chosen);
    assert_eq!(
        hit_node(points.into_iter(), Pos2::new(10000.0, 10000.0)),
        None
    );
    image.set(parameter, selected, -25.5).unwrap();

    let decoded = Image::new(image.to_bin()).unwrap();
    assert_eq!(decoded.value(parameter, chosen), Some(-25.5));
    assert_eq!(decoded.bytes()[0x6AD9], 0xCD);
}
