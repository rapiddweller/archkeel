# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Store-schema SQL vocabulary and source builders for Explorer graph queries."""

from __future__ import annotations

from ._cypher import Label, Relationship
from .call_evidence import ALL_ELEMENTS_CTE, ALL_REL_EVIDENCE_CTE, ALL_RELATIONS_CTE

DEFINITION = "id GLOB 'definition[:@]*'"
LABELS = {
    Label.MODULE: "kind='module'",
    Label.FUNCTION: "kind='function'",
    Label.METHOD: "kind='method'",
    Label.CLASS: "kind='class'",
    Label.COMPONENT: "kind='component'",
    Label.PART: "kind='part'",
    Label.DEFINITION: DEFINITION,
    Label.TEST: "json_extract(body,'$.is_test')=1",
}
FILES = (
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
GAPS = ("path", "part", "reason", "line", "end_line", "column", "evidence")
IS_TEST = "is_test"
NODE = {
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
    IS_TEST: "json_extract({t}body,'$.is_test')",
    "evidence": "json_extract({t}body,'$.declaration_evidence')",
}
EDGE = {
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
# SQLite `->` preserves JSON types on projection; `nullif` skips JSON null like coalesce.
NODE_JSON = {
    "evidence": "nullif({t}body->'$.declaration_evidence','null')",
}
EDGE_JSON = {
    "binding": "coalesce(nullif({t}body->'$.connector.binding','null'),"
    "nullif({t}body->'$.binding','null'))",
    "evidence": "nullif({t}body->'$.evidence','null')",
}
STATIC = {
    Relationship.CALLS: "kind='call'",
    Relationship.HTTP: "kind='call' AND json_extract(body,'$.connector.kind')='http'",
    Relationship.SPAWNS: "kind='call' AND json_extract(body,'$.connector.kind')='process'",
    Relationship.IMPORTS: "kind='import_site'",
}
FILE_COLUMNS = ("id", "kind", "name")
GAP_COLUMNS = ("id", "kind")
GAP_BODY = (
    "json_set(coalesce(body,'{}'),'$.part',part,'$.path',path,'$.kind',kind,"
    "'$.reason',reason,'$.line',line,'$.end_line',end_line,'$.column',col,"
    "'$.evidence',evidence_id,'$.fact_id',body->'id')"
)


def node_sql(label: Label | None) -> str:
    """Return the SQL subquery for one node label over the attached Base + Code store."""
    # Materialize synthetic identities so SQLite can index both sides of HAS_GAP.
    if label == Label.FILE:
        names = {"source": "source_state", "source_calls": "source_calls_state"}
        props = ",".join(f"'{k}',{names.get(k, k)}" for k in FILES)
        return (
            "(WITH files AS MATERIALIZED (SELECT json_array('file',part,path) id,"
            f"'file' kind,path name,json_object({props}) body "
            "FROM code.code_file) SELECT * FROM files)"
        )
    if label == Label.GAP:
        return (
            "(WITH gaps AS MATERIALIZED (SELECT json_array('gap',part,path,seq) id,"
            f"kind,{GAP_BODY} body "
            "FROM code.code_file_gap) SELECT * FROM gaps)"
        )
    base_elements = (
        f"(WITH {ALL_ELEMENTS_CTE} SELECT id, name, kind, parent, "
        "json_set(coalesce(body,'{}'),'$.part',part,'$.language',language,"
        "'$.path',path,'$.is_test',is_test,"
        "'$.body_end_line',body_end_line,'$.source',loc_ref,"
        "'$.declaration_evidence',CASE "
        "WHEN json_type(body,'$.declaration_evidence[0].col') IS NOT NULL "
        "OR json_type(body,'$.declaration_evidence[0].column')!='integer' "
        "THEN json_set(body->'declaration_evidence','$[0]',json_patch("
        "body->'declaration_evidence'->0,json_object('col',NULL,'column',loc_col))) "
        "WHEN json_type(body,'$.declaration_evidence')='array' "
        "THEN json(body)->'declaration_evidence' "
        "WHEN loc_ref IS NOT NULL THEN json_array(json_patch("
        "json_object('path',loc_path,'line',loc_line,'reference',loc_ref),"
        "json_object('end_line',loc_end_line,'column',loc_col,'part',part))) END) body "
        "FROM all_el)"
    )
    if not label:
        return base_elements
    return f"(SELECT * FROM {base_elements} WHERE {LABELS[label]})"


def edge_sql(kind: Relationship, from_file: bool, *, prefer_endpoint: bool = False) -> str:
    """Return the SQL subquery for one relationship kind over the attached Base + Code store."""
    if kind == Relationship.HAS_GAP:
        return (
            "SELECT 'gap:'||seq id,json_array('file',part,path) source,"
            "json_array('gap',part,path,seq) target,'has_gap' kind, "
            f"json_object('evidence',json_array({GAP_BODY})) body FROM code.code_file_gap"
        )
    if kind in {Relationship.CONTAINS, Relationship.DEFINES}:
        condition = DEFINITION if kind == Relationship.DEFINES else "parent IS NOT NULL"
        owner = "parent"
        if from_file:
            owner = (
                "json_array('file',json_extract(body,'$.part')," + NODE["path"].format(t="") + ")"
            )
        src = node_sql(None)
        return (
            f"SELECT '{kind}:'||id id,{owner} source,id target,'{kind}' kind,"
            "json_object('evidence',json_extract(body,'$.declaration_evidence')) body "
            f"FROM {src} WHERE {condition}"
        )
    condition = STATIC[kind] if kind else "kind IN ('call','import_site')"
    if prefer_endpoint:
        # Unary + stops SQLite from scanning relation_kind_res before an endpoint filter.
        condition = f"+{condition}"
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
