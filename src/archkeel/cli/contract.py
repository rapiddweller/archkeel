# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read a contract command and deliver the Core answer and exit code."""

import json
from collections.abc import Sequence

from ..delivery.words import contract_operations
from ..exchange.core_binary import locate_core
from ..exchange.core_contract import (
    AUTHORIZATION,
    INITIAL_REVISION,
    MAX_EDIT_BYTES,
    OUTCOME_TABLE,
    EditTooLarge,
    could_not_run,
    read_tree,
    run_edit,
)
from ..exchange.core_json import CoreError, as_object, unique_fields
from .core_arguments import ContractOptions, parse_contract


def _read_edit(options: ContractOptions) -> dict[str, object]:
    if options.edit is not None:
        text = options.edit
    elif options.edit_file is not None:
        with options.edit_file.open("rb") as handle:
            data = handle.read(MAX_EDIT_BYTES + 1)
        if len(data) > MAX_EDIT_BYTES:
            raise EditTooLarge(f"the edit file is over {MAX_EDIT_BYTES} bytes; it was not sent")
        text = data.decode("utf-8")
    else:
        raise CoreError("an edit requires --edit or --edit-file")
    return as_object(json.loads(text, object_pairs_hook=unique_fields), "edit")


def run(argv: Sequence[str]) -> int:
    """Run `archkeel contract ...`; Core defines the edit outcomes."""
    options = parse_contract(
        argv,
        authorization=AUTHORIZATION,
        outcome_table=OUTCOME_TABLE,
        operations=contract_operations(INITIAL_REVISION),
    )
    root = options.root.resolve()
    try:
        binary = locate_core()
        if options.action == "revision":
            print(json.dumps({"revision": read_tree(root, binary)["revision"]}))
            return 0
        result = run_edit(root, binary, options.expected_revision, _read_edit(options))
    except (CoreError, OSError, ValueError, RecursionError) as error:
        result = could_not_run(str(error))
    print(json.dumps(result.as_json()))
    return result.exit_code()
