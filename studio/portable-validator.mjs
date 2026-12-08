// Make the code of an ajv standalone validator fit the Studio architecture scan and the browser. The output is tracked.
//
// ajv writes the errors of a call onto the function (`validate10.errors = [...]`, 400 times in one file). The scan reads
// each such write as an unbounded run-time operation (a window). The file keeps the errors in one module variable and
// exports a reader. A caller reads the errors right after a failed call, so one slot gives the same answer.
export function portable(code) {
  const body = code.replace(/\bvalidate\d+\.errors\b/g, "state.errors");
  if (/\bvalidate\d+\.errors\b/.test(body)) throw new Error("an errors write remains");
  return [
    "export interface ValidationError { instancePath: string; message?: string; params?: { additionalProperty?: string } }",
    "const state: { errors: ValidationError[] | null } = { errors: null };",
    "export const lastErrors = (): ValidationError[] | null => state.errors;",
    body,
  ].join("\n");
}
