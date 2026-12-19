use pe_theme::{
    SLOT_FACE_BG, SLOT_TEXT_PRIMARY, ThemeId, contrast_ratio, palette_for, theme_color_slot_bgr,
    theme_from_name,
};

#[test]
fn all_four_themes_pass_strict_wcag_contrast_guarantees() {
    let all = [
        ThemeId::BlackClassic,
        ThemeId::WhiteClassic,
        ThemeId::PinkBlack,
        ThemeId::PinkWhite,
    ];
    for id in all {
        let p = palette_for(id);
        let name = id.display_name();
        let primary_face = contrast_ratio(p.text_primary, p.face_bg);
        let primary_ctrl = contrast_ratio(p.text_primary, p.ctrl_bg);
        let secondary_face = contrast_ratio(p.text_secondary, p.face_bg);
        let sel_ratio = contrast_ratio(p.selection_text, p.selection_bg);
        let status_ratio = contrast_ratio(p.status_text, p.status_bg_bottom);
        let seek_ratio = contrast_ratio(p.seek_text, p.seek_bg_bottom);
        let hud_ratio = contrast_ratio(p.hud_primary, p.toolbar_bg_bottom);
        let btn_ratio = contrast_ratio(p.text_primary, p.btn_face);

        assert!(
            primary_face >= 7.0,
            "{name} primary/face contrast too low: {primary_face:.2}"
        );
        assert!(
            primary_ctrl >= 7.0,
            "{name} primary/ctrl contrast too low: {primary_ctrl:.2}"
        );
        assert!(
            secondary_face >= 4.5,
            "{name} secondary/face contrast too low: {secondary_face:.2}"
        );
        assert!(
            sel_ratio >= 4.5,
            "{name} selection contrast too low: {sel_ratio:.2}"
        );
        assert!(
            status_ratio >= 7.0,
            "{name} status contrast too low: {status_ratio:.2}"
        );
        assert!(
            seek_ratio >= 6.0,
            "{name} seek contrast too low: {seek_ratio:.2}"
        );
        assert!(
            hud_ratio >= 4.5,
            "{name} hud/toolbar contrast too low: {hud_ratio:.2}"
        );
        assert!(
            btn_ratio >= 6.5,
            "{name} text/btn contrast too low: {btn_ratio:.2}"
        );
    }
}

#[test]
fn theme_metadata_and_slot_colorref_match_expectations() {
    assert!(ThemeId::BlackClassic.is_dark());
    assert!(!ThemeId::WhiteClassic.is_dark());
    assert!(ThemeId::PinkBlack.is_dark());
    assert!(!ThemeId::PinkWhite.is_dark());
    assert!(ThemeId::PinkWhite.has_gradient_header());
    assert!(!ThemeId::WhiteClassic.has_gradient_header());

    assert_eq!(
        theme_from_name("black_classic"),
        Some(ThemeId::BlackClassic)
    );
    assert_eq!(
        theme_from_name("white_classic"),
        Some(ThemeId::WhiteClassic)
    );
    assert_eq!(theme_from_name("pink_black"), Some(ThemeId::PinkBlack));
    assert_eq!(theme_from_name("pink_white"), Some(ThemeId::PinkWhite));
    assert_eq!(theme_from_name("unknown_xyz"), None);

    let pink_white_face = theme_color_slot_bgr(3, SLOT_FACE_BG);
    let pink_white_text = theme_color_slot_bgr(3, SLOT_TEXT_PRIMARY);
    assert_ne!(pink_white_face, pink_white_text);
    assert_eq!(
        pink_white_face,
        palette_for(ThemeId::PinkWhite).face_bg.to_colorref_bgr()
    );
}
