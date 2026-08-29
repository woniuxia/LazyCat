mod base64;
mod workspace;

use std::{cell::Cell, rc::Rc, time::Duration};

slint::include_modules!();

enum Step {
    Open(i32),
    Select(i32),
    Close(i32),
    SetProbe,
    VerifyRetained,
    VerifyIsolated,
    VerifyDestroyed,
}

// `Some(true)` only when the step's verification actually held; `None` for
// actions. Smokes treat "step never ran" as failure, never as success.
fn dispatch_step(window: &MainWindow, step: &Step) -> Option<bool> {
    match step {
        Step::Open(index) => {
            window.invoke_open_tool(*index);
            None
        }
        Step::Select(index) => {
            window.invoke_select_tab(*index);
            None
        }
        Step::Close(index) => {
            window.invoke_close_tab(*index);
            None
        }
        Step::SetProbe => {
            window.invoke_set_active_probe();
            None
        }
        Step::VerifyRetained => Some(window.invoke_active_probe_matches()),
        Step::VerifyIsolated => Some(!window.invoke_active_probe_matches()),
        Step::VerifyDestroyed => Some(!window.invoke_active_probe_matches()),
    }
}

fn run_loop_smoke(window: &MainWindow) -> anyhow::Result<()> {
    const CYCLES: usize = 100;
    let steps = Rc::new(Cell::new(0usize));
    let alive = Rc::new(Cell::new(false));
    let started = std::time::Instant::now();
    schedule_loop_step(window.as_weak(), steps, alive.clone(), CYCLES);
    slint::run_event_loop()?;
    eprintln!(
        "loop-smoke: finished {} create/destroy cycles in {:.1}s",
        CYCLES,
        started.elapsed().as_secs_f32()
    );
    anyhow::ensure!(
        alive.get(),
        "workspace stopped responding during open/close cycling"
    );
    Ok(())
}

fn schedule_loop_step(
    weak: slint::Weak<MainWindow>,
    steps: Rc<Cell<usize>>,
    alive: Rc<Cell<bool>>,
    cycles: usize,
) {
    slint::Timer::single_shot(Duration::from_millis(40), move || {
        let Some(window) = weak.upgrade() else {
            eprintln!("loop-smoke: window handle lost at step {}", steps.get());
            slint::quit_event_loop().expect("quit loop smoke event loop");
            return;
        };
        let step = steps.get();
        if step >= cycles * 2 {
            window.invoke_set_active_probe();
            let weak = weak.clone();
            slint::Timer::single_shot(Duration::from_millis(120), move || {
                if let Some(window) = weak.upgrade() {
                    alive.set(window.invoke_active_probe_matches());
                }
                slint::quit_event_loop().expect("quit loop smoke event loop");
            });
            return;
        }
        if step % 2 == 0 {
            window.invoke_close_tab(2);
        } else {
            window.invoke_open_tool(2);
        }
        steps.set(step + 1);
        if step % 25 == 0 {
            eprintln!("loop-smoke: step {}", step + 1);
        }
        schedule_loop_step(weak, steps, alive, cycles);
    });
}

fn main() -> anyhow::Result<()> {
    let window = MainWindow::new()?;
    workspace::Workspace::attach(&window)?;

    if std::env::args().any(|argument| argument == "--loop-smoke") {
        window.show()?;
        run_loop_smoke(&window)?;
        return Ok(());
    }

    if std::env::args().any(|argument| argument == "--state-smoke") {
        window.show()?;
        let retained = Rc::new(Cell::new(false));
        let isolated = Rc::new(Cell::new(false));
        for (delay, step) in [
            (1000u64, Step::Open(0)),
            (2000, Step::SetProbe),
            (3000, Step::Open(1)),
            (3500, Step::VerifyIsolated),
            (4000, Step::Select(0)),
            (5000, Step::VerifyRetained),
        ] {
            let weak = window.as_weak();
            let retained = retained.clone();
            let isolated = isolated.clone();
            slint::Timer::single_shot(Duration::from_millis(delay), move || {
                if let Some(window) = weak.upgrade() {
                    if let Some(true) = dispatch_step(&window, &step) {
                        if matches!(step, Step::VerifyRetained) {
                            retained.set(true);
                        }
                        if matches!(step, Step::VerifyIsolated) {
                            isolated.set(true);
                        }
                    }
                }
            });
        }
        slint::Timer::single_shot(Duration::from_millis(6000), || {
            slint::quit_event_loop().expect("quit state smoke event loop");
        });
        slint::run_event_loop()?;
        anyhow::ensure!(
            isolated.get(),
            "pages share one state store; the probe leaked across tabs"
        );
        anyhow::ensure!(
            retained.get(),
            "state was not retained across tab switches"
        );
        return Ok(());
    }

    if std::env::args().any(|argument| argument == "--cycle-smoke") {
        window.show()?;
        let destroyed = Rc::new(Cell::new(false));
        for (delay, step) in [
            (1000u64, Step::Open(0)),
            (2000, Step::SetProbe),
            (3000, Step::Open(1)),
            (4000, Step::Close(0)),
            (5000, Step::Open(0)),
            (6000, Step::VerifyDestroyed),
        ] {
            let weak = window.as_weak();
            let destroyed = destroyed.clone();
            slint::Timer::single_shot(Duration::from_millis(delay), move || {
                if let Some(window) = weak.upgrade() {
                    if let Some(true) = dispatch_step(&window, &step) {
                        destroyed.set(true);
                    }
                }
            });
        }
        slint::Timer::single_shot(Duration::from_millis(7000), || {
            slint::quit_event_loop().expect("quit cycle smoke event loop");
        });
        slint::run_event_loop()?;
        anyhow::ensure!(
            destroyed.get(),
            "closed tab kept its probe state, or the verification step never ran"
        );
        return Ok(());
    }

    if std::env::args().any(|argument| argument == "--focus-smoke") {
        window.show()?;
        let weak = window.as_weak();
        for (delay, action) in [
            (100, (Some(0), false)),
            (250, (None, true)),
            (400, (Some(1), false)),
            (550, (None, true)),
            (700, (Some(2), false)),
            (850, (None, true)),
            (1000, (Some(0), false)),
        ] {
            let weak = weak.clone();
            slint::Timer::single_shot(Duration::from_millis(delay), move || {
                if let Some(window) = weak.upgrade() {
                    if let Some(index) = action.0 {
                        window.invoke_open_tool(index);
                    }
                    if action.1 {
                        window.invoke_focus_active_probe();
                    }
                }
            });
        }
        slint::Timer::single_shot(Duration::from_millis(1300), || {
            slint::quit_event_loop().expect("quit focus smoke event loop");
        });
        slint::run_event_loop()?;
        return Ok(());
    }

    if std::env::args().any(|argument| argument == "--startup-smoke") {
        window.show()?;
        let weak = window.as_weak();
        for index in 0..12 {
            let weak = weak.clone();
            slint::Timer::single_shot(Duration::from_millis(100 + index * 50), move || {
                if let Some(window) = weak.upgrade() {
                    window.invoke_open_tool(index as i32);
                }
            });
        }
        slint::Timer::single_shot(Duration::from_millis(800), || {
            slint::quit_event_loop().expect("quit startup smoke event loop");
        });
        slint::run_event_loop()?;
        return Ok(());
    }

    window.run()?;
    Ok(())
}
