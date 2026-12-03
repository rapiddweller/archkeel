# AD-2622: Keep computed Python loads open

A Python runtime loader with a written literal target still fails `FIXED-RUNTIME-LOAD`.
A loader that reads its argument from a name leaves a window at the call. A preceding
assignment does not change this result. The fixed-load rule does not decide the window.

The old reader followed a local assignment to recover a string. That is value flow, which
[AD-2260](ad-2260-doors-and-windows-the-one-model.md) rules 6 and 10 exclude.
The loader tests check that the assigned-name call leaves no fixed import edge and that
the window still fails `WINDOWS-ACCEPTED`.
