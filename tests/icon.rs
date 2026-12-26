//! The window icon is Luxview's own and decodes to real pixels.

#[test]
fn the_window_icon_decodes_to_a_square_image() {
    let icon = luxview::app::window_icon();
    assert!(icon.width > 0 && icon.width == icon.height, "{}x{}", icon.width, icon.height);
    assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    assert!(icon.rgba.chunks(4).any(|px| px[3] > 0), "the icon is fully transparent");
}
