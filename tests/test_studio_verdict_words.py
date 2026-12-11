# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The verdict words of the Studio model are the words of the frame schema.

This replaces the pin of the wire spellings of the retired page script. Not claimed: the spellings
of the relation kinds (`test_studio_relation_vocabulary.py` pins them).
"""

from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).parents[1]


def test_the_verdict_words_of_the_model_equal_the_conformity_words_of_the_schema() -> None:
    schema = json.loads((ROOT / "schema/archkeel-core-frame-2.schema.json").read_text())
    words = {variant["const"] for variant in schema["$defs"]["Conformity"]["oneOf"]}
    model = (ROOT / "src/studio/src/model/verification-model.ts").read_text(encoding="utf-8")
    declared = re.search(r"export type VerdictWord =([^;]*);", model)
    assert declared is not None
    assert set(re.findall(r'"([A-Z_]+)"', declared[1])) == words
    counts = schema["$defs"]["Counts2"]["properties"]
    assert set(counts) == words
