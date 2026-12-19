use pe_ui_nav::{
    ControlKind, NavAction, NavKey, NavZone, RANGE_SEEK_COALESCE_MS, RANGE_SEEK_MEDIUM_SECS,
    RANGE_SEEK_SMALL_SECS, format_search_card, range_preset, route_options_key, truncate_ellipsis,
};

#[test]
fn search_box_and_list_up_down_left_right_navigation_works_cleanly() {
    assert_eq!(
        route_options_key(
            NavZone::SearchEdit,
            NavKey::Down,
            5,
            -1,
            ControlKind::TextEdit,
            true,
            false
        ),
        NavAction::SelectSearchRow(0)
    );
    assert_eq!(
        route_options_key(
            NavZone::SearchList,
            NavKey::Down,
            5,
            4,
            ControlKind::List,
            true,
            false
        ),
        NavAction::SelectSearchRow(0)
    );
    assert_eq!(
        route_options_key(
            NavZone::SearchList,
            NavKey::Up,
            5,
            0,
            ControlKind::List,
            true,
            false
        ),
        NavAction::FocusSearchEdit
    );
    assert_eq!(
        route_options_key(
            NavZone::SearchList,
            NavKey::Right,
            5,
            2,
            ControlKind::List,
            true,
            false
        ),
        NavAction::ActivateSearchRow(2)
    );
    assert_eq!(
        route_options_key(
            NavZone::SearchList,
            NavKey::Enter,
            5,
            2,
            ControlKind::List,
            true,
            false
        ),
        NavAction::ActivateSearchRow(2)
    );
    assert_eq!(
        route_options_key(
            NavZone::SearchEdit,
            NavKey::Escape,
            5,
            0,
            ControlKind::TextEdit,
            true,
            false
        ),
        NavAction::ClearSearch
    );
}

#[test]
fn options_page_controls_toggle_step_and_switch_panes() {
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Space,
            0,
            -1,
            ControlKind::Checkbox,
            false,
            false
        ),
        NavAction::ToggleControl
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Enter,
            0,
            -1,
            ControlKind::Checkbox,
            false,
            false
        ),
        NavAction::ToggleControl
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Left,
            0,
            -1,
            ControlKind::Checkbox,
            false,
            false
        ),
        NavAction::FocusLeftPane
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Up,
            0,
            -1,
            ControlKind::NumericEdit,
            false,
            false
        ),
        NavAction::StepNumeric(1)
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Right,
            0,
            -1,
            ControlKind::NumericEdit,
            false,
            false
        ),
        NavAction::StepNumeric(1)
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Enter,
            0,
            -1,
            ControlKind::NumericEdit,
            false,
            false
        ),
        NavAction::EnterDirectValueEdit
    );
    assert_eq!(
        route_options_key(
            NavZone::PageControl,
            NavKey::Left,
            0,
            -1,
            ControlKind::Slider,
            false,
            false
        ),
        NavAction::AdjustSlider(-1)
    );
}

#[test]
fn bounded_numeric_stepping_and_clamping_never_exceeds_limits() {
    let small = range_preset(RANGE_SEEK_SMALL_SECS);
    assert!((small.step_value(1.0, 1, false) - 1.5).abs() < 1e-6);
    assert!((small.step_value(0.2, -1, false) - 0.1).abs() < 1e-6);
    assert!((small.parse_and_clamp("99999", 1.0) - 3600.0).abs() < 1e-6);
    assert!((small.parse_and_clamp("not-a-number", 2.5) - 2.5).abs() < 1e-6);
    assert_eq!(small.format_value(1.0), "1");
    assert_eq!(small.format_value(1.5), "1.5");

    let med = range_preset(RANGE_SEEK_MEDIUM_SECS);
    assert!((med.step_value(5.0, 1, true) - 10.0).abs() < 1e-6);

    let delay = range_preset(RANGE_SEEK_COALESCE_MS);
    assert!((delay.step_value(495.0, 1, true) - 500.0).abs() < 1e-6);
    assert!((delay.step_value(10.0, -1, true) - 0.0).abs() < 1e-6);
}

#[test]
fn search_card_formatting_prevents_ugly_mid_label_clipping() {
    let (title, sub) = format_search_card(
        "Repeat & Seek Delay with Extra Long Title",
        "MPC-PE",
        "Configure seek debounce timing and loop delay",
        28,
        36,
    );
    assert!(title.chars().count() <= 28);
    assert!(title.ends_with('\u{2026}'));
    assert!(sub.chars().count() <= 36);
    assert!(sub.starts_with("MPC-PE \u{00B7} "));
    assert_eq!(truncate_ellipsis("Short", 20), "Short");
}
