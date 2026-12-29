//! Modules, equipment, fuel, heat, thrusters and freight.
use nominal::{
    modules::{all, catalog},
    parts::Design,
};
#[test]
fn catalog_is_clean() {
    assert!(catalog().errors.is_empty(), "{:#?}", catalog().errors);
    for m in all() {
        assert!(!m.note.is_empty(), "{m:?} needs a note");
        assert!(m.name.len() <= 16, "{m:?} name is cut off in the yard");
        assert!(m.name.is_ascii() && m.note.is_ascii());
    }
}
/// Ships saved before equipment and runs existed.
#[test]
fn old_saves_load() {
    let d = Design::from_text("BRIDGE 0 0 0 0\nHALLWAY 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0");
    assert_eq!(d.unwrap().ready(), Ok(()));
}
