#[test]
fn mistakes_point_at_the_markup() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
