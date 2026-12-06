import type { TypeExpr } from './model';

// One editing notation for TypeExpr that maps 1:1 to the JSON form:
//   text · eval.Conformity · optional<T> · list<T> · map<K, V> · result<T, E> · tuple<A, B, ...>
// The contract always stores the structured JSON form, never this text.

const ARITY: Record<string, [number, number]> = {
  optional: [1, 1],
  list: [1, 1],
  map: [2, 2],
  result: [2, 2],
  tuple: [2, Infinity],
};

const TOKEN = /\s*([a-z0-9][a-z0-9_-]*\.[A-Za-z_]\w*|[A-Za-z_]\w*|[<>,])/y;

export function parseType(text: string): TypeExpr {
  const tokens: string[] = [];
  let pos = 0;
  for (;;) {
    TOKEN.lastIndex = pos;
    const m = TOKEN.exec(text);
    if (m === null) break;
    tokens.push(m[1]!);
    pos = TOKEN.lastIndex;
  }
  if (text.slice(pos).trim() !== '') throw new Error(`Cannot read the type "${text}" at "${text.slice(pos).trim()}"`);
  let i = 0;
  const expr = (): TypeExpr => {
    const head = tokens[i++];
    if (head === undefined || head === '<' || head === '>' || head === ',') throw new Error(`Type expected in "${text}"`);
    if (tokens[i] !== '<') return head;
    const arity = ARITY[head];
    if (!arity) throw new Error(`"${head}" takes no type arguments`);
    i++;
    const args = [expr()];
    while (tokens[i] === ',') {
      i++;
      args.push(expr());
    }
    if (tokens[i++] !== '>') throw new Error(`">" expected in "${text}"`);
    if (args.length < arity[0] || args.length > arity[1]) throw new Error(`${head} takes ${arity[0]}${arity[1] === arity[0] ? '' : '+'} type arguments`);
    switch (head) {
      case 'optional': return { optional: args[0]! };
      case 'list': return { list: args[0]! };
      case 'map': return { map: [args[0]!, args[1]!] };
      case 'result': return { result: [args[0]!, args[1]!] };
      default: return { tuple: args };
    }
  };
  const out = expr();
  if (i !== tokens.length) throw new Error(`Unexpected "${tokens[i]}" in "${text}"`);
  return out;
}

export function formatType(t: TypeExpr): string {
  if (typeof t === 'string') return t;
  if ('optional' in t) return `optional<${formatType(t.optional)}>`;
  if ('list' in t) return `list<${formatType(t.list)}>`;
  if ('map' in t) return `map<${formatType(t.map[0])}, ${formatType(t.map[1])}>`;
  if ('result' in t) return `result<${formatType(t.result[0])}, ${formatType(t.result[1])}>`;
  return `tuple<${t.tuple.map(formatType).join(', ')}>`;
}

const UML_NAMES: Record<string, string> = { text: 'string', bool: 'boolean', unit: 'void', bytes: 'bytes', integer: 'integer', number: 'number' };

/** A UML-style label. A component prefix is dropped: the card shows the owner. */
export function umlType(t: TypeExpr): string {
  if (typeof t === 'string') return UML_NAMES[t] ?? t.slice(t.indexOf('.') + 1);
  if ('optional' in t) return `${umlType(t.optional)} | null`;
  if ('list' in t) {
    const inner = umlType(t.list);
    return inner.includes(' ') ? `(${inner})[]` : `${inner}[]`;
  }
  if ('map' in t) return `Map<${umlType(t.map[0])}, ${umlType(t.map[1])}>`;
  if ('result' in t) return `Result<${umlType(t.result[0])}, ${umlType(t.result[1])}>`;
  return `[${t.tuple.map(umlType).join(', ')}]`;
}

/** Every type name that the expression references, builtins included. */
export function typeNames(t: TypeExpr): string[] {
  if (typeof t === 'string') return [t];
  if ('optional' in t) return typeNames(t.optional);
  if ('list' in t) return typeNames(t.list);
  if ('map' in t) return t.map.flatMap(typeNames);
  if ('result' in t) return t.result.flatMap(typeNames);
  return t.tuple.flatMap(typeNames);
}
