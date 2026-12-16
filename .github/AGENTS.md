# GitHub Actions

Follow the [product mission and analyzer stop rules](../AGENTS.md#product-mission-measure-deeply-govern-structurally).
The gate enforces Eval's binding decisions. Never turn engineering observation counts into a second gate.
Reuse one verified frame for identical inputs. Coordinate Cargo builds and reuse the shared compiler cache.

A job has no condition that
can skip it; only an aggregate uses `if: always()`. The exception is the main build publishers
(AD-824, AD-1223). Do not add temporary or diagnostic workflows;
use existing Make targets or dispatch Full verification. A new workflow file needs the owner's
approval in its PR text: no test lists the workflow files (AD-1251).

Run hosted checks for a PR with the existing workflows.
No label or edit trigger may start `pr-gate.yml`: a skipped run replaces the required `PR gate` check (AD-1061).
