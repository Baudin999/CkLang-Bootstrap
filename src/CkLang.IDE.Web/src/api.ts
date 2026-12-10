// The IDE's server, as the page calls it. Every answer is the compiler's; the page computes no size, offset or class.

/** The header the server asks of every API request, which a page of another site cannot send. */
const API_HEADER = "X-Ckc-Ide";

export interface Tree {
  name: string;
  files: string[];
}

export type DiagnosticKind = "Program" | "Compiler" | "Warning";

/** A place in a source file: `file` is its path in the project, or null outside it, and `shown` names it either way. */
export interface Place {
  file: string | null;
  shown: string;
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
}

/** A fact a diagnostic rests on, where the source states it, or `at` null for one no place states. */
export interface Reason {
  at: Place | null;
  words: string;
}

/** A diagnostic of the compile's one sink, terse in `message`, verbose in `help`, with the reasons it rests on. */
export interface Diagnostic {
  at: Place | null;
  kind: DiagnosticKind;
  code: string;
  message: string;
  help: string;
  reasons: Reason[];
}

/** One section of the book's appendix that shows a program a code refuses. */
export interface Section {
  title: string;
  markdown: string;
}

/** What the book's appendix of diagnostics says of a code. */
export interface Explanation {
  code: string;
  meaning: string;
  sections: Section[];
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

/**
 * A function of a call stack: the bytes a call to it takes on the stack, how many of its frames the chain holds at once,
 * the bytes those frames take together, and how a line of the stack names it, as `fn down 80 x 3`.
 */
export interface MemoryFunction {
  label: string;
  stackBytes: number;
  frames: number;
  bytes: number;
  text: string;
}

/** A function's call stack: the deepest chain of calls down from a call of it, its own frame first, and its bytes. */
export interface MemoryChain {
  functions: MemoryFunction[];
  bytes: number;
}

export interface MemoryEntry {
  kind: "Type" | "Local" | "Frame";
  label: string;
  size: number;
  alignment: number;
  parts: MemoryPart[];
  text: string;
  written: string;
  /** A frame's call stack; null for every other entry, and for a lambda that reenters a recursion. */
  calls: MemoryChain | null;
}

export interface Memory {
  entries: MemoryEntry[];
  types: Record<string, MemoryEntry>;
  note: string;
  diagnostics: Diagnostic[];
}

/** The assembly of the function a place names, as `ckc assembly` prints it, or `note`, why there is none. */
export interface Assembly {
  label: string;
  text: string;
  note: string;
  diagnostics: Diagnostic[];
}

/** The status the server answers a request with when it holds nothing of what the request names. */
const NOT_FOUND = 404;

/** A request the server answered with a failure: its status and what it said. */
export class ApiError extends Error {
  constructor(
    route: string,
    readonly status: number,
    said: string,
  ) {
    super(`${route}: ${status} ${said}`);
  }
}

async function call(route: string, query: Record<string, string>, body: string | null): Promise<Response> {
  const url = `/api/${route}?${new URLSearchParams(query).toString()}`;
  const init: RequestInit = { method: body === null ? "GET" : "POST", headers: { [API_HEADER]: "1" } };
  if (body !== null) {
    init.body = body;
  }

  const response = await fetch(url, init);
  if (!response.ok) {
    throw new ApiError(route, response.status, await response.text());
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

/** What the book says of `code`, or null when its appendix says nothing of it. */
export async function explain(code: string): Promise<Explanation | null> {
  try {
    const response = await call("explain", { code }, null);
    return (await response.json()) as Explanation;
  } catch (failed) {
    if (failed instanceof ApiError && failed.status === NOT_FOUND) {
      return null;
    }

    throw failed;
  }
}

export async function memory(path: string, line: number, column: number): Promise<Memory> {
  const response = await call("memory", { path, line: String(line), column: String(column) }, null);
  return (await response.json()) as Memory;
}

export async function assembly(path: string, line: number, column: number): Promise<Assembly> {
  const response = await call("assembly", { path, line: String(line), column: String(column) }, null);
  return (await response.json()) as Assembly;
}
