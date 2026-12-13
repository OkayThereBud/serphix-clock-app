//! Golden byte tests: each expected frame is what the Android app's builders produce.

use std::time::Duration;

use chrono::NaiveDate;
use serde_json::json;
use serphix::commands::*;
use serphix::protocol::*;
use serphix::state::{plan_from_message, Settings, State};

fn body(t: &Transmission) -> String {
    let f = t.frame();
    String::from_utf8(f[4..].to_vec()).unwrap()
}

fn header(t: &Transmission) -> [u8; 4] {
    t.frame()[..4].try_into().unwrap()
}

#[test]
fn stopwatch_frame() {
    let t = stopwatch(RunState::Run);
    let mut want = vec![0x7F, 0x01, 0x00, 15];
    want.extend_from_slice(br#"{"stopwatch":1}"#);
    assert_eq!(t.frame(), want);
    assert_eq!(body(&stopwatch(RunState::Pause)), r#"{"stopwatch":2}"#);
    assert_eq!(body(&stopwatch(RunState::Exit)), r#"{"stopwatch":0}"#);
}

#[test]
fn pacing_matches_app() {
    let t = stopwatch(RunState::Run); // 19 bytes
    assert_eq!(t.writes.len(), 2);
    assert!(t.writes[0].data.is_empty());
    assert_eq!(t.writes[0].pause_after, Duration::from_millis(20));
    assert_eq!(t.writes[1].data.len(), 19);

    let long = countdown(RunState::Run, 1, 10, 59);
    assert!(long.writes[1..].iter().all(|w| w.data.len() <= 20 && w.pause_after == Duration::from_millis(20)));
    assert!(long.writes[1..long.writes.len() - 1].iter().all(|w| w.data.len() == 20));
}

#[test]
fn length_field_is_seven_bit() {
    let names: Vec<String> = (0..8).map(|i| format!("Exercise number {i}")).collect();
    let t = start_tabata(&Tabata {
        exercise_time: 20,
        reset_time: 10,
        action_num: 8,
        exercise_round: 3,
        round_interval: 100,
        exercise_name: names,
    });
    let len = body(&t).len();
    assert!(len > 128);
    let h = header(&t);
    assert_eq!((h[2] as usize) * 128 + h[3] as usize, len);
    assert!(h[3] < 128);
}

#[test]
fn countdown_body() {
    assert_eq!(
        body(&countdown(RunState::Pause, 0, 5, 30)),
        r#"{"count_down":{"switch_count_down":2,"hour":0,"minute":5,"second":30}}"#
    );
}

#[test]
fn settime_body() {
    // 2026-12-03 is a Thursday → week 4.
    let now = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(14, 5, 9).unwrap();
    let t = set_time(now);
    assert_eq!(t.cmd, 0x04);
    assert_eq!(body(&t), r#"{"settime":{"year":2026,"month":12,"day":3,"hour":14,"minute":5,"second":9,"week":4}}"#);
    let sunday = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(0, 0, 0).unwrap();
    assert!(body(&set_time(sunday)).ends_with(r#""week":0}}"#));
}

#[test]
fn alarms_only_send_enabled() {
    let on = Alarm {
        switch_alarm_clock: 1,
        time: 730,
        reminders: [0; 4],
        repeat: repeat_in_app_order(&[8, 1, 7]),
        prompt_tone: Tone::Beep.wire().into(),
    };
    let off = Alarm { switch_alarm_clock: 0, time: 900, ..on.clone() };
    let t = alarms(&[on, off]);
    assert_eq!(t.cmd, 0x03);
    assert_eq!(
        body(&t),
        r#"{"alarm_clock":[{"switch_alarm_clock":1,"time":730,"reminders":[0,0,0,0],"repeat":[7,1,8],"prompt_tone":"Bright"}]}"#
    );
}

#[test]
fn tone_names() {
    for t in [Tone::Beep, Tone::Vibration, Tone::Nature, Tone::Recording] {
        assert_eq!(Tone::from_wire(t.wire()), t);
    }
    assert_eq!(Tone::Vibration.wire(), "Beep");
}

#[test]
fn workout_bodies() {
    let tabata = Tabata {
        exercise_time: 20,
        reset_time: 10,
        action_num: 2,
        exercise_round: 1,
        round_interval: 10,
        exercise_name: vec!["Action1".into(), "Action2".into()],
    };
    let t = start_tabata(&tabata);
    assert_eq!(t.cmd, 0x11);
    assert_eq!(
        body(&t),
        r#"{"tabata":{"tabata_switch":1,"exercise_time":20,"reset_time":10,"action_num":2,"exercise_round":1,"round_interval":10,"exercise_name":["Action1","Action2"]}}"#
    );
    assert_eq!(
        body(&start_emom(&Emom { exercise_time: 100, exercise_round: 10 })),
        r#"{"emom":{"emom_switch":1,"exercise_time":100,"exercise_round":10}}"#
    );
    assert_eq!(
        body(&start_amrap(&Amrap { exercise_time: 1000, exercise_round: 3, round_interval: 30 })),
        r#"{"amrap":{"amrap_switch":1,"exercise_time":1000,"exercise_round":3,"round_interval":30}}"#
    );

    let save = save_plan(3, &Plan::Tabata(tabata));
    assert_eq!(save.cmd, 0x14);
    assert_eq!(
        body(&save),
        r#"{"exercise_plan03":{"tabata_switch":0,"exercise_time":20,"reset_time":10,"action_num":2,"exercise_round":1,"round_interval":10,"exercise_name":["Action1","Action2"],"exercise_num":3}}"#
    );
}

#[test]
fn custom_plan_bodies() {
    let plan = CustomPlan {
        preparation_time: 10,
        exercise_name: "".into(),
        exercise_round: 2,
        round_interval: 30,
        exercise_item: vec![
            PlanItem { item_name: "Push ups".into(), item_time: 100, item_type: 1 },
            PlanItem { item_name: "Rest".into(), item_time: 30, item_type: 2 },
        ],
    };
    let items = r#""exercise_item":[{"item_name":"Push ups","item_time":100,"item_type":1},{"item_name":"Rest","item_time":30,"item_type":2}]"#;
    let start = start_custom(&plan);
    assert_eq!(start.cmd, 0x15);
    assert_eq!(
        body(&start),
        format!(r#"{{"exercise_plan00":{{"preparation_time":10,"exercise_name":"Custom Mode","exercise_round":2,"round_interval":30,{items}}}}}"#)
    );
    let save = save_plan(9, &Plan::Custom(plan.clone()));
    assert_eq!(
        body(&save),
        format!(r#"{{"exercise_plan09":{{"preparation_time":10,"exercise_num":9,"exercise_name":"Custom Mode","exercise_round":2,"round_interval":30,{items}}}}}"#)
    );
    // Round trip through what the clock reports.
    let back = Plan::from_slot_body(&Plan::Custom(plan.clone()).slot_body(9)).unwrap();
    assert_eq!(back, Plan::Custom(CustomPlan { exercise_name: "Custom Mode".into(), ..plan }));
}

#[test]
fn plan_list_bodies() {
    let mut slots: [Option<serde_json::Value>; 9] = Default::default();
    slots[0] = Some(json!({"emom_switch":0,"exercise_time":20,"exercise_round":10,"exercise_num":1}));
    let t = reorder_plans(&slots);
    assert_eq!(t.cmd, 0x14);
    assert_eq!(
        body(&t),
        r#"{"exercise_plan":["{\"emom_switch\":0,\"exercise_time\":20,\"exercise_round\":10,\"exercise_num\":1}","{}","{}","{}","{}","{}","{}","{}","{}"]}"#
    );
    assert_eq!(body(&delete_plan(4)), r#"{"exercise_num":4}"#);
    assert_eq!(delete_plan(4).cmd, 0x4C);
}

#[test]
fn settings_commands() {
    assert_eq!(body(&brightness(9)), r#"{"screen_brightness":5}"#);
    assert_eq!(body(&screen_color(ScreenColor::Rgb { r: 255, g: 128, b: 0 })), r#"{"screen_color":[255,128,0]}"#);
    assert_eq!(body(&sub_screen_color(ScreenColor::Grey)), r#"{"sub_screen_color":[256,256,256]}"#);
    assert_eq!(sub_screen_color(ScreenColor::Grey).cmd, 0x2D);
    assert_eq!(body(&screen_color(ScreenColor::Gradient)), r#"{"screen_color":[257,257,257]}"#);
    assert_eq!(body(&voice_volume(3)), r#"{"voice_value":3}"#);
    assert_eq!(body(&voice_type(3)), r#"{"voice_tip":3}"#);
    assert_eq!(body(&temp_unit(2)), r#"{"temp_unit":2}"#);
    assert_eq!(body(&chime(&[19, 7, 7, 0, 23])), r#"{"chime":[100,800,2000,2400]}"#);
    assert_eq!(chime_hours(&[100, 800, 2400]), vec![0, 7, 23]);
    assert_eq!(body(&infrared(true)), r#"{"infrared_control":1}"#);
    assert_eq!(body(&hour_clock(true)), r#"{"hour_clock":12}"#);
    assert_eq!(body(&workout_control(WorkoutControl::PauseResume)), r#"{"all_back":2}"#);
    assert_eq!(workout_control(WorkoutControl::Back).cmd, 0x3A);
    assert_eq!(play_voice(2).cmd, 0x37);
    assert_eq!(body(&play_voice(2)), r#"{"play":1}"#);
}

#[test]
fn voice_upload_frame() {
    let data: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
    let t = upload_voice(3, &data);
    assert_eq!(t.cmd, 0x33);
    assert!(t.writes[0].data.is_empty());
    assert_eq!(t.writes[1].data, vec![0x7F, 0x33, 0, 0, 2, 44]); // 300 = 2*128 + 44
    assert_eq!(t.writes[2].data.len(), 20);
    assert_eq!(t.frame()[6..], data[..]);
    assert_eq!(length_digits(128usize.pow(3) + 5), [1, 0, 0, 5]);
}

#[test]
fn standby_image_frame() {
    let px = vec![0xAB; 320 * 480 * 2];
    let t = standby_image(&px);
    assert_eq!(t.cmd, 0x24);
    assert!(t.writes[0].data.is_empty());
    assert_eq!(t.writes[1].data[..2], [0x7F, 0x24]);
    assert_eq!(t.frame().len(), 2 + 307_200);
}

#[test]
fn reassembles_split_notifications() {
    let json = r#"{"setting":{"screen_brightness":4,"screen_color":[256,256,256],"chime":[900],"hour_clock":12}}"#;
    let mut frame = vec![0x7F, 0x40, (json.len() / 128) as u8, (json.len() % 128) as u8];
    frame.extend_from_slice(json.as_bytes());
    let mut asm = Reassembler::new();
    let chunks: Vec<&[u8]> = frame.chunks(20).collect();
    for c in &chunks[..chunks.len() - 1] {
        assert!(asm.push(c).is_none());
    }
    let Some(Incoming::Settings(v)) = asm.push(chunks[chunks.len() - 1]) else { panic!("no settings") };
    let mut s = Settings::default();
    s.apply(&v);
    assert_eq!(s.screen_brightness, 4);
    assert_eq!(s.screen_color, ScreenColor::Grey);
    assert_eq!(s.chime, vec![8]);
    assert_eq!(s.hour_clock, 12);
}

#[test]
fn single_notification_frame_completes() {
    let json = br#"{"timer":{"alarm_clock":[]}}"#;
    let mut frame = vec![0x7F, 0x41, 0, json.len() as u8];
    frame.extend_from_slice(json);
    let mut asm = Reassembler::new();
    assert!(matches!(asm.push(&frame), Some(Incoming::Alarms(_))));
    assert_eq!(asm.push(&[0x7F, 0x50]), Some(Incoming::DisconnectRequest));
}

#[test]
fn plan_slots_map() {
    let json = br#"{"serfix":{"exercise_plan":[{"amrap_switch":0,"exercise_time":20,"exercise_round":10,"round_interval":10,"exercise_num":9}]}}"#;
    let mut frame = vec![0x7F, 0x4B, (json.len() / 128) as u8, (json.len() % 128) as u8];
    frame.extend_from_slice(json);
    let mut asm = Reassembler::new();
    let mut got = None;
    for c in frame.chunks(20) {
        got = got.or(asm.push(c));
    }
    let Some(Incoming::Plan { slot, body }) = got else { panic!("no plan") };
    assert_eq!(slot, 9);
    let mut state = State::default();
    state.apply_plan(slot, &body);
    let plan = Plan::from_slot_body(state.plans[8].as_ref().unwrap()).unwrap();
    assert!(matches!(plan, Plan::Amrap(_)));
    // Empty slots arrive as "{}".
    assert_eq!(plan_from_message(&json!({"serfix":{"exercise_plan":["{}"]}})), None);
}

#[test]
fn alarm_list_keeps_local_disabled() {
    let mut state = State::default();
    state.alarms.push(Alarm { switch_alarm_clock: 0, time: 600, reminders: [0; 4], repeat: vec![8], prompt_tone: "Beep".into() });
    state.alarms.push(Alarm { switch_alarm_clock: 1, time: 700, reminders: [0; 4], repeat: vec![8], prompt_tone: "Beep".into() });
    state.apply_alarms(&json!({"timer":{"alarm_clock":[
        {"switch_alarm_clock":1,"time":800,"reminders":[20,26,12,24],"repeat":[],"prompt_tone":"Deep"}
    ]}}));
    let times: Vec<u32> = state.alarms.iter().map(|a| a.time).collect();
    assert_eq!(times, vec![600, 800]);
}

#[test]
fn mmss_helpers() {
    assert_eq!(mmss(1, 30), 130);
    assert_eq!(split_mmss(130), (1, 30));
    assert_eq!(hex(&[0x7F, 0x01]), "7f 01");
}

#[test]
fn raw_bytes_are_sent_as_given() {
    let data: Vec<u8> = (0..25).collect();
    let t = serphix::protocol::raw_bytes("probe", &data);
    assert_eq!(t.writes.len(), 3);
    assert!(t.writes[0].data.is_empty());
    assert_eq!(t.writes[1].data.len(), 20);
    assert_eq!(t.frame(), data);
    assert_eq!(t.cmd, 1);
}
