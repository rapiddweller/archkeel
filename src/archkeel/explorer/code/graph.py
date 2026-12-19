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
from dataclasses import dataclass, field

from ..records.locations import Row
from ._cypher import Edge, Label, Node, Read, Relationship, Rule, Term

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


def graph_schema() -> Row:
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
        "limits": {"hops": 10, "rows": _MAX_ROWS, "characters": 4096},
        "notes": [
            "Use explicit File and Gap labels. Unlabelled nodes select Explorer elements.",
            "Only linked edges match. CALLS includes static candidates and connectors. "
            "Return r.resolution, r.binding and r.evidence to inspect a relationship.",
            "Use WHERE for properties. ORDER BY requires projected columns. "
            "Use at most one anonymous variable-length segment per chain with explicit bounds.",
        ],
    }


def _nodes(label: Label | None) -> str:
    # Materialize synthetic identities so SQLite can index both sides of HAS_GAP.
    if label == Label.FILE:
        props = ",".join(
            f"'{k}',{col}"
            for k, col in (
                (
                    k,
                    "source_state"
                    if k == "source"
                    else "source_calls_state"
                    if k == "source_calls"
                    else k,
                )
                for k in _FILES
            )
        )
        return (
            "(WITH files AS MATERIALIZED (SELECT json_array('file',part,path) id,"
            f"'file' kind,path name,json_object({props}) body "
            "FROM code.code_file) SELECT * FROM files)"
        )
    if label == Label.GAP:
        return (
            "(WITH gaps AS MATERIALIZED (SELECT json_array('gap',part,path,seq) id,"
            "kind,json_set(body,'$.part',part,'$.path',path) body "
            "FROM code.code_file_gap) SELECT * FROM gaps)"
        )
    base_elements = (
        "(SELECT e.id, e.name, e.kind, e.parent, "
        "json_set(coalesce(e.body,'{}'),'$.part',e.part,'$.language',e.language,"
        "'$.path',e.path,'$.is_test',e.is_test,"
        "'$.body_end_line',e.body_end_line,'$.source',l.ref_id,"
        "'$.declaration_evidence',CASE WHEN json_type(e.body,'$.declaration_evidence')='array' "
        "THEN json(e.body)->'declaration_evidence' "
        "WHEN l.ref_id IS NOT NULL THEN json_array(json_patch("
        "json_object('path',sf.path,'line',l.line,'reference',l.ref_id),"
        "json_object('end_line',l.end_line,'column',l.col,'part',e.part))) END) body "
        "FROM main.element e LEFT JOIN main.location l ON l.loc_id=e.source_loc_id "
        "LEFT JOIN main.source_file sf ON sf.file_id=l.file_id "
        "UNION ALL "
        "SELECT e.id, e.name, e.kind, e.parent, "
        "json_set(coalesce(e.body,'{}'),'$.part',e.part,'$.language',e.language,"
        "'$.path',e.path,'$.is_test',e.is_test,"
        "'$.body_end_line',e.body_end_line,'$.source',l.ref_id,"
        "'$.declaration_evidence',CASE WHEN json_type(e.body,'$.declaration_evidence')='array' "
        "THEN json(e.body)->'declaration_evidence' "
        "WHEN l.ref_id IS NOT NULL THEN json_array(json_patch("
        "json_object('path',sf.path,'line',l.line,'reference',l.ref_id),"
        "json_object('end_line',l.end_line,'column',l.col,'part',e.part))) END) body "
        "FROM code.code_element e LEFT JOIN code.location l ON l.loc_id=e.source_loc_id "
        "LEFT JOIN code.source_file sf ON sf.file_id=l.file_id)"
    )
    if not label:
        return base_elements
    return f"(SELECT * FROM {base_elements} WHERE {_LABELS[label]})"


def _edges(kind: Relationship, from_file: bool) -> str:
    if kind == Relationship.HAS_GAP:
        return (
            "SELECT 'gap:'||seq id,json_array('file',part,path) source,"
            "json_array('gap',part,path,seq) target,'has_gap' kind, "
            "json_object('evidence',json_array(json(body))) body FROM code.code_file_gap"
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
    main_ev = (
        "(SELECT json_group_array(json_patch("
        "json_object('path',sf.path,'line',l.line,'reference',l.ref_id),"
        "json_object('end_line',l.end_line,'column',l.col,'role',re.role,"
        "'part',coalesce(re.part,r.part)))) "
        "FROM (SELECT * FROM main.relation_evidence WHERE relation_id=r.id ORDER BY seq) re "
        "JOIN main.location l ON l.loc_id=re.loc_id "
        "JOIN main.source_file sf ON sf.file_id=l.file_id)"
    )
    code_ev = (
        "(SELECT json_group_array(json_patch("
        "json_object('path',sf.path,'line',l.line,'reference',l.ref_id),"
        "json_object('end_line',l.end_line,'column',l.col,'role',re.role,"
        "'part',coalesce(re.part,r.part)))) "
        "FROM (SELECT * FROM code.code_relation_evidence WHERE relation_id=r.id ORDER BY seq) re "
        "JOIN code.location l ON l.loc_id=re.loc_id "
        "JOIN code.source_file sf ON sf.file_id=l.file_id)"
    )
    all_rels = (
        "(SELECT r.id,r.source,r.target,r.kind,"
        "json_set(coalesce(r.body,'{}'),'$.resolution',r.resolution,"
        f"'$.part',r.part,'$.fact_id',r.fact_id,'$.evidence',{main_ev}) body "
        "FROM main.relation r "
        "WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
        "UNION ALL "
        "SELECT r.id,r.source,r.target,r.kind,"
        "json_set(coalesce(r.body,'{}'),'$.resolution',r.resolution,"
        f"'$.part',r.part,'$.fact_id',r.fact_id,'$.evidence',{code_ev}) body "
        "FROM code.code_relation r)"
    )
    return f"SELECT id,source,target,kind,body FROM {all_rels} WHERE {condition}"


@dataclass
class _Query:
    """Only trusted graph fields and generated aliases contribute SQL identifiers."""

    parameters: Row
    values: list[object] = field(default_factory=list)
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
        if not edge.outgoing and not edge.incoming:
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
        self.conditions.extend((f"{alias}.source={left}.id", f"{alias}.target={right}.id"))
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
            alias, _ = self.bindings[term.text]
            return f"{alias}.body", False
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


def query_graph(
    db: sqlite3.Connection,
    query: str,
    parameters: Row,
) -> Row:
    """Run one read-only pattern with a bounded SQL work and response budget."""
    from ._cypher import parse

    read = parse(query)
    compiler = _Query(parameters)
    sql = compiler.compile(read)
    deadline = time.monotonic() + 2
    remaining = 50_000

    def stop() -> int:
        nonlocal remaining
        remaining -= 1
        return int(remaining <= 0 or time.monotonic() >= deadline)

    rows: list[Row] = []
    bytes_left = 4 << 20
    db.set_progress_handler(stop, 1000)
    try:
        for raw in db.execute(sql, compiler.values):
            bytes_left -= sum(len(value.encode()) for value in raw if isinstance(value, str))
            if bytes_left < 0:
                return {"items": rows, "truncated": True, "reason": "graph_byte_budget"}
            item = {}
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
            raise ValueError("graph query exceeded its work budget") from exc
        raise
    finally:
        db.set_progress_handler(None, 0)
    return {"items": rows[:_MAX_ROWS], "truncated": len(rows) > _MAX_ROWS}
