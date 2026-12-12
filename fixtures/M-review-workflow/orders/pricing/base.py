# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
from dataclasses import dataclass
from enum import StrEnum
from typing import Protocol


class Region(StrEnum):
    GERMANY = "de"
    FRANCE = "fr"
    SWEDEN = "se"


@dataclass(frozen=True)
class Line:
    sku: str
    quantity: int
    region: str
    coupon: str | None = None


class PriceStep(Protocol):
    def apply(self, line: Line, amount: float) -> float: ...
