# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compile read-only graph patterns against the leased Explorer index."""

from __future__ import annotations

import ast
import json
import math
import sqlite3
import time
from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import Literal, NotRequired, TypeAlias, TypedDict

from ._cypher import (
    MAX_CHARACTERS,
    MAX_HOPS,
    Edge,
    GraphBudgetExceeded,
    Label,
    Node,
    Read,
    Relationship,
    Rule,
    Term,
    conjuncts,
    parse,
    term_vars,
)
from ._graph_sql import (
    EDGE,
    EDGE_JSON,
    FILE_COLUMNS,
    FILES,
    GAP_COLUMNS,
    GAPS,
    IS_TEST,
    NODE,
    NODE_JSON,
    edge_sql,
    node_sql,
)

_MAX_ROWS = 1000
_AGGREGATES = ("COUNT", "SUM", "MIN", "MAX")
_JSON = frozenset(EDGE_JSON) | frozenset(NODE_JSON)


_Scalar: TypeAlias = str | int | float | bool | None
_Value: TypeAlias = _Scalar | list["_Value"] | dict[str, "_Value"]


@dataclass(frozen=True, slots=True)
class GraphQuery:
    """A read-only pattern with scalar bindings for its named parameters."""

    pattern: str
    parameters: Mapping[str, _Scalar] = field(default_factory=dict)


class GraphPage(TypedDict):
    """The pattern defines each row's columns. A budget can cut a page short."""

    items: list[dict[str, _Value]]
    truncated: bool
    reason: NotRequired[Literal["graph_byte_budget"]]


class _Limits(TypedDict):
    hops: int
    rows: int
    characters: int


class GraphSchema(TypedDict):
    """The read language, its supported properties and its bounds."""

    labels: list[str]
    relationships: list[str]
    properties: dict[str, list[str]]
    aggregates: list[str]
    limits: _Limits
    notes: list[str]


def graph_schema() -> GraphSchema:
    """Describe the query vocabulary independently of the current data population."""
    return {
        "labels": [label.value for label in Label if label],
        "relationships": [kind.value for kind in Relationship if kind],
        "properties": {
            "elements": list(NODE),
            "relationships": list(EDGE),
            Label.FILE: [*FILE_COLUMNS, *FILES],
            Label.GAP: [*GAP_COLUMNS, *GAPS],
        },
        "aggregates": list(_AGGREGATES),
        "limits": {"hops": MAX_HOPS, "rows": _MAX_ROWS, "characters": MAX_CHARACTERS},
        "notes": [
            "Use explicit File and Gap labels. Unlabelled nodes select Explorer elements.",
            "Only linked edges match. CALLS includes static candidates and connectors. "
            "Return r.resolution, r.binding and r.evidence to inspect a relationship.",
            "Use WHERE for properties. ORDER BY requires projected columns. "
            "Use at most one anonymous variable-length segment per chain with explicit bounds.",
        ],
    }


def _is_json_prop(term: Term) -> bool:
    return (
        term.kind is Rule.PROPERTY
        and len(term.args) == 3
        and term.args[0].kind is Rule.SYMBOL
        and term.args[2].text in _JSON
    )


@dataclass
class _Compiler:
    """Only trusted graph fields and generated aliases contribute SQL identifiers."""

    parameters: Mapping[str, _Scalar]
    values: list[_Scalar] = field(default_factory=list)
    ctes: list[str] = field(default_factory=list)
    cte_aliases: set[str] = field(default_factory=set)
    sources: list[str] = field(default_factory=list)
    conditions: list[str] = field(default_factory=list)
    bindings: dict[str, tuple[str, Label | None]] = field(default_factory=dict)
    pushed: dict[str, list[Term]] = field(default_factory=dict)

    def _value(self, value: object) -> str:
        if isinstance(value, str):
            if len(value) > 4096:
                raise ValueError("graph literal too long")
        elif isinstance(value, int):
            if not -(2**63) <= value < 2**63:
                raise ValueError("integer out of range")
        elif value is not None and not (isinstance(value, float) and math.isfinite(value)):
            raise ValueError("expected a scalar graph parameter")
        self.values.append(value)
        return f"?{len(self.values)}"

    def _node(self, node: Node) -> tuple[str, Label]:
        if node.name and node.name in self.bindings:
            alias, label = self.bindings[node.name]
            if label is None or node.label and node.label != label:
                raise ValueError("inconsistent graph variable label")
            return alias, label
        alias = f"g{len(self.sources)}"
        filters = self.pushed.get(node.name) if node.name else None
        if filters:
            self.bindings[node.name] = "", node.label
            pred = " AND ".join(self._expr(term) for term in filters)
            self.ctes.append(
                f"{alias} AS MATERIALIZED (SELECT * FROM {node_sql(node.label)} WHERE {pred})"
            )
            self.cte_aliases.add(alias)
            self.sources.append(alias)
        else:
            self.sources.append(f"{node_sql(node.label)} AS {alias}")
        if node.name:
            self.bindings[node.name] = alias, node.label
        return alias, node.label

    def _chain(
        self, left: str, right: str, edge: Edge, from_file: bool, *, prefer_endpoint: bool = False
    ) -> str:
        relation = edge_sql(
            edge.kind, from_file, prefer_endpoint=prefer_endpoint and edge.upper == 1
        )
        undirected = not edge.outgoing and not edge.incoming
        start, end = "source", "target"
        if undirected and edge.upper == 1:
            # Keep indexable joins and preserve the original edge in both directions.
            start, end = "origin", "destination"
            relation = (
                f"SELECT *,source origin,target destination FROM ({relation}) "
                f"UNION ALL SELECT *,target,source FROM ({relation}) WHERE source<>target"
            )
        elif undirected:
            relation = (
                f"SELECT * FROM ({relation}) UNION ALL SELECT id,target,source,kind,body "
                f"FROM ({relation}) WHERE source<>target"
            )
        if edge.incoming:
            left, right = right, left
        alias = f"g{len(self.sources)}"
        if edge.kind == Relationship.HAS_GAP and (not from_file or edge.upper > 1):
            raise ValueError("HAS_GAP requires a File source and one hop")
        if edge.name:
            if edge.name in self.bindings:
                raise ValueError("duplicate relationship variable")
            self.bindings[edge.name] = alias, None
        if edge.upper > 1:
            # SQLite hex gives a delimiter-free identity even for part-qualified JSON keys.
            relation = (
                f"WITH RECURSIVE links AS ({relation}), "
                "trail(source,target,depth,id) AS ("
                "SELECT source,target,1,','||hex(id)||',' FROM links WHERE target IS NOT NULL "
                "UNION ALL SELECT t.source,r.target,t.depth+1,t.id||hex(r.id)||',' "
                "FROM trail t JOIN links r ON r.source=t.target "
                f"WHERE t.depth<{edge.upper} AND r.target IS NOT NULL "
                "AND instr(t.id,','||hex(r.id)||',')=0) "
                f"SELECT * FROM trail WHERE depth>={edge.lower}"
            )
        self.sources.append(f"({relation}) AS {alias}")
        # Unary + on one CTE applies only to static relations with inbound/outbound indexes.
        indexed = edge.kind not in {
            Relationship.HAS_GAP,
            Relationship.CONTAINS,
            Relationship.DEFINES,
        }
        one_cte = indexed and (left in self.cte_aliases) != (right in self.cte_aliases)
        left_id = f"+{left}.id" if one_cte and left in self.cte_aliases else f"{left}.id"
        right_id = f"+{right}.id" if one_cte and right in self.cte_aliases else f"{right}.id"
        self.conditions.extend((f"{alias}.{start}={left_id}", f"{alias}.{end}={right_id}"))
        return alias

    def _property(self, name: str, key: str, *, as_json: bool = False) -> str:
        if name not in self.bindings:
            raise ValueError(f"unknown graph variable {name}")
        alias, label = self.bindings[name]
        prefix = f"{alias}." if alias else ""
        if label is None:
            table = EDGE
            json_table = EDGE_JSON
        elif label in {Label.FILE, Label.GAP}:
            fields = FILES if label == Label.FILE else GAPS
            if key in fields:
                return f"json_extract({prefix}body,'$.{key}')"
            if key not in (FILE_COLUMNS if label == Label.FILE else GAP_COLUMNS):
                raise ValueError(f"unknown {label} property {key}")
            return f"{prefix}{key}"
        else:
            table = NODE
            json_table = NODE_JSON
        if as_json and key in json_table:
            return json_table[key].format(t=prefix)
        if key not in table:
            raise ValueError(f"unknown graph property {key}")
        return table[key].format(t=prefix)

    def _expr(self, term: Term) -> str:
        args = term.args
        if term.kind is Rule.SYMBOL:
            if term.text.isascii() and term.text.isdecimal():
                return self._value(int(term.text))
            return self._property(term.text, "id")
        if term.kind is Rule.JSON_LITERAL:
            return self._value(json.loads(term.text.lower()))
        if term.kind is Rule.LITERAL:
            raw = term.text
            try:
                return self._value(ast.literal_eval(raw))
            except (ValueError, SyntaxError) as exc:
                raise ValueError("invalid graph literal") from exc
        if term.kind is Rule.PARAMETER:
            name = args[-1].text
            if name not in self.parameters:
                raise ValueError(f"missing parameter {name}")
            return self._value(self.parameters[name])
        if term.kind is Rule.PROPERTY and len(args) == 3 and args[0].kind is Rule.SYMBOL:
            return self._property(args[0].text, args[2].text)
        if term.kind in (Rule.OR, Rule.AND):
            op = " AND " if term.kind is Rule.AND else " OR "
            return "(" + op.join(self._expr(x) for x in args[::2]) + ")"
        if term.kind is Rule.NOT and len(args) == 2:
            return f"(NOT {self._expr(args[1])})"
        if term.kind is Rule.GROUP:
            return f"({self._expr(args[1])})"
        if term.kind is Rule.COMPARISON and len(args) == 3:
            if args[1].kind is Rule.SIGN:
                return f"({self._expr(args[0])} {args[1].text} {self._expr(args[2])})"
        if term.kind is Rule.ATOMIC and len(args) == 2:
            clause = args[1]
            left = self._expr(args[0])
            if clause.kind in (Rule.NULL, Rule.NOT_NULL):
                return f"({left} IS {'NOT ' if clause.kind is Rule.NOT_NULL else ''}NULL)"
            if clause.kind is Rule.STRING:
                prefix = clause.args[0].kind
                right = self._expr(clause.args[1])
                if prefix is Rule.CONTAINS:
                    return f"instr({left},{right})>0"
                if prefix is Rule.STARTS:
                    return f"instr({left},{right})=1"
                if prefix is Rule.ENDS:
                    return f"substr({left},length({left})-length({right})+1)={right}"
        raise ValueError(f"unsupported Cypher expression {term.kind}")

    def _column(self, term: Term) -> tuple[str, bool]:
        if term.kind is Rule.COUNT_ALL:
            return "count(*)", True
        if term.kind is Rule.FUNCTION:
            args = term.args
            fn = args[0].text.upper()
            distinct = len(args) == 5 and args[2].kind is Rule.DISTINCT
            if fn not in _AGGREGATES or len(args) != 4 + distinct:
                raise ValueError("unsupported aggregate")
            return f"{fn}({'DISTINCT ' if distinct else ''}{self._expr(args[-2])})", True
        if term.kind is Rule.SYMBOL and term.text in self.bindings:
            alias, label = self.bindings[term.text]
            columns: tuple[str, ...]
            if label is None:
                columns = ("id", "kind", "source", "target")
            elif label == Label.GAP:
                columns = GAP_COLUMNS
            elif label == Label.FILE:
                columns = FILE_COLUMNS
            else:
                columns = ("id", "kind", "name", "parent")
            fields = ",".join(f"'$.{key}',{alias}.{key}" for key in columns)
            return f"json_set({alias}.body,{fields})", False
        if _is_json_prop(term):
            return self._property(term.args[0].text, term.args[2].text, as_json=True), False
        return self._expr(term), False

    def compile(self, read: Read) -> str:
        # Push single-node AND predicates only for edge patterns without an r.id lookup.
        has_edges = any(p.steps for p in read.patterns)
        rels = {edge.name for pattern in read.patterns for edge, _ in pattern.steps if edge.name}
        nodes = {
            node.name
            for pattern in read.patterns
            for node in (pattern.first, *(n for _, n in pattern.steps))
            if node.name
        }
        clauses = [clause for pred in read.predicates for clause in conjuncts(pred)]
        can_push = has_edges and not any(_is_rel_id_eq(c, rels) for c in clauses)
        remaining: list[Term] = []
        for clause in clauses:
            refs = term_vars(clause)
            if can_push and len(refs) == 1 and (owner := next(iter(refs))) in nodes:
                self.pushed.setdefault(owner, []).append(clause)
            else:
                remaining.append(clause)
        for pattern in read.patterns:
            left_node = pattern.first
            left, left_label = self._node(left_node)
            hops: list[str] = []
            trail = ""
            for edge, node in pattern.steps:
                right, right_label = self._node(node)
                from_file = (not edge.incoming and left_label == Label.FILE) or (
                    not edge.outgoing and right_label == Label.FILE
                )
                prefer = (left_node.name in self.pushed) != (node.name in self.pushed)
                alias = self._chain(left, right, edge, from_file, prefer_endpoint=prefer)
                if edge.upper > 1:
                    if trail:
                        raise ValueError("use at most one variable-length segment per chain")
                    trail = alias
                else:
                    for previous in hops:
                        self.conditions.append(f"{alias}.id<>{previous}.id")
                    hops.append(alias)
                left_node, left, left_label = node, right, right_label
            if trail:
                for hop in hops:
                    self.conditions.append(f"instr({trail}.id,','||hex({hop}.id)||',')=0")
        self.conditions.extend(self._expr(term) for term in remaining)
        columns = [self._column(t) for t in read.columns.values()]
        sql = f"WITH {','.join(self.ctes)} " if self.ctes else ""
        sql += "SELECT " + ("DISTINCT " if read.distinct else "")
        sql += ",".join(x for x, _ in columns) + " FROM " + ",".join(self.sources)
        if self.conditions:
            sql += " WHERE " + " AND ".join(self.conditions)
        groups = [str(i) for i, (_, agg) in enumerate(columns, 1) if not agg]
        if groups and len(groups) < len(columns):
            sql += " GROUP BY " + ",".join(groups)
        order = []
        for name, desc in read.order:
            if name not in read.columns:
                raise ValueError("ORDER BY must use a RETURN column")
            term = read.columns[name]
            sort = (
                self._expr(term)
                if _is_json_prop(term)
                else str(list(read.columns).index(name) + 1)
            )
            order.append(sort + (" DESC" if desc else ""))
        for i, term in enumerate(read.columns.values(), 1):
            # Sort JSON-projected columns with their typed extraction expression, not raw JSON text.
            order.append(self._expr(term) if _is_json_prop(term) else str(i))
        limit = min(read.limit if read.limit is not None else _MAX_ROWS + 1, _MAX_ROWS + 1)
        return sql + " ORDER BY " + ",".join(order) + f" LIMIT {limit}"


def _is_rel_id_eq(term: Term, rels: set[str]) -> bool:
    if term.kind is not Rule.COMPARISON or len(term.args) != 3 or term.args[1].text != "=":
        return False
    left, _, right = term.args
    return any(
        (
            side.kind is Rule.PROPERTY
            and len(side.args) == 3
            and side.args[0].text in rels
            and side.args[2].text == "id"
        )
        or (side.kind is Rule.SYMBOL and side.text in rels)
        for side in (left, right)
    )


def query_graph(db: sqlite3.Connection, query: GraphQuery) -> GraphPage:
    """Run one read-only pattern with a bounded SQL work and response budget."""
    read = parse(query.pattern)
    compiler = _Compiler(query.parameters)
    sql = compiler.compile(read)
    deadline = time.monotonic() + 2
    remaining = 50_000

    def stop() -> int:
        nonlocal remaining
        remaining -= 1
        return int(remaining <= 0 or time.monotonic() >= deadline)

    rows: list[dict[str, _Value]] = []
    bytes_left = 4 << 20
    db.set_progress_handler(stop, 1000)
    try:
        for raw in db.execute(sql, compiler.values):
            bytes_left -= sum(len(value.encode()) for value in raw if isinstance(value, str))
            if bytes_left < 0:
                return {"items": rows, "truncated": True, "reason": "graph_byte_budget"}
            item: dict[str, _Value] = {}
            for (name, term), value in zip(read.columns.items(), raw, strict=True):
                if term.kind is Rule.SYMBOL and term.text in compiler.bindings:
                    value = json.loads(value)
                if term.kind is Rule.PROPERTY and value is not None:
                    if (
                        term.args[2].text in _JSON
                        and compiler.bindings[term.args[0].text][1] != Label.GAP
                    ):
                        value = json.loads(value)
                    if term.args[2].text == IS_TEST:
                        value = bool(value)
                item[name] = value
            rows.append(item)
    except sqlite3.OperationalError as exc:
        if exc.sqlite_errorcode == sqlite3.SQLITE_INTERRUPT:
            raise GraphBudgetExceeded("graph query exceeded its work budget") from exc
        raise
    finally:
        db.set_progress_handler(None, 0)
    return {"items": rows[:_MAX_ROWS], "truncated": len(rows) > _MAX_ROWS}
