use super::*;
use crate::ui::tests::SAMPLE;
use crate::ui::tests::{IGNITION, calibration};
use janvar_editor::firmware::Image;

#[test]
fn projected_point_selects_the_same_node_for_editing_and_reopening() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let (catalog, _) = crate::ui::firmware::bundled_reference(image.profile()).unwrap();
    let table = calibration(&image, &catalog, IGNITION);
    let projector = Projector {
        center: Pos2::ZERO,
        scale: 300.0,
        azimuth: (-0.55_f32).sin_cos(),
        elevation: 0.64_f32.sin_cos(),
    };
    let values: Vec<_> = (0..table.count())
        .map(|index| table.value(&image, index).unwrap())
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
    let chosen = table.shape()[0] + 1;
    let selected = hit_node(points.iter().copied(), points[chosen]).unwrap();
    assert_eq!(selected, chosen);
    assert_eq!(
        hit_node(points.into_iter(), Pos2::new(10000.0, 10000.0)),
        None
    );
    table.set(&mut image, selected, -25.5).unwrap();

    let decoded = Image::new(image.to_bin()).unwrap();
    assert_eq!(table.value(&decoded, chosen), Some(-25.5));
    assert_eq!(decoded.bytes()[0x6AD9], 0xCD);
}
