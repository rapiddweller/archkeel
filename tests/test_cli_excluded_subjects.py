# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3038: a rule side that only the excluded sources hold names them; the verdict stays UNKNOWN.

The excluded sources are not only test code: a configured `scan.exclude` lists its files too, so
the reason names the excluded sources and AD-4099 only for test sources.
"""

import json
from pathlib import Path

from test_cli_core_only_scan import command
from test_cli_jvm_zero_config import BOUNDARY, write

OLD_CAUSE = "the rule BOUNDARY selects no module"
EXCLUDED_ONLY = "a side of the rule BOUNDARY selects only sources that the scan leaves out"


def test_a_configured_exclude_names_the_left_out_side(release_core: Path, tmp_path: Path) -> None:
    files = {
        "pyproject.toml": "[project]\nname = 'shop'\n",
        "shop/__init__.py": "",
        "shop/a.py": "X = 1\n",
        "shop/legacy/__init__.py": "",
        "shop/legacy/old.py": "import shop.a\n",
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["shop"]\nnamespace = "shop"\n',
    }
    rule = {**BOUNDARY, "source": "shop.legacy", "target": "shop.a"}
    write(tmp_path, files, rule=True, scan={"exclude": ["shop/legacy/*.py"]}, rules=[rule])
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["excluded_sources"] == ["shop/legacy/__init__.py", "shop/legacy/old.py"]
    assert frame["rules"]["BOUNDARY"][1] == "UNKNOWN", frame["rules"]
    reasons = [hold["reason"] for hold in frame["rule_holds"]["BOUNDARY"]]
    assert any(EXCLUDED_ONLY in reason for reason in reasons), reasons
    # Main also holds "the rule selects no module of the reply"; only the old rule cause goes.
    assert not any(OLD_CAUSE in reason for reason in reasons), reasons
