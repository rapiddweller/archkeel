"""Convert the contract-5 fixture fixtures/archkeel-target (PR #2470, 28f1e5f10) to contract-6.

Run: git show 28f1e5f10:<file> is read through `git archive`, so the fixture
needs not be on this branch. The output is a prototype input, not a reviewed contract.

Rules (CONTRACT-MINIMAL.md, PROPOSAL-FOR-APPROVAL.md section 1):
- v5 `public` names become operations of one interface `api`, without a signature,
  because v5 has no signature. A name that starts with a capital becomes an opaque type.
- v5 `requires` without `through` meant "every operation". v6 refuses a missing
  `through`, so the converter writes the full list it meant, explicitly.
- `declarations.uml` is dropped: v6 replaces it with `provides` and `types`.
"""

import io
import json
import subprocess
import sys
import tarfile
from pathlib import Path

COMMIT = "28f1e5f10529da62b0ac307a43b06cb33ff2992a"
SOURCE = "fixtures/archkeel-target"


def read_fixture(repo: Path) -> dict[str, dict]:
    raw = subprocess.run(
        ["git", "-C", str(repo), "archive", COMMIT, SOURCE],
        check=True, capture_output=True,
    ).stdout
    nodes = {}
    with tarfile.open(fileobj=io.BytesIO(raw)) as tar:
        for member in tar.getmembers():
            if member.name.endswith(".archkeel.json"):
                rel = member.name[len(SOURCE) + 1:]
                nodes[rel] = json.load(tar.extractfile(member))
    return nodes


def surface(node: dict) -> tuple[list[str], list[str]]:
    names = node.get("public", [])
    return [n for n in names if not n[0].isupper()], [n for n in names if n[0].isupper()]


def convert(nodes: dict[str, dict]) -> dict[str, dict]:
    ops_of = {n["id"]: surface(n)[0] for n in nodes.values()}
    out = {}
    for rel, node in nodes.items():
        ops, types = surface(node)
        doc = {"schema": "archkeel-contract-6", "id": node["id"],
               "responsibilities": node["responsibilities"]}
        if node.get("forbidden_responsibilities"):
            doc["forbidden_responsibilities"] = node["forbidden_responsibilities"]
        if ops:
            doc["provides"] = [{"id": "api", "operations": [{"name": o} for o in ops]}]
        if types:
            doc["types"] = [{"kind": "opaque", "name": t} for t in types]
        grants = []
        for grant in node.get("requires", []):
            through = grant.get("through", ops_of[grant["component"]])
            grants.append({"component": grant["component"], "rationale": grant["rationale"],
                           "through": [f"api.{o}" for o in through]})
        if grants:
            doc["requires"] = grants
        out[rel] = doc
    return out


def main() -> None:
    repo, target = Path(sys.argv[1]), Path(sys.argv[2])
    for rel, doc in convert(read_fixture(repo)).items():
        path = target / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(doc, indent=2) + "\n")
        print(path)


if __name__ == "__main__":
    main()
