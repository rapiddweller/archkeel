# AD-2411: Count compiler output as progress

## Context

The compiler can work without writing a Cargo log line.
The indirect-call build also did not count its Cargo log growth as progress.
Another scan can wait silently for the shared compiler-facts cache lock.
[AD-2380](ad-2380-the-core-timeout-is-an-inactivity-timeout.md) must not stop a working build.

## Decision

Count bytes from Cargo's JSON message stream as progress.
Count each completed output line, including each `compiler-artifact` record.
Count Cargo log growth as progress for the checked and indirect builds.
The driver writes a completion line for each unit.
The compiler driver build also uses Cargo's JSON message stream.
While it holds the cache lock, the owner publishes its observed progress.
A waiter counts a change in that publication as progress.
Stop the core process tree when the silence limit or the ceiling expires.
The shell keeps the 600-second silence limit and the two-hour ceiling.

## Consequences

A child with no output gives no progress and can time out, even when it uses CPU.
A single unit that compiles for more than 600 seconds without output can time out.
An older lock owner does not publish progress, so a waiter can still time out.
On Windows, a failed `taskkill` falls back to stopping the core alone.
`native/collect/src/progress.rs` tests output and silent busy processes.
`native/collect/src/facts_lock.rs` tests a working and a stalled lock owner.

## Evidence

A cold self-check with a three-slot limit produced a report. Its indirect build ran for 115 seconds.
The longest gap between its Cargo log updates was 103 seconds.
A separate scan waited at least 234 seconds for the shared cache lock.
The phase that caused the earlier 600-second failures is not proven.
No measured cold run showed one silent unit exceed 600 seconds.
A test core ran three children for more than 600 seconds each.
A child with output every 20 seconds finished after 640.53 seconds.
A silent busy child was stopped after 600.22 seconds.
A silent idle child was stopped after 600.06 seconds.
The probe uses a test core, not the production core.
