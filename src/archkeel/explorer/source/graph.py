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
    parse,
)
from .call_evidence import ALL_ELEMENTS_CTE, ALL_REL_EVIDENCE_CTE, ALL_RELATIONS_CTE

_MAX_ROWS = 1000
_DEFINITION = "id GLOB 'definition[:@]*'"
_LABELS = {
    Label.MODULE: "kind='module'",
    Label.FUNCTION: "kind='function'",
    Label.METHOD: "kind='method'",
    Label.CLASS: "kind='class'",
    Label.COMPONENT: "kind='component'",
    Label.PART: "kind='part'",
    Label.DEFINITION: _DEFINITION,
    Label.TEST: "json_extract(body,'$.is_test')=1",
}
_FILES = (
    "path",
    "part",
    "language",
    "digest",
    "status",
    "reason",
    "source",
    "source_calls",
    "definitions",
    "imports",
    "calls",
    "tests",
    "unlinked_calls",
)
_GAPS = ("path", "part", "reason", "line", "end_line", "column", "evidence")
_IS_TEST = "is_test"
_NODE = {
    "id": "{t}id",
    "kind": "{t}kind",
    "qualified_name": "{t}name",
    "name": "coalesce(json_extract({t}body,'$.display_name'),{t}name)",
    "part": "json_extract({t}body,'$.part')",
    "language": "json_extract({t}body,'$.language')",
    "path": "coalesce(json_extract({t}body,'$.declaration_evidence[0].path'),"
    "json_extract({t}body,'$.path'))",
    "line": "json_extract({t}body,'$.declaration_evidence[0].line')",
    "reference": "json_extract({t}body,'$.source')",
    _IS_TEST: "json_extract({t}body,'$.is_test')",
    "evidence": "json_extract({t}body,'$.declaration_evidence')",
}
_EDGE = {
    "id": "{t}id",
    "kind": "{t}kind",
    "source": "{t}source",
    "target": "{t}target",
    "path": "json_extract({t}body,'$.evidence[0].path')",
    "line": "json_extract({t}body,'$.evidence[0].line')",
    "reference": "json_extract({t}body,'$.evidence[0].reference')",
    "method": "json_extract({t}body,'$.connector.method')",
    "url": "json_extract({t}body,'$.connector.url')",
    "executable": "json_extract({t}body,'$.connector.executable')",
    "binding": "coalesce(json_extract({t}body,'$.connector.binding'),"
    "json_extract({t}body,'$.binding'))",
    **{
        k: f"json_extract({{t}}body,'$.{k}')"
        for k in (
            "resolution",
            "evidence",
            "reason",
            "expression",
            "part",
        )
    },
}
_STATIC = {
    Relationship.CALLS: "kind='call'",
    Relationship.HTTP: "kind='call' AND json_extract(body,'$.connector.kind')='http'",
    Relationship.SPAWNS: "kind='call' AND json_extract(body,'$.connector.kind')='process'",
    Relationship.IMPORTS: "kind='import_site'",
}
_AGGREGATES = ("COUNT", "SUM", "MIN", "MAX")
_FILE_COLUMNS = ("id", "kind", "name")
_GAP_COLUMNS = ("id", "kind")
_JSON = ("binding", "evidence")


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
            "elements": list(_NODE),
            "relationships": list(_EDGE),
            Label.FILE: [*_FILE_COLUMNS, *_FILES],
            Label.GAP: [*_GAP_COLUMNS, *_GAPS],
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


_GAP_BODY = (
    "json_set(coalesce(body,'{}'),'$.part',part,'$.path',path,'$.kind',kind,"
    "'$.reason',reason,'$.line',line,'$.end_line',end_line,'$.column',col,"
    "'$.evidence',evidence_id,'$.fact_id',body->'id')"
)


def _nodes(label: Label | None) -> str:
    # Materialize synthetic identities so SQLite can index both sides of HAS_GAP.
    if label == Label.FILE:
        names = {"source": "source_state", "source_calls": "source_calls_state"}
        props = ",".join(f"'{k}',{names.get(k, k)}" for k in _FILES)
        return (
            "(WITH files AS MATERIALIZED (SELECT json_array('file',part,path) id,"
            f"'file' kind,path name,json_object({props}) body "
            "FROM code.code_file) SELECT * FROM files)"
        )
    if label == Label.GAP:
        return (
            "(WITH gaps AS MATERIALIZED (SELECT json_array('gap',part,path,seq) id,"
            f"kind,{_GAP_BODY} body "
            "FROM code.code_file_gap) SELECT * FROM gaps)"
        )
    base_elements = (
        f"(WITH {ALL_ELEMENTS_CTE} SELECT id, name, kind, parent, "
        "json_set(coalesce(body,'{}'),'$.part',part,'$.language',language,"
        "'$.path',path,'$.is_test',is_test,"
        "'$.body_end_line',body_end_line,'$.source',loc_ref,"
        "'$.declaration_evidence',CASE WHEN json_type(body,'$.declaration_evidence')='array' "
        "THEN json(body)->'declaration_evidence' "
        "WHEN loc_ref IS NOT NULL THEN json_array(json_patch("
        "json_object('path',loc_path,'line',loc_line,'reference',loc_ref),"
        "json_object('end_line',loc_end_line,'column',loc_col,'part',part))) END) body "
        "FROM all_el)"
    )
    if not label:
        return base_elements
    return f"(SELECT * FROM {base_elements} WHERE {_LABELS[label]})"


def _edges(kind: Relationship, from_file: bool) -> str:
    if kind == Relationship.HAS_GAP:
        return (
            "SELECT 'gap:'||seq id,json_array('file',part,path) source,"
            "json_array('gap',part,path,seq) target,'has_gap' kind, "
            f"json_object('evidence',json_array({_GAP_BODY})) body FROM code.code_file_gap"
        )
    if kind in {Relationship.CONTAINS, Relationship.DEFINES}:
        condition = _DEFINITION if kind == Relationship.DEFINES else "parent IS NOT NULL"
        owner = "parent"
        if from_file:
            owner = (
                "json_array('file',json_extract(body,'$.part')," + _NODE["path"].format(t="") + ")"
            )
        src = _nodes(None)
        return (
            f"SELECT '{kind}:'||id id,{owner} source,id target,'{kind}' kind,"
            "json_object('evidence',json_extract(body,'$.declaration_evidence')) body "
            f"FROM {src} WHERE {condition}"
        )
    condition = _STATIC[kind] if kind else "kind IN ('call','import_site')"
    all_rels = (
        f"(WITH {ALL_RELATIONS_CTE}, {ALL_REL_EVIDENCE_CTE} "
        "SELECT r.id,r.source,r.target,r.kind,"
        "json_set(coalesce(r.body,'{}'),'$.resolution',r.resolution,"
        "'$.part',r.part,'$.fact_id',r.fact_id,'$.evidence',"
        "(SELECT json_group_array(json_patch("
        "json_object('path',re.path,'line',re.line,'reference',re.ref_id),"
        "json_object('end_line',re.end_line,'column',re.col,'role',re.role,"
        "'part',coalesce(re.part,r.part)))) "
        "FROM (SELECT * FROM all_rel_ev WHERE relation_id=r.id ORDER BY seq) re)) body "
        "FROM all_rel r)"
    )
    return f"SELECT id,source,target,kind,body FROM {all_rels} WHERE {condition}"


@dataclass
class _Compiler:
    """Only trusted graph fields and generated aliases contribute SQL identifiers."""

    parameters: Mapping[str, _Scalar]
    values: list[_Scalar] = field(default_factory=list)
    sources: list[str] = field(default_factory=list)
    conditions: list[str] = field(default_factory=list)
    bindings: dict[str, tuple[str, Label | None]] = field(default_factory=dict)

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
        self.sources.append(f"{_nodes(node.label)} AS {alias}")
        if node.name:
            self.bindings[node.name] = alias, node.label
        return alias, node.label

    def _chain(self, left: str, right: str, edge: Edge, from_file: bool) -> str:
        relation = _edges(edge.kind, from_file)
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
        self.conditions.extend((f"{alias}.{start}={left}.id", f"{alias}.{end}={right}.id"))
        return alias

    def _property(self, name: str, key: str) -> str:
        if name not in self.bindings:
            raise ValueError(f"unknown graph variable {name}")
        alias, label = self.bindings[name]
        if label is None:
            table = _EDGE
        elif label in {Label.FILE, Label.GAP}:
            fields = _FILES if label == Label.FILE else _GAPS
            if key in fields:
                return f"json_extract({alias}.body,'$.{key}')"
            if key not in (_FILE_COLUMNS if label == Label.FILE else _GAP_COLUMNS):
                raise ValueError(f"unknown {label} property {key}")
            return f"{alias}.{key}"
        else:
            table = _NODE
        if key not in table:
            raise ValueError(f"unknown graph property {key}")
        return table[key].format(t=alias + ".")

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
                columns = _GAP_COLUMNS
            elif label == Label.FILE:
                columns = _FILE_COLUMNS
            else:
                columns = ("id", "kind", "name", "parent")
            fields = ",".join(f"'$.{key}',{alias}.{key}" for key in columns)
            return f"json_set({alias}.body,{fields})", False
        return self._expr(term), False

    def compile(self, read: Read) -> str:
        for pattern in read.patterns:
            left, left_label = self._node(pattern.first)
            hops: list[str] = []
            trail = ""
            for edge, node in pattern.steps:
                right, right_label = self._node(node)
                from_file = (not edge.incoming and left_label == Label.FILE) or (
                    not edge.outgoing and right_label == Label.FILE
                )
                alias = self._chain(left, right, edge, from_file)
                if edge.upper > 1:
                    if trail:
                        raise ValueError("use at most one variable-length segment per chain")
                    trail = alias
                else:
                    for previous in hops:
                        self.conditions.append(f"{alias}.id<>{previous}.id")
                    hops.append(alias)
                left, left_label = right, right_label
            if trail:
                for hop in hops:
                    self.conditions.append(f"instr({trail}.id,','||hex({hop}.id)||',')=0")
        self.conditions.extend(self._expr(term) for term in read.predicates)
        columns = [self._column(t) for t in read.columns.values()]
        sql = "SELECT " + ("DISTINCT " if read.distinct else "")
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
            order.append(str(list(read.columns).index(name) + 1) + (" DESC" if desc else ""))
        order.extend(str(i) for i in range(1, len(columns) + 1))
        limit = min(read.limit if read.limit is not None else _MAX_ROWS + 1, _MAX_ROWS + 1)
        return sql + " ORDER BY " + ",".join(order) + f" LIMIT {limit}"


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
                    if term.args[2].text == _IS_TEST:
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
