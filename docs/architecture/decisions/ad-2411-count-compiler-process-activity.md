# AD-2411: Count compiler process activity

## Context

The compiler can work without writing a Cargo log line.
The indirect-call build also did not count its Cargo log growth as progress.
Another scan can wait silently for the shared compiler-facts cache lock.
[AD-2380](ad-2380-the-core-timeout-is-an-inactivity-timeout.md) must not stop a working build.

## Decision

Count increases in CPU time of a compiler command and its descendants as progress.
Count Cargo log growth as progress for the checked and indirect builds.
Apply the same process check to the compiler driver build.
While it holds the cache lock, the owner publishes its observed progress.
A waiter counts a change in that publication as progress.
Stop the core process tree when the silence limit or the ceiling expires.
The shell keeps the 600-second silence limit and the two-hour ceiling.

## Consequences

A sleeping child with no output gives no progress and can time out.
CPU activity is not proof of completion; a busy loop can reach the two-hour ceiling.
When process information is unavailable, only log growth is evidence of progress.
An older lock owner does not publish progress, so a waiter can still time out.
On Windows, a failed `taskkill` falls back to stopping the core alone.
The `sysinfo` dependency reads process information on supported platforms.
`native/collect/src/progress.rs` tests busy and idle child processes.
`native/collect/src/facts_lock.rs` tests a working and a stalled lock owner.

## Evidence

A test core with the Rust progress watcher kept a silent busy child alive for 630.89 seconds.
A silent idle child triggered the 600-second limit and was stopped with its core.
A cold self-check produced a report. Its indirect build ran for 119 seconds.
The longest gap between its Cargo log updates was 106 seconds.
A separate scan waited at least 234 seconds for the shared cache lock.
The phase that caused the earlier 600-second failures is not proven.
The long probe uses a test core, not the production core.
