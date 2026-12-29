use lan_host::input::{InputInjector, MockInjector};
use lan_protocol::input::{code_to_vk, InputEvent, KeyModifiers, MouseButton};

#[test]
fn input_serialization_matches_host_injector() {
    let events = vec![
        InputEvent::MouseMove {
            x: 0.25,
            y: 0.75,
            abs: true,
        },
        InputEvent::MouseRel { dx: 4.0, dy: -2.0 },
        InputEvent::MouseBtn {
            btn: MouseButton::Left,
            down: true,
            x: Some(0.25),
            y: Some(0.75),
        },
        InputEvent::Wheel { dx: 0, dy: -120 },
        InputEvent::Key {
            code: "KeyV".into(),
            down: true,
            mods: KeyModifiers {
                ctrl: true,
                alt: false,
                shift: false,
                meta: false,
            },
            vk: None,
        },
        InputEvent::ReleaseAll,
    ];

    let mut injector = MockInjector::new((1920, 1080));
    for ev in &events {
        let json = ev.to_json().unwrap();
        let parsed = InputEvent::from_json(&json).unwrap();
        injector.inject(parsed).unwrap();
    }
    let recorded = injector.snapshot();
    assert_eq!(recorded.len(), events.len());
    assert_eq!(code_to_vk("KeyV"), Some(0x56));
}

#[test]
fn absolute_coordinates_are_normalized() {
    let mut injector = MockInjector::new((800, 600));
    injector
        .inject(InputEvent::MouseMove {
            x: 2.0,
            y: -1.0,
            abs: true,
        })
        .unwrap();
    match &injector.snapshot()[0] {
        InputEvent::MouseMove { x, y, abs } => {
            assert!(*abs);
            assert_eq!(*x, 1.0);
            assert_eq!(*y, 0.0);
        }
        other => panic!("{other:?}"),
    }
}
