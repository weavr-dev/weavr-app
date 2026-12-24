use weavr_app_model::mac::{LIGHT, LIGHTS_LEFT, bar_left};

#[test]
fn the_title_bar_makes_room_only_where_macos_draws_its_buttons() {
    // Three buttons and what is between them.
    assert!(bar_left(true, false, 14.) > LIGHTS_LEFT + 3. * LIGHT + 2. * 9.);
    assert_eq!(bar_left(true, true, 14.), 14.);
    assert_eq!([bar_left(false, false, 14.), bar_left(false, true, 12.)], [14., 12.]);
}
