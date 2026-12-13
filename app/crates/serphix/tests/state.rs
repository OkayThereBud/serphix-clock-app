use serphix::commands::{self as c, ScreenColor};
use serphix::state::{OnConnect, Settings, State};

fn everything() -> OnConnect {
    OnConnect {
        set_time: false,
        screen_brightness: Some(0),
        screen_color: Some(ScreenColor::Grey),
        sub_screen_color: Some(ScreenColor::Rgb { r: 1, g: 2, b: 3 }),
        hour_clock: Some(12),
        temp_unit: Some(2),
        voice_value: Some(5),
        voice_tip: Some(3),
        infrared_control: Some(true),
        chime: Some(vec![7, 8]),
    }
}

#[test]
fn only_the_time_by_default() {
    let d = OnConnect::default();
    assert!(d.set_time);
    assert!(d.commands().is_empty());
}

#[test]
fn state_file_from_before_on_connect_still_loads() {
    let mut old = serde_json::to_value(State { auto_reconnect: false, ..State::default() }).unwrap();
    old["settings"]["screen_brightness"] = 4.into();
    old.as_object_mut().unwrap().remove("on_connect").unwrap();
    let s: State = serde_json::from_value(old).unwrap();
    assert_eq!(s.on_connect, OnConnect::default());
    assert_eq!(s.settings.screen_brightness, 4);
    assert!(!s.auto_reconnect);
}

#[test]
fn round_trips_through_the_state_file() {
    let s = State { on_connect: everything(), ..State::default() };
    let back: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    assert_eq!(back.on_connect, everything());
}

#[test]
fn sends_only_what_is_switched_on() {
    let o = OnConnect { screen_brightness: Some(0), voice_value: Some(5), ..OnConnect::default() };
    assert_eq!(o.commands(), vec![c::brightness(0), c::voice_volume(5)]);
    // Turning the chime off everywhere is a real setting, not "leave it alone".
    let o = OnConnect { chime: Some(vec![]), ..OnConnect::default() };
    assert_eq!(o.commands(), vec![c::chime(&[])]);
}

#[test]
fn every_setting_has_its_command() {
    assert_eq!(
        everything().commands(),
        vec![
            c::brightness(0),
            c::screen_color(ScreenColor::Grey),
            c::sub_screen_color(ScreenColor::Rgb { r: 1, g: 2, b: 3 }),
            c::hour_clock(true),
            c::temp_unit(2),
            c::voice_volume(5),
            c::voice_type(3),
            c::infrared(true),
            c::chime(&[7, 8]),
        ]
    );
}

#[test]
fn apply_changes_only_what_is_switched_on() {
    let mut s = Settings::default();
    OnConnect { voice_value: Some(5), ..OnConnect::default() }.apply(&mut s);
    assert_eq!(s, Settings { voice_value: 5, ..Settings::default() });

    everything().apply(&mut s);
    let want = Settings {
        screen_brightness: 0,
        screen_color: ScreenColor::Grey,
        sub_screen_color: ScreenColor::Rgb { r: 1, g: 2, b: 3 },
        voice_value: 5,
        voice_tip: 3,
        temp_unit: 2,
        chime: vec![7, 8],
        infrared_control: true,
        hour_clock: 12,
    };
    assert_eq!(s, want);
}
