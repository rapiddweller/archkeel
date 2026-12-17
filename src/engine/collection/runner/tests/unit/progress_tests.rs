// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{output, steps};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

fn wait_for_steps(target: u64) {
    for _ in 0..60 {
        if steps() >= target {
            return;
        }
        sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "isolated process for the progress test"]
fn output_probe() {
    let before = steps();
    let thread = std::thread::spawn(|| {
        let mut command = Command::new("python3");
        command.args([
            "-c",
            "import time\nend = time.monotonic() + 4\nwhile time.monotonic() < end: pass",
        ]);
        output(&mut command, None).unwrap()
    });
    sleep(Duration::from_secs(2));
    let during = steps();
    let result = thread.join().unwrap();
    assert!(result.status.success());
    assert_eq!(during, before);

    let before = steps();
    let thread = std::thread::spawn(|| {
        let mut command = Command::new("python3");
        command.args([
                "-c",
                "import time\nfor _ in range(3): print('{\"reason\":\"compiler-artifact\"}', flush=True)\ntime.sleep(6)",
            ]);
        output(&mut command, None).unwrap()
    });
    wait_for_steps(before + 3);
    assert!(steps() >= before + 3);
    assert!(!thread.is_finished());
    let result = thread.join().unwrap();
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        b"{\"reason\":\"compiler-artifact\"}\n".repeat(3)
    );

    let before = steps();
    let thread = std::thread::spawn(|| {
        let mut command = Command::new("python3");
        command.args([
            "-c",
            "import sys,time; sys.stdout.write('partial'); sys.stdout.flush(); time.sleep(4)",
        ]);
        output(&mut command, None).unwrap()
    });
    wait_for_steps(before + 1);
    assert!(steps() > before);
    assert!(!thread.is_finished());
    assert_eq!(thread.join().unwrap().stdout, b"partial");

    let dir = crate::repository::tests::scratch("facts-progress-log");
    let log = dir.join("driver.log");
    let stderr = std::fs::File::create(&log).unwrap();
    let before = steps();
    let thread = std::thread::spawn(move || {
        let mut command = Command::new("python3");
        command
                .args([
                    "-c",
                    "import sys,time; print('unit complete', file=sys.stderr, flush=True); time.sleep(4)",
                ])
                .stderr(stderr);
        output(&mut command, Some(&log)).unwrap()
    });
    wait_for_steps(before + 1);
    assert!(steps() > before);
    assert!(!thread.is_finished());
    assert!(thread.join().unwrap().status.success());
}

#[test]
fn each_output_line_counts_but_silent_cpu_does_not() {
    assert!(Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "progress::tests::output_probe", "--ignored"])
        .status()
        .unwrap()
        .success());
}

#[test]
#[ignore = "manual 600-second shell timeout probe"]
fn timeout_core_fixture() {
    use std::io::Read;
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
    let busy = std::env::var("ARCHKEEL_TEST_BUSY").unwrap() == "1";
    let silent_busy = std::env::var_os("ARCHKEEL_TEST_SILENT_BUSY").is_some();
    let thread = std::thread::spawn(move || {
        let mut command = Command::new("python3");
        let code = if busy {
            "import time\nend = time.monotonic() + 625\nwhile time.monotonic() < end:\n print('{\"reason\":\"compiler-artifact\"}', flush=True)\n time.sleep(20)"
        } else if silent_busy {
            "import time\nend = time.monotonic() + 660\nwhile time.monotonic() < end: pass"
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
