import { assembly, compiled, file, memory, save, tree, type Diagnostic, type Lexed, type Compiled, type Place } from "./api.js";
import { AssemblyBar } from "./assembly.js";
import { Highlighter } from "./highlight.js";
import { Inline } from "./inline.js";
import { MemoryBar } from "./memory.js";
import { Problems } from "./problems.js";
import { SavedText } from "./saved.js";
import { FileTree } from "./tree.js";

// The page: the project's files on the left, the editor in the middle with the last save's diagnostics inline in it and
// listed under it, and on the right the memory of what the cursor names, a record's layout or a function's call stack,
// and, when asked, the function's assembly. An edit runs the lexer alone; a save, Ctrl-S, writes the file and runs the
// full compile. The side bar asks the last save's compile about the cursor's place in the text that save saw.

/** How long the cursor rests before the side bar asks for the memory where it stands. */
const MEMORY_DELAY_MS = 120;

/** How far from the editor's edge a place it opens stands, at least. */
const SCROLL_MARGIN_PX = 80;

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
let diagnostics: Diagnostic[] = [];

const files = new FileTree(byId("tree"), name => void openFile(name));
const problems = new Problems(byId("problems"), diagnostic => void openAt(diagnostic));
const inline = new Inline(editor, place => void openPlace(place));
const memoryBar = new MemoryBar(byId("memory"));
const assemblyBar = new AssemblyBar(byId("assembly"), () => void showAssembly());
const savedText = new SavedText();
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
  diagnostics = answer.diagnostics;
  problems.show(diagnostics);
  inline.show(diagnostics, path);
  showStale();
  status.textContent = answer.clean ? "Compiled clean" : "The compile refuses it";
}

/** Whether the text has changed since the save whose diagnostics the page shows, which the marks and the list say. */
function showStale(): void {
  const changed = !editor.isClean(saved);
  inline.stale(changed);
  problems.stale(changed);
}

async function openFile(name: string): Promise<void> {
  const text = await file(name);
  path = name;
  highlighter.reset();
  editor.setValue(text);
  editor.clearHistory();
  saved = editor.changeGeneration();
  savedText.reset();
  editor.setOption("readOnly", false);
  files.select(name);
  inline.show(diagnostics, name);
  showStale();
  showTitle();
  editor.focus();
}

/** Opens the place of `diagnostic`, where its mark stands now, and shows its reasoning. */
async function openAt(diagnostic: Diagnostic): Promise<void> {
  const at = diagnostic.at;
  if (at === null) {
    return;
  }

  await openPlace(at);
  const moved = inline.where(diagnostic);
  if (moved !== null) {
    go(moved);
  }

  inline.activate(diagnostic);
}

/** Opens the file of `place`, a file of the project, and puts the cursor where it starts. */
async function openPlace(place: Place): Promise<void> {
  if (place.file === null) {
    return;
  }

  if (place.file !== path) {
    await openFile(place.file);
  }

  go({ line: place.line - 1, ch: place.column - 1 });
}

function go(position: CodeMirrorPosition): void {
  editor.setCursor(position);
  editor.scrollIntoView(position, SCROLL_MARGIN_PX);
  editor.focus();
}

async function saveOpen(): Promise<void> {
  if (path === null) {
    return;
  }

  status.textContent = "Compiling...";
  const generation = editor.changeGeneration();
  const mark = savedText.mark();
  const answer = await save(path, editor.getValue());
  saved = generation;
  savedText.saved(mark);
  showCompile(answer);
  showTitle();
  await showSide();
}

/**
 * The file the side bar asks about, and the cursor's place in it as the last save saw it, or null where it stands in
 * text that save never saw.
 */
interface Asked {
  path: string;
  place: CodeMirrorPosition | null;
}

/** What the side bar asks about where the cursor stands; null when the open file is none the compiler reads. */
function asked(): Asked | null {
  if (path === null || !SOURCE.test(path)) {
    return null;
  }

  return { path, place: savedText.place(editor.getCursor()) };
}

async function showSide(): Promise<void> {
  await showMemory();
  await showAssembly();
}

async function showMemory(): Promise<void> {
  const at = asked();
  if (at === null) {
    return;
  }

  if (at.place === null) {
    memoryBar.unseen();
    return;
  }

  const answer = await memory(at.path, at.place.line + 1, at.place.ch + 1);
  memoryBar.show(answer, !editor.isClean(saved));
}

async function showAssembly(): Promise<void> {
  if (!assemblyBar.showing) {
    return;
  }

  const at = asked();
  if (at === null) {
    return;
  }

  if (at.place === null) {
    assemblyBar.unseen();
    return;
  }

  const answer = await assembly(at.path, at.place.line + 1, at.place.ch + 1);
  assemblyBar.show(answer, !editor.isClean(saved));
}

editor.on("changes", (_editor, changes) => {
  savedText.changed(changes);
  highlighter.edited();
  showTitle();
  showStale();
});

editor.on("cursorActivity", () => {
  inline.cursorAt(editor.getCursor());
  window.clearTimeout(resting);
  resting = window.setTimeout(() => void showSide(), MEMORY_DELAY_MS);
});

const project = await tree();
document.title = `ckc ide ${project.name}`;
files.show(project.name, project.files);
showCompile(await compiled());
const first = project.files.find(name => name.endsWith("Main.ck")) ?? project.files[0];
if (first !== undefined) {
  await openFile(first);
}
