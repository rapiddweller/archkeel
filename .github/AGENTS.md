# GitHub Actions

Follow the [product mission and analyzer stop rules](../AGENTS.md#product-mission-measure-deeply-govern-structurally).
The gate enforces Eval's binding decisions. Never turn engineering observation counts into a second gate.
Reuse one verified frame for identical inputs. Coordinate Cargo builds and reuse the shared compiler cache.

A job has no condition that
can skip it; only an aggregate uses `if: always()`. The exceptions are the main build publisher of `ci.yml`
(AD-824, AD-1223, AD-4401), Full's scheduled Windows cache job (AD-1390), the two events of `release.yml`:
a tag push drafts, a published release uploads (AD-4401), and the platform selection of `native-wheels.yml`:
with `linux_x86_64_only` (the PR gate) the macOS and Windows jobs skip, and the Linux job, which has no
condition, builds and accepts the manylinux x86_64 wheel (AD-4420). Do not add temporary or diagnostic workflows;
use existing Make targets or dispatch Full verification. A new workflow file needs the owner's
approval in its PR text: no test lists the workflow files (AD-1251).

Run hosted checks for a PR with the existing workflows.
No label or edit trigger may start `pr-gate.yml`: a skipped run replaces the required `PR gate` check (AD-1061).

Every PR text follows [pull_request_template.md](pull_request_template.md). It is the merge baseline: the first section is "## Explained simply".
