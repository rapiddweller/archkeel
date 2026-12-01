// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The count of progress points of a run (AD-2380). A progress point is the start or the end of a
//! collector or of a phase, or output of the compiler-facts build. The core reads the count to
//! tell the shell that the run moves.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

static STEPS: AtomicU64 = AtomicU64::new(0);

/// Record one progress point.
pub(crate) fn step() {
    STEPS.fetch_add(1, Ordering::Relaxed);
}

/// The number of progress points so far.
pub fn steps() -> u64 {
    STEPS.load(Ordering::Relaxed)
}

struct ProcessActivity {
    root: Pid,
    system: Option<System>,
    previous: HashMap<(Pid, u64), u64>,
}

impl ProcessActivity {
    fn new(root: u32) -> Self {
        Self {
            root: Pid::from_u32(root),
            system: System::new().ok(),
            previous: HashMap::new(),
        }
    }

    fn changed(&mut self) -> bool {
        let Some(system) = &mut self.system else {
            return false;
        };
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu(),
        );
        let processes = system.processes();
        let mut tree = HashSet::from([self.root]);
        loop {
            let before = tree.len();
            let children: Vec<_> = processes
                .iter()
                .filter(|(_, process)| {
                    process
                        .parent()
                        .is_some_and(|parent| tree.contains(&parent))
                })
                .map(|(pid, _)| *pid)
                .collect();
            tree.extend(children);
            if tree.len() == before {
                break;
            }
        }
        let current: HashMap<_, _> = tree
            .iter()
            .filter_map(|pid| {
                let process = processes.get(pid)?;
                Some(((*pid, process.start_time()), process.accumulated_cpu_time()))
            })
            .collect();
        let changed = current.iter().any(|(key, value)| {
            self.previous
                .get(key)
                .is_some_and(|previous| value > previous)
        });
        self.previous = current;
        changed
    }
}

/// Run a compiler command and count observed CPU or log growth as progress.
pub(crate) fn output(command: &mut Command, log: Option<&Path>) -> std::io::Result<Output> {
    let child = command.stdout(Stdio::piped()).spawn()?;
    let mut activity = ProcessActivity::new(child.id());
    let (stop, wait) = mpsc::channel::<()>();
    let result = std::thread::scope(|scope| {
        scope.spawn(move || watch(&mut activity, log, &wait));
        let result = child.wait_with_output();
        drop(stop);
        result
    });
    step();
    result
}

fn watch(activity: &mut ProcessActivity, log: Option<&Path>, wait: &mpsc::Receiver<()>) {
    let mut size = log
        .and_then(|path| std::fs::metadata(path).ok())
        .map_or(0, |m| m.len());
    activity.changed();
    while wait.recv_timeout(Duration::from_secs(5)) == Err(mpsc::RecvTimeoutError::Timeout) {
        let current = log
            .and_then(|path| std::fs::metadata(path).ok())
            .map_or(0, |m| m.len());
        if activity.changed() || current > size {
            step();
        }
        size = current;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{output, steps, ProcessActivity};
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn busy_child_advances_but_a_sleeping_child_does_not() {
        let mut busy = Command::new("sh")
            .args(["-c", "while :; do :; done"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut activity = ProcessActivity::new(busy.id());
        activity.changed();
        sleep(Duration::from_secs(2));
        let busy_moved = activity.changed();
        busy.kill().unwrap();
        busy.wait().unwrap();
        assert!(busy_moved);

        let mut idle = Command::new("python3")
            .args([
                "-c",
                "import time; print('ready', flush=True); time.sleep(60)",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(idle.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line, "ready\n");
        let mut activity = ProcessActivity::new(idle.id());
        sleep(Duration::from_millis(100));
        activity.changed();
        sleep(Duration::from_secs(2));
        let idle_moved = activity.changed();
        idle.kill().unwrap();
        idle.wait().unwrap();
        assert!(!idle_moved);
    }

    #[test]
    fn busy_grandchild_advances_while_the_parent_waits() {
        let mut parent = Command::new("sh")
            .args([
                "-c",
                "python3 -c 'import time; end=time.monotonic()+3\nwhile time.monotonic()<end: pass' & wait",
            ])
            .spawn()
            .unwrap();
        let mut activity = ProcessActivity::new(parent.id());
        sleep(Duration::from_millis(300));
        activity.changed();
        sleep(Duration::from_secs(2));
        let moved = activity.changed();
        assert!(parent.wait().unwrap().success());
        assert!(moved);
    }

    #[test]
    fn a_busy_command_reports_progress_before_it_finishes() {
        let before = steps();
        let thread = std::thread::spawn(|| {
            let mut command = Command::new("python3");
            command.args([
                "-c",
                "import time\nend = time.monotonic() + 8\nwhile time.monotonic() < end: pass",
            ]);
            output(&mut command, None).unwrap()
        });
        sleep(Duration::from_secs(7));
        let during = steps();
        let result = thread.join().unwrap();
        assert!(result.status.success());
        assert!(during > before);
    }

    #[test]
    #[ignore = "manual 600-second shell timeout probe"]
    fn timeout_core_fixture() {
        use std::io::Read;
        std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
        let busy = std::env::var("ARCHKEEL_TEST_BUSY").unwrap() == "1";
        let thread = std::thread::spawn(move || {
            let mut command = Command::new("python3");
            let code = if busy {
                "import time\nend = time.monotonic() + 625\nwhile time.monotonic() < end: pass"
            } else {
                "import time; time.sleep(660)"
            };
            command.args(["-c", code]).stderr(Stdio::null());
            output(&mut command, None).unwrap()
        });
        eprintln!("archkeel-core-heartbeat");
        let mut previous = steps();
        while !thread.is_finished() {
            sleep(Duration::from_secs(10));
            let current = steps();
            if current != previous {
                eprintln!("archkeel-core-heartbeat");
                previous = current;
            }
        }
        assert!(thread.join().unwrap().status.success());
    }
}
