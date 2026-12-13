# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
from orders.pricing.base import Line, Region


class Shipping:
    """Orders below 25 pay a flat 4.90; Sweden adds a remote-delivery fee."""

    def apply(self, line: Line, amount: float) -> float:
        fee = 4.90 if amount < 25 else 0.0
        return amount + fee + (2.0 if line.region == Region.SWEDEN else 0.0)
