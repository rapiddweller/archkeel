"""The grammar freeze manifest. `python freeze_hashes.py <contract dir>` prints `sha256  path` lines; `--check <manifest>` verifies them.
Directories are hashed as one value: sha256 over the sorted (relative path, file bytes) pairs."""
import hashlib, pathlib, sys
D = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1] != "--check" else pathlib.Path(".")
FILES = ["contract.schema.json", "evidence/grammar-v6/src/main.rs", "evidence/grammar-v6/Cargo.toml", "evidence/generated-v6.json", "evidence/node-existing.json",
         "evidence/parity.json", "evidence/parity-table.md", "evidence/parity-extra.json", "evidence/public-forms.json", "evidence/sigcheck.json", "evidence/layout-digest.json",
         "evidence/eval-methods.json", "evidence/compat-check.json", "evidence/spot-check.json", "evidence/reachability.json", "evidence/map-page-fields.json", "examples/map-page/RESULTS.json", "examples/RESULTS.json", "examples/CORE-PROOF.json", "CONTRACT-MINIMAL.md", "SCHEMA-AUTHORITY.md"]
TREES = ["examples/minimal", "examples/studio", "examples/slice", "examples/slice-studio", "examples/map-page"]
def tree_hash(p):
    h = hashlib.sha256()
    for f in sorted(x for x in p.rglob("*") if x.is_file()):
        h.update(str(f.relative_to(p)).encode() + b"\0" + f.read_bytes() + b"\0")
    return h.hexdigest()
def manifest():
    out = [f"{hashlib.sha256((D / f).read_bytes()).hexdigest()}  {f}" for f in FILES]
    out += [f"{tree_hash(D / t)}  {t}/ (tree)" for t in TREES]
    return out
if "--check" in sys.argv:
    want = open(sys.argv[sys.argv.index("--check") + 1]).read().split("\n"); got = manifest()
    bad = [w for w in want if w and w not in got]; print("freeze check:", "OK" if not bad else f"{len(bad)} DIFFER"); [print("  ", b) for b in bad]; sys.exit(1 if bad else 0)
print("\n".join(manifest()))
