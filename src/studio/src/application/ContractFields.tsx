export function Field({ id, label, value, onChange, multiline, readOnly }: {
  id: string; label: string; value: string; onChange(next: string): void; multiline?: boolean; readOnly?: boolean;
}) {
  return <label className="ce-field">{label}
    {multiline ? <textarea id={id} rows={2} value={value} readOnly={readOnly} onChange={event => onChange(event.currentTarget.value)} />
      : <input id={id} type="text" value={value} readOnly={readOnly} onChange={event => onChange(event.currentTarget.value)} />}
  </label>;
}

export function Choose({ id, label, value, options, onChange }: {
  id: string; label: string; value: string; options: readonly string[]; onChange(next: string): void;
}) {
  return <label className="ce-field">{label}
    <select id={id} value={value} onChange={event => onChange(event.currentTarget.value)}>
      <option value="">choose…</option>{options.map(name => <option key={name} value={name}>{name}</option>)}
    </select>
  </label>;
}
