import type { DiagnosticKind } from "./api.js";

// Whose fault a diagnostic is, as the page tells them apart: a refusal of the program, a warning, which fails nothing,
// and a defect of the compiler, which is no fault of the program.

/** The class every view marks a diagnostic of `kind` with. */
export function kindClass(kind: DiagnosticKind): string {
  if (kind === "Warning") {
    return "warning";
  }

  if (kind === "Compiler") {
    return "defect";
  }

  return "error";
}

/** The word a view labels a diagnostic of `kind` with. */
export function kindLabel(kind: DiagnosticKind): string {
  if (kind === "Warning") {
    return "warning";
  }

  if (kind === "Compiler") {
    return "compiler defect";
  }

  return "error";
}
