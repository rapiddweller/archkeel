# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A committed Python work tree without `archkeel.toml`, for CLI tests that need a repository."""

import subprocess
from pathlib import Path

GIT = ["git", "-c", "user.email=a@b", "-c", "user.name=a"]


def plant(root: Path, *, python_range: bool = True) -> Path:
    """A `src/shop` package: billing -> orders -> catalog, and one module beside them."""
    files = {
        "src/shop/__init__.py": "",
        "src/shop/cli.py": "",
        "src/shop/billing/__init__.py": "",
        "src/shop/billing/pay.py": "from shop.orders import service\n",
        "src/shop/orders/__init__.py": "",
        "src/shop/orders/service.py": "from shop.catalog import items\n",
        "src/shop/catalog/__init__.py": "",
        "src/shop/catalog/items.py": "def get(): return 1\n",
        "pyproject.toml": '[project]\nname = "shop"\nversion = "0"\n'
        + ('requires-python = ">=3.11"\n' if python_range else ""),
    }
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run([*GIT, "add", "-A"], cwd=root, check=True)
    subprocess.run([*GIT, "commit", "-qm", "plant"], cwd=root, check=True)
    return root
