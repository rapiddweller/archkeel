# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Admit a bounded read-only subset of the generated Cypher grammar."""

from __future__ import annotations

from dataclasses import dataclass
from enum import StrEnum
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from antlr4 import ParserRuleContext  # type: ignore[import-untyped]
    from antlr4_cypher import CypherParser  # type: ignore[import-untyped]

MAX_HOPS = 10
MAX_CHARACTERS = 4096


class GraphBudgetExceeded(ValueError):
    """The graph request exceeded a parser or query execution limit."""


class Label(StrEnum):
    ELEMENT = ""
    MODULE = "Module"
    FUNCTION = "Function"
    METHOD = "Method"
    CLASS = "Class"
    COMPONENT = "Component"
    PART = "Part"
    DEFINITION = "Definition"
    TEST = "Test"
    FILE = "File"
    GAP = "Gap"


class Relationship(StrEnum):
    STATIC = ""
    CALLS = "CALLS"
    HTTP = "HTTP_CALLS"
    SPAWNS = "SPAWNS"
    IMPORTS = "IMPORTS"
    CONTAINS = "CONTAINS"
    DEFINES = "DEFINES"
    HAS_GAP = "HAS_GAP"


class Rule(StrEnum):
    SYMBOL = "symbol"
    LITERAL = "literal"
    PARAMETER = "parameter"
    PROPERTY = "propertyExpression"
    OR = "expression"
    AND = "andExpression"
    NOT = "notExpression"
    GROUP = "parenthesizedExpression"
    COMPARISON = "comparisonExpression"
    SIGN = "comparisonSigns"
    ATOMIC = "atomicExpression"
    STRING = "stringExpression"
    CONTAINS = "CONTAINS"
    STARTS = "STARTS"
    ENDS = "ENDS"
    JSON_LITERAL = "jsonLiteral"
    DISTINCT = "DISTINCT"
    NOT_NULL = "notNull"
    NULL = "nullExpression"
    COUNT_ALL = "countAll"
    FUNCTION = "functionInvocation"
    TOKEN = "terminal"


@dataclass(frozen=True)
class Term:
    """An expression with its grammar production and original projection spelling."""

    kind: Rule
    args: tuple[Term, ...]
    text: str


def _term(ctx: ParserRuleContext) -> Term:
    from antlr4 import TerminalNode
    from antlr4_cypher import CypherParser as Grammar

    text = str(ctx.getText())
    if isinstance(ctx, TerminalNode):
        marker = Rule.DISTINCT if ctx.getSymbol().type == Grammar.DISTINCT else Rule.TOKEN
        return Term(marker, (), text)
    if isinstance(ctx, Grammar.NullExpressionContext):
        return Term(Rule.NOT_NULL if ctx.NOT() else Rule.NULL, (), text)
    if isinstance(ctx, Grammar.StringExpPrefixContext):
        prefix = {
            Grammar.CONTAINS: Rule.CONTAINS,
            Grammar.STARTS: Rule.STARTS,
            Grammar.ENDS: Rule.ENDS,
        }
        return Term(prefix[ctx.start.type], (), text)
    if isinstance(ctx, Grammar.LiteralContext):
        literal = Rule.JSON_LITERAL if ctx.boolLit() or ctx.NULL_W() else Rule.LITERAL
        return Term(literal, (), text)
    if isinstance(ctx, Grammar.ComparisonSignsContext):
        operators = {
            Grammar.ASSIGN: "=",
            Grammar.NOT_EQUAL: "<>",
            Grammar.LT: "<",
            Grammar.GT: ">",
            Grammar.LE: "<=",
            Grammar.GE: ">=",
        }
        return Term(Rule.SIGN, (), operators[ctx.start.type])
    if isinstance(ctx, Grammar.SymbolContext):
        return Term(Rule.SYMBOL, (), text)
    children = tuple(_term(c) for c in ctx.getChildren() if c.getText().strip())
    if len(children) == 1:
        return children[0]
    return Term(Rule(Grammar.ruleNames[ctx.getRuleIndex()]), children, text)


@dataclass(frozen=True)
class Node:
    """A named or anonymous node and optional label."""

    name: str
    label: Label


@dataclass(frozen=True)
class Edge:
    """An oriented typed relationship or explicitly bounded trail."""

    name: str
    kind: Relationship
    incoming: bool
    outgoing: bool
    lower: int
    upper: int


@dataclass(frozen=True)
class Pattern:
    """One connected chain of nodes and relationships."""

    first: Node
    steps: list[tuple[Edge, Node]]


@dataclass(frozen=True)
class Read:
    """An admitted MATCH query with projection, ordering and optional limit."""

    patterns: list[Pattern]
    predicates: list[Term]
    columns: dict[str, Term]
    distinct: bool
    order: list[tuple[str, bool]]
    limit: int | None


def _node(node: CypherParser.NodePatternContext) -> Node:
    if node.properties():
        raise ValueError("use WHERE rather than inline properties")
    labels = node.nodeLabels().name() if node.nodeLabels() else []
    if len(labels) > 1:
        raise ValueError("only one label per node is supported")
    return Node(
        node.symbol().getText() if node.symbol() else "",
        Label(labels[0].getText()) if labels else Label.ELEMENT,
    )


def _edge(rel: CypherParser.RelationshipPatternContext) -> Edge:
    detail = rel.relationDetail()
    if detail and detail.properties() or rel.LT() and rel.GT():
        raise ValueError("invalid relationship pattern")
    kinds = detail.relationshipTypes().name() if detail and detail.relationshipTypes() else []
    if len(kinds) > 1:
        raise ValueError("only one relationship type is supported")
    name = detail.symbol().getText() if detail and detail.symbol() else ""
    lower = upper = 1
    if detail and (bounds := detail.rangeLit()):
        values = [int(x.getText()) for x in bounds.Integer()]
        if name or len(values) != (2 if bounds.RANGE() else 1):
            raise ValueError("variable paths must be anonymous and bounded")
        lower, upper = values[0], values[-1]
        if not 1 <= lower <= upper <= MAX_HOPS:
            raise ValueError(f"path bounds must be between 1 and {MAX_HOPS}")
    return Edge(
        name,
        Relationship(kinds[0].getText()) if kinds else Relationship.STATIC,
        bool(rel.LT()),
        bool(rel.GT()),
        lower,
        upper,
    )


def parse(query: str) -> Read:
    """Require a complete parse and reject every non-MATCH clause before translation."""
    from antlr4 import (
        CommonTokenStream,
        InputStream,
    )
    from antlr4.error.ErrorListener import ErrorListener  # type: ignore[import-untyped]
    from antlr4_cypher import CypherLexer, CypherParser

    class _SyntaxErrors(ErrorListener):  # type: ignore[misc]
        # Recovery can skip an unsupported character and change the predicate.
        def syntaxError(
            self,
            _recognizer: object,
            _token: object,
            line: int,
            column: int,
            _message: str,
            _exception: object,
        ) -> None:
            raise ValueError(f"invalid Cypher syntax at {line}:{column + 1}")

    if not 1 <= len(query) <= MAX_CHARACTERS:
        raise ValueError(f"Cypher query length must be between 1 and {MAX_CHARACTERS}")
    listener = _SyntaxErrors()
    lexer = CypherLexer(InputStream(query))
    lexer.removeErrorListeners()
    lexer.addErrorListener(listener)
    tokens = CommonTokenStream(lexer)
    tokens.fill()
    depth = 0
    for token in tokens.tokens:
        if token.type in (lexer.LPAREN, lexer.LBRACK, lexer.LBRACE):
            depth += 1
        elif token.type in (lexer.RPAREN, lexer.RBRACK, lexer.RBRACE):
            depth -= 1
        if depth > 12 or len(tokens.tokens) > 512:
            raise GraphBudgetExceeded("Cypher query exceeds parsing budget")
    parser = CypherParser(tokens)
    parser.removeErrorListeners()
    parser.addErrorListener(listener)
    regular = parser.script().query().regularQuery()
    if not regular or regular.unionSt():
        raise ValueError("only a single MATCH query is supported")
    stmt = regular.singleQuery().singlePartQ()
    if not stmt or stmt.updatingStatement() or not stmt.returnSt() or not stmt.readingStatement():
        raise ValueError("expected read-only MATCH and RETURN")
    patterns: list[Pattern] = []
    filters: list[Term] = []
    for read in stmt.readingStatement():
        match = read.matchSt()
        if not match or match.OPTIONAL():
            raise ValueError("only MATCH is supported")
        clause = match.patternWhere()
        if clause.where():
            filters.append(_term(clause.where().expression()))
        for part in clause.pattern().patternPart():
            chain = part.patternElem()
            if part.symbol() or not chain.nodePattern():
                raise ValueError("expected a node at the start of the pattern")
            steps = [
                (_edge(step.relationshipPattern()), _node(step.nodePattern()))
                for step in chain.patternElemChain()
            ]
            patterns.append(Pattern(_node(chain.nodePattern()), steps))
    if sum(1 + len(p.steps) for p in patterns) > 16:
        raise GraphBudgetExceeded("pattern exceeds graph query budget")

    body = stmt.returnSt().projectionBody()
    if body.skipSt() or body.projectionItems().MULT():
        raise ValueError("use explicit RETURN columns and MCP paging")
    columns: dict[str, Term] = {}
    for item in body.projectionItems().projectionItem():
        term = _term(item.expression())
        name = item.symbol().getText() if item.symbol() else term.text
        if name in columns:
            raise ValueError("duplicate RETURN column, use AS")
        columns[name] = term
    order = [
        (item.expression().getText(), bool(item.DESC() or item.DESCENDING()))
        for item in (body.orderSt().orderItem() if body.orderSt() else [])
    ]
    limit = None
    if body.limitSt():
        raw = body.limitSt().expression().getText()
        if not raw.isascii() or not raw.isdecimal() or len(raw) > 9:
            raise ValueError("LIMIT must be a non-negative integer")
        limit = int(raw)
    return Read(patterns, filters, columns, bool(body.DISTINCT()), order, limit)
