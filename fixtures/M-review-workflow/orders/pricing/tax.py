# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
from orders.pricing.base import Line, Region

_STANDARD = {Region.GERMANY: 0.19, Region.FRANCE: 0.20, Region.SWEDEN: 0.25}
_REDUCED = {Region.GERMANY: 0.07, Region.FRANCE: 0.055, Region.SWEDEN: 0.06}
_REDUCED_SKUS = frozenset({"book"})


class Vat:
    """Books carry the region's reduced rate; everything else the standard rate."""

    def apply(self, line: Line, amount: float) -> float:
        rates = _REDUCED if line.sku in _REDUCED_SKUS else _STANDARD
        return amount * (1 + rates[line.region])
