use oddlang_std_text::{pointer_string, prepend};

#[test]
fn selects_and_formats_sensor_readings() {
    let reading = pointer_string(r#"{"~/":["21°C"]}"#.into(), "/~0~1/0").unwrap();
    assert_eq!(prepend(reading, "温度 ").unwrap(), "温度 21°C");
    assert_eq!(pointer_string(r#""root""#.into(), "").unwrap(), "root");
    assert_eq!(pointer_string("{".into(), ""), Err("invalid JSON document"));
    for pointer in ["/missing", "/n"] {
        assert_eq!(
            pointer_string(r#"{"n":2}"#.into(), pointer),
            Err("expected a string at the selected pointer")
        );
    }
}
