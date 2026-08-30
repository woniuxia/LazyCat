mod base64;
mod todo_model;
mod todo_store;
mod workspace;

use std::{cell::Cell, rc::Rc, time::Duration};

use anyhow::{Context, anyhow};

use slint::Model;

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

fn run_todo_persistence_smoke() -> anyhow::Result<()> {
    const MARKER: &str = "冒烟标记 smoke-marker-42";
    let exe = std::env::current_exe().context("todo-persistence-smoke: 定位可执行文件失败")?;
    // 冒烟使用自有标记库（与交互数据隔离），每次重置保证可重复。
    let smoke_db = todo_store::default_db_dir().join("todo-smoke.db");
    let _ = std::fs::remove_file(&smoke_db);
    for phase in ["1", "2"] {
        let status = std::process::Command::new(&exe)
            .arg(format!("--todo-persistence-phase={phase}"))
            .env("SLINT_TODO_DB", &smoke_db)
            .status()
            .context("todo-persistence-smoke: 启动阶段进程失败")?;
        anyhow::ensure!(
            status.success(),
            "todo-persistence-smoke: 阶段 {phase} 非零退出"
        );
    }
    eprintln!("todo-persistence-smoke: 标记数据跨进程重启与关标签重开均在（{MARKER}）");
    Ok(())
}

fn run_todo_persistence_phase(phase: &str, window: MainWindow) -> anyhow::Result<()> {
    const MARKER: &str = "冒烟标记 smoke-marker-42";
    const TODO_TOOL_INDEX: i32 = 5;
    window.show()?;

    // 冒烟进程没有真实输入事件，而 Slint 1.17.1 的 ComponentContainer 物化
    // （ensure_tree_instantiated）由输入事件驱动（window.rs process_mouse_input /
    // process_key_input 前置调用）。这里用公共 API 派发一次指针移动事件，
    // 等价于交互场景中用户移动鼠标必然触发的实例化通道。
    let pump_instantiation = |window: &MainWindow| {
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(10.0, 10.0),
            });
    };

    match phase {
        // 阶段一：通过活动页面的真实 create-item 回调写入标记数据后退出。
        "1" => {
            let created = Rc::new(Cell::new(false));
            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(600), move || {
                if let Some(window) = weak.upgrade() {
                    window.invoke_open_tool(TODO_TOOL_INDEX);
                }
            });
            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(1000), move || {
                if let Some(window) = weak.upgrade() {
                    pump_instantiation(&window);
                }
            });
            let weak = window.as_weak();
            let created_for_step = created.clone();
            slint::Timer::single_shot(Duration::from_millis(1800), move || {
                if let Some(window) = weak.upgrade() {
                    let error = window.invoke_active_page_smoke_create(MARKER.into());
                    created_for_step.set(error.is_empty());
                    if !error.is_empty() {
                        eprintln!("todo-persistence phase1: create failed: {error}");
                    }
                }
            });
            slint::Timer::single_shot(Duration::from_millis(2400), || {
                slint::quit_event_loop().expect("quit todo persistence phase 1");
            });
            slint::run_event_loop()?;
            anyhow::ensure!(
                created.get(),
                "todo-persistence-smoke 阶段一未写入标记数据"
            );
        }
        // 阶段二：新进程打开 Todo 标签断言标记在，关标签重开再断言（新组件
        // 实例从 DB 重新加载）。
        "2" => {
            let restored_after_open = Rc::new(Cell::new(false));
            let restored_after_reopen = Rc::new(Cell::new(false));

            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(600), move || {
                if let Some(window) = weak.upgrade() {
                    window.invoke_open_tool(TODO_TOOL_INDEX);
                }
            });

            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(1000), move || {
                if let Some(window) = weak.upgrade() {
                    pump_instantiation(&window);
                }
            });

            let weak = window.as_weak();
            let open_flag = restored_after_open.clone();
            slint::Timer::single_shot(Duration::from_millis(1600), move || {
                if let Some(window) = weak.upgrade() {
                    open_flag.set(window.invoke_active_page_smoke_matches(MARKER.into()));
                }
            });

            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(2200), move || {
                if let Some(window) = weak.upgrade() {
                    // Todo 是最后打开的标签（初始 3 个之后），动态解析其会话
                    // 索引，避免把初始标签误当目标关闭。
                    let todo_tab = window.get_tabs().row_count() as i32 - 1;
                    window.invoke_close_tab(todo_tab);
                }
            });

            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(2800), move || {
                if let Some(window) = weak.upgrade() {
                    window.invoke_open_tool(TODO_TOOL_INDEX);
                }
            });

            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(3200), move || {
                if let Some(window) = weak.upgrade() {
                    pump_instantiation(&window);
                }
            });

            let weak = window.as_weak();
            let reopen_flag = restored_after_reopen.clone();
            slint::Timer::single_shot(Duration::from_millis(3800), move || {
                if let Some(window) = weak.upgrade() {
                    reopen_flag.set(window.invoke_active_page_smoke_matches(MARKER.into()));
                }
            });

            slint::Timer::single_shot(Duration::from_millis(4300), || {
                slint::quit_event_loop().expect("quit todo persistence phase 2");
            });
            slint::run_event_loop()?;
            anyhow::ensure!(
                restored_after_open.get(),
                "todo-persistence-smoke 阶段二重开进程后未在页面模型中找到标记数据"
            );
            anyhow::ensure!(
                restored_after_reopen.get(),
                "todo-persistence-smoke 阶段二关标签重开后未从 DB 重新加载标记数据"
            );
        }
        other => {
            return Err(anyhow!("未知阶段: {other}"));
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let window = MainWindow::new()?;
    workspace::Workspace::attach(&window)?;

    if std::env::args().any(|argument| argument == "--todo-persistence-smoke") {
        run_todo_persistence_smoke()?;
        return Ok(());
    }

    if let Some(phase) = std::env::args().find_map(|argument| {
        argument
            .strip_prefix("--todo-persistence-phase=")
            .map(str::to_owned)
    }) {
        run_todo_persistence_phase(&phase, window)?;
        return Ok(());
    }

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
