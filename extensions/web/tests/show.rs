use mozaic_test::Rig;
use mozaic_web::Show;
use mozaic_wit_json::WitResult;

#[test]
#[ignore = "loads the built web extension, which the real tier builds"]
fn a_page_opens_beside_the_panel_it_was_asked_on_unless_told_where() {
    let rig = Rig::new(&["extensions/web"]);
    for beside in [None, Some("panel:other".to_owned())] {
        let shown = rig.request(
            "panel:claude",
            &Show {
                url: "localhost:4201".to_owned(),
                beside,
            },
        );
        assert_eq!(shown, WitResult::Ok { value: () });
    }
    let besides: Vec<Option<String>> = rig
        .shown_panels()
        .into_iter()
        .map(|panel| panel.beside)
        .collect();
    assert_eq!(
        besides,
        [
            Some("panel:claude".to_owned()),
            Some("panel:other".to_owned())
        ]
    );
}
