use super::*;

#[test]
fn zoomed_curve_keeps_the_selected_node_visible_at_both_ends() {
    assert_eq!(visible_nodes(39, 25, true), 0..39);
    assert_eq!(visible_nodes(39, 0, false), 0..20);
    assert_eq!(visible_nodes(39, 15, false), 5..25);
    assert_eq!(visible_nodes(39, 38, false), 19..39);
    assert_eq!(visible_nodes(2, 1, false), 0..2);
}
