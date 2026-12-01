# AD-2380: The core timeout is an inactivity timeout

## Context

The shell stopped the core after a fixed 1800 s. A cold build of the compiler facts can run
longer. Raising the constant only moved the failure (contradiction 2).

## Decision

Updated by [AD-2411](ad-2411-count-compiler-process-activity.md): compiler process CPU activity
and indirect-build log growth also count as progress.

1. The collect crate counts progress points. A progress point is the start or the end of a
   collector, the end of a compiler-facts build, or growth of the cargo log of that build.
2. Every 10 s the core writes the line `archkeel-core-heartbeat` to standard error, but only when
   the count changed since the last line. It writes one line at the start of a request.
3. The shell stops the core after 600 s without such a line. One crate can compile for minutes.
4. The shell drops the heartbeat lines. The refusal parser and the timings read the rest.
5. A ceiling of 2 h stops a core that moves and never answers.
6. Git calls keep one fixed limit of 1800 s. They have no heartbeat.

## Alternatives and limits

- A fixed limit again: it fails a slow but live build.
- A timer thread: it proves only that the process lives. A hung collector would run to the ceiling.
- Progress is a count, not a measure of the share done. The Python and Dart collectors run in the
  core process and give a point at start and end only. A single such run over 600 s is stopped.
- Output of a cargo build is progress by its log size. A hung compiler that writes nothing is silent.

## Check

`tests/test_cli_core_heartbeat.py` checks a beating core past the silence limit, a silent core, a
core that gives one line and then hangs, and a refusal message beside heartbeat lines.
