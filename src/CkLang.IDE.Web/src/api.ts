// The IDE's server, as the page calls it. Every answer is the compiler's; the page computes no size, offset or class.

/** The header the server asks of every API request, which a page of another site cannot send. */
const API_HEADER = "X-Ckc-Ide";

export interface Tree {
  name: string;
  files: string[];
}

export type DiagnosticKind = "Program" | "Compiler" | "Warning";

export interface Diagnostic {
  file: string | null;
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
  kind: DiagnosticKind;
  code: string;
  message: string;
  text: string;
}

export interface Lexed {
  classes: string[];
  highlights: number[];
  refused: boolean;
  diagnostics: Diagnostic[];
}

export interface Compiled {
  clean: boolean;
  diagnostics: Diagnostic[];
}

export interface TypeId {
  index: number;
}

export interface MemorySlot {
  kind: string;
  name: string;
  type: string;
  offset: number;
  size: number;
  elements: number[];
  holds: TypeId | null;
  from: string | null;
  inEntry: boolean;
}

export interface MemoryPart {
  text: string | null;
  slot: MemorySlot | null;
}

export interface MemoryEntry {
  kind: "Type" | "Local" | "Frame";
  label: string;
  size: number;
  alignment: number;
  parts: MemoryPart[];
  text: string;
  written: string;
}

export interface Memory {
  entries: MemoryEntry[];
  types: Record<string, MemoryEntry>;
  note: string;
  diagnostics: Diagnostic[];
}

async function call(route: string, query: Record<string, string>, body: string | null): Promise<Response> {
  const url = `/api/${route}?${new URLSearchParams(query).toString()}`;
  const init: RequestInit = { method: body === null ? "GET" : "POST", headers: { [API_HEADER]: "1" } };
  if (body !== null) {
    init.body = body;
  }

  const response = await fetch(url, init);
  if (!response.ok) {
    throw new Error(`${route}: ${response.status} ${await response.text()}`);
  }

  return response;
}

export async function tree(): Promise<Tree> {
  const response = await call("tree", {}, null);
  return (await response.json()) as Tree;
}

export async function file(path: string): Promise<string> {
  const response = await call("file", { path }, null);
  return response.text();
}

export async function lex(path: string, text: string): Promise<Lexed> {
  const response = await call("lex", { path }, text);
  return (await response.json()) as Lexed;
}

/** What the last compile reported: the one `ckc ide` runs as it starts, or the last save's. */
export async function compiled(): Promise<Compiled> {
  const response = await call("compiled", {}, null);
  return (await response.json()) as Compiled;
}

export async function save(path: string, text: string): Promise<Compiled> {
  const response = await call("save", { path }, text);
  return (await response.json()) as Compiled;
}

export async function memory(path: string, line: number, column: number): Promise<Memory> {
  const response = await call("memory", { path, line: String(line), column: String(column) }, null);
  return (await response.json()) as Memory;
}
