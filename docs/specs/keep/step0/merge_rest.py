"""Step 0 for crates/control and crates/evals: they compile, and nothing new happens. Run it in the folder that holds both."""
def edit(f,subs):
    s=open(f).read()
    for x,y in subs:
        assert s.count(x)==1,(f,x,s.count(x)); s=s.replace(x,y)
    open(f,'w').write(s)
edit('control/src/control.rs',[('''            since_key,
            since_touch,
        }''','''            since_key,
            since_touch,
            left: takeover::let_go(false),
            right: takeover::let_go(true),
            pointer: crate::hand::pointer().unwrap_or_default(),
        }'''),
 ('''            Input::Key { app, keys } => {
                let chord = Chord::parse(&keys)?;''','''            Input::Drag { .. }
            | Input::Select { .. }
            | Input::Slide { .. }
            | Input::Hover { .. } => Err(ControlError::Failed {
                message: "that is not possible yet".into(),
            }),
            Input::Key { app, keys } => {
                let chord = Chord::parse(&keys)?;''')])
edit('control/src/takeover.rs',[('''fn sample() -> Sample {''','''/// How often a button was let go since the Mac started. A count cannot miss a tap between two looks.
pub(crate) fn let_go(right: bool) -> u32 {
    let kind = if right {
        CGEventType::RightMouseUp
    } else {
        CGEventType::LeftMouseUp
    };
    CGEventSource::counter_for_event_type(CGEventSourceStateID::HIDSystemState, kind)
}

fn sample() -> Sample {''')])
edit('evals/src/run.rs',[('''        planner: meter.clone(),
    };''','''        planner: meter.clone(),
        draw: Arc::new(contract::NoDraw),
        shelf: Arc::<contract::keep::Drawer>::default(),
    };''')])
edit('evals/src/sim/bridge.rs',[('''            since_touch: Duration::MAX,
        }''','''            since_touch: Duration::MAX,
            ..Entry::default()
        }'''),('''            Input::Media { .. } => Ok(Effect::Unknown),
''','''            Input::Media { .. } => Ok(Effect::Unknown),
            Input::Drag { .. }
            | Input::Select { .. }
            | Input::Slide { .. }
            | Input::Hover { .. } => Err(ControlError::Failed {
                message: "that is not possible yet".into(),
            }),
''')])
