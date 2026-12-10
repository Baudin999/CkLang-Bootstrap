import { compiled, file, memory, save, tree, type Diagnostic, type Lexed, type Compiled } from "./api.js";
import { Highlighter } from "./highlight.js";
import { MemoryBar } from "./memory.js";
import { Problems } from "./problems.js";
import { FileTree } from "./tree.js";

// The page: the project's files on the left, the editor in the middle with the last save's diagnostics under it, and
// the memory of what the cursor stands in on the right. An edit runs the lexer alone; a save, Ctrl-S, writes the file
// and runs the full compile.

/** How long the cursor rests before the side bar asks for the memory where it stands. */
const MEMORY_DELAY_MS = 120;

/** The files the compiler reads, whose places the side bar asks about. */
const SOURCE = /\.ckh?$/;

function byId(id: string): HTMLElement {
  const found = document.getElementById(id);
  if (found === null) {
    throw new Error(`the page has no #${id}`);
  }

  return found;
}

const status = byId("status");
const title = byId("file");
const editor = CodeMirror(byId("editor"), {
  value: "",
  lineNumbers: true,
  indentUnit: 2,
  readOnly: true,
  extraKeys: { "Ctrl-S": () => void saveOpen(), "Cmd-S": () => void saveOpen() },
});

let path: string | null = null;
let saved = editor.changeGeneration();
let resting: number | undefined;
let refusing = false;

const files = new FileTree(byId("tree"), name => void openFile(name));
const problems = new Problems(editor, byId("problems"), diagnostic => void openAt(diagnostic));
const memoryBar = new MemoryBar(byId("memory"));
const highlighter = new Highlighter(editor, () => path, lexed);

/** What the lexer said of the text as it stands: its refusal, while it refuses. */
function lexed(answer: Lexed): void {
  const refusal = answer.diagnostics[0];
  if (answer.refused && refusal !== undefined) {
    status.textContent = `The lexer refuses: ${refusal.code}: ${refusal.message}`;
    refusing = true;
    return;
  }

  if (refusing) {
    status.textContent = "";
    refusing = false;
  }
}

function showTitle(): void {
  if (path === null) {
    title.textContent = "";
    return;
  }

  const unsaved = editor.isClean(saved) ? "" : " (unsaved)";
  title.textContent = `${path}${unsaved}`;
}

function showCompile(answer: Compiled): void {
  problems.show(answer.diagnostics, path);
  status.textContent = answer.clean ? "Compiled clean" : "The compile refuses it";
}

async function openFile(name: string): Promise<void> {
  const text = await file(name);
  path = name;
  highlighter.reset();
  editor.setValue(text);
  editor.clearHistory();
  saved = editor.changeGeneration();
  editor.setOption("readOnly", false);
  files.select(name);
  problems.mark(name);
  showTitle();
  editor.focus();
}

async function openAt(diagnostic: Diagnostic): Promise<void> {
  if (diagnostic.file === null) {
    return;
  }

  if (diagnostic.file !== path) {
    await openFile(diagnostic.file);
  }

  editor.setCursor({ line: diagnostic.line - 1, ch: diagnostic.column - 1 });
  editor.focus();
}

async function saveOpen(): Promise<void> {
  if (path === null) {
    return;
  }

  status.textContent = "Compiling...";
  const generation = editor.changeGeneration();
  const answer = await save(path, editor.getValue());
  saved = generation;
  showCompile(answer);
  showTitle();
  await showMemory();
}

async function showMemory(): Promise<void> {
  if (path === null || !SOURCE.test(path)) {
    return;
  }

  const cursor = editor.getCursor();
  const answer = await memory(path, cursor.line + 1, cursor.ch + 1);
  memoryBar.show(answer, !editor.isClean(saved));
}

editor.on("changes", () => {
  highlighter.edited();
  showTitle();
});

editor.on("cursorActivity", () => {
  window.clearTimeout(resting);
  resting = window.setTimeout(() => void showMemory(), MEMORY_DELAY_MS);
});

const project = await tree();
document.title = `ckc ide ${project.name}`;
files.show(project.name, project.files);
showCompile(await compiled());
const first = project.files.find(name => name.endsWith("Main.ck")) ?? project.files[0];
if (first !== undefined) {
  await openFile(first);
}
