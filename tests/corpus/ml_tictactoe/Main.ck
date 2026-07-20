// ml_tictactoe — the INTERACTIVE tic-tac-toe TUI: play against the trained
// tensor_ttt model, 100% CkLang over the tiny floor (the ml-challenges capstone).
//
// THE APP. `fn main` trains the head at startup (retrain, not embed — the same
// data + online order as tensor_ttt ⇒ the identical converged weights, whash
// 12898097497737624469, policy 2010/2010), then loops: render the 3×3 grid, read a
// digit 1-9 from stdin (fd 0), place the human's X, generate + render the next
// state, then let the AI (O) respond with the TRAINED policy — frozen conjunction
// features → trained margin head → argmax over LEGAL cells. Win/draw is detected by
// the same line-check as tensor_ttt; the result is announced and the game exits.
//
// IO. Output is `Floor::write_bytes(1, …)` (fd 1 = stdout); input is
// `Floor::read_bytes(0, …)` (fd 0 = stdin), attached by `ckc run --interactive`
// (owner decision 2026-07-20 — a DRIVER change; no Rust runs in this binary). Input
// is LINE-BUFFERED: a digit then Enter. Raw single-keypress would need termios the
// floor deliberately lacks — that is the honest scope. The reader keeps a buffered
// chunk with a cursor, so it consumes exactly ONE digit per move whether stdin is a
// TTY (one line per read) or a PIPE (the whole scripted game in one read) — that is
// what makes the app gate-able by a scripted golden test with no TTY.
//
// HONEST AI SCOPE. The net is trained/claimed only on the 2010 TACTICAL states
// (X has an immediate win, or must block an O threat). In a NON-tactical (quiet)
// position no conjunction detector fires, every score ties at 0, and argmax
// deterministically plays the LOWEST-index legal cell — so the AI is tactically
// sharp (takes wins, blocks threats) but plays openings weakly. That is faithfully
// "playing the trained model", NOT a perfect-play search (which would be a
// different artifact — the retrograde `sweep` here only manufactures the training
// LABELS, it is never consulted at play time).
//
// The board is a decoded 9-cell region (0 empty, 1 X, 2 O) mutated in place; only
// the startup training uses the base-3 sweep + example table. Integer-native
// throughout: NO `/`, NO `%`, NO float, NO new intrinsic, NO floor change. The
// classifiers/training kernels are COPIED into `Ttt.ck` (a corpus app compiles only
// its own dir — copy, never cross-reference).

mod Main

// ── Static-string + single-char output over fd 1 ───────────────────────────────
fn say(s: String) -> Unit =
  Floor::write_bytes(1::i64, Bytes::of_str(s), Bytes::str_len(s)::i64)

// Say `s` only when `cond == 1` (else a 0-byte no-op write). The gate is an
// Int-returning `match` on the length — a String-typed `match` arm does not lower
// under the bootstrap codegen, so the selection rides on the byte count.
fn say_when(s: String, cond: Int) -> Unit =
  Floor::write_bytes(1::i64, Bytes::of_str(s), match cond == 1 { true -> Bytes::str_len(s)  false -> 0 }::i64)

// "AI (O) plays cell N\n" — the one-digit cell (1-9) written through `scratch`.
fn say_move(scratch: Region, cell: Int) -> Unit {
  say("AI (O) plays cell "::String);
  Alloc::write::<u8>(scratch, 0::usize, (49 + cell)::u8);
  Alloc::write::<u8>(scratch, 1::usize, 10::u8);
  Floor::write_bytes(1::i64, scratch, 2::i64)
}

// ── Marks + the render template ────────────────────────────────────────────────
fn mark_char(v: Int) -> u8 {
  match v == 1 {
    true  -> 88::u8                                   // 'X'
    false -> match v == 2 { true -> 79::u8  false -> 32::u8 }  // 'O' else space
  }
}

fn swap_mark(v: Int) -> Int {
  match v == 1 {
    true  -> 2
    false -> match v == 2 { true -> 1  false -> 0 }
  }
}

// The 60-byte board template: 5 rows × 12 cols. Rows 1,3 are the `-----------`
// separators; rows 0,2,4 are ` . | . | . ` cell rows (`|` at col 3/7, `\n` at 11,
// spaces elsewhere — the mark slots at col 1/5/9 default to space = empty).
fn template_byte(sep: Int, c: Int) -> u8 {
  match sep == 1 {
    true  -> match c == 11 { true -> 10::u8  false -> 45::u8 }   // '\n' else '-'
    false -> match c == 11 {
      true  -> 10::u8                                            // '\n'
      false -> match c == 3 {
        true  -> 124::u8                                         // '|'
        false -> match c == 7 { true -> 124::u8  false -> 32::u8 }  // '|' else space
      }
    }
  }
}

fn fill_template(buf: Region) -> Unit {
  let mut r: Int = 0;
  while<5> r < 5 {
    let base = r * 12;
    let sep = match r == 1 { true -> 1  false -> match r == 3 { true -> 1  false -> 0 } };
    let mut c: Int = 0;
    while<12> c < 12 {
      Alloc::write::<u8>(buf, (base + c)::usize, template_byte(sep, c));
      c with mut c + 1;
    }
    r with mut r + 1;
  }
}

// The byte offset of each cell's mark slot in the 60-byte template (row·12 + col).
fn fill_cellpos(cp: Region) -> Unit {
  Ttt::iput(cp, 0, 1);   Ttt::iput(cp, 1, 5);   Ttt::iput(cp, 2, 9);
  Ttt::iput(cp, 3, 25);  Ttt::iput(cp, 4, 29);  Ttt::iput(cp, 5, 33);
  Ttt::iput(cp, 6, 49);  Ttt::iput(cp, 7, 53);  Ttt::iput(cp, 8, 57)
}

// Render the board into `buf` (returns the 60-byte length): the template with each
// cell's mark stamped at its slot.
fn render_board_into(board: Region, buf: Region, cp: Region) -> Int {
  fill_template(buf);
  let mut i: Int = 0;
  while<9> i < 9 {
    Alloc::write::<u8>(buf, Ttt::iget(cp, i)::usize, mark_char(Ttt::iget(board, i)));
    i with mut i + 1;
  }
  60
}

// Render the 1-9 key legend into `buf` (same template, digits in the slots).
fn render_legend_into(buf: Region, cp: Region) -> Int {
  fill_template(buf);
  let mut i: Int = 0;
  while<9> i < 9 {
    Alloc::write::<u8>(buf, Ttt::iget(cp, i)::usize, (49 + i)::u8);
    i with mut i + 1;
  }
  60
}

// ── Buffered stdin → one legal move ────────────────────────────────────────────
// Return a 0-8 empty-cell index for the next digit 1-9 read from fd 0, or −1 at
// EOF. `ictl[0]` = bytes in the chunk, `ictl[1]` = cursor; a fresh chunk is read
// only when the cursor exhausts the last one, so one digit is consumed per move
// (TTY line OR piped game alike). Non-digits and occupied/out-of-range digits are
// skipped (the human simply re-enters). The `while<512>` bound covers many refills.
fn next_move_cell(board: Region, ictl: Region, inbuf: Region) -> Int {
  let mut result: Int = 0 - 2;                      // −2 = still scanning
  while<512> result == (0 - 2) {
    let fill = Ttt::iget(ictl, 0);
    let pos  = Ttt::iget(ictl, 1);
    let atend = match pos >= fill { true -> 1  false -> 0 };
    let n = match atend == 1 { true -> Floor::read_bytes(0::i64, inbuf, 256)::Int  false -> fill };
    let fill2 = match atend == 1 { true -> n  false -> fill };
    let pos2  = match atend == 1 { true -> 0  false -> pos };
    let eof   = match atend == 1 { true -> match n == 0 { true -> 1  false -> 0 }  false -> 0 };
    let safe_pos = match pos2 < fill2 { true -> pos2  false -> 0 };
    let byte = Alloc::read::<u8>(inbuf, safe_pos::usize)::Int;
    let isdigit = match byte >= 49 { true -> match byte <= 57 { true -> 1  false -> 0 }  false -> 0 };
    let cell = byte - 49;                            // '1' → 0 … '9' → 8
    let empty = match isdigit == 1 { true -> match Ttt::iget(board, cell) == 0 { true -> 1  false -> 0 }  false -> 0 };
    Ttt::iput(ictl, 0, fill2);
    Ttt::iput(ictl, 1, match eof == 1 { true -> pos2  false -> pos2 + 1 });
    result with mut match eof == 1 {
      true  -> 0 - 1
      false -> match empty == 1 { true -> cell  false -> 0 - 2 }
    };
  }
  result
}

// ── The trained-model move ─────────────────────────────────────────────────────
// The AI's cell for the side `aimark` to move: orient the board so the net always
// sees X-to-move (swap 1↔2 when the AI is O), run the FROZEN features → TRAINED
// head, then argmax over LEGAL (empty) cells — first-max-wins, ties → lowest index
// (the exact `policy_correct` rule; the move index is swap-invariant).
fn ai_move(board: Region, orient: Region, units: Region, wh: Region, hv: Region, gz: Region, aimark: Int) -> Int {
  let mut i: Int = 0;
  while<9> i < 9 {
    let v = Ttt::iget(board, i);
    Ttt::iput(orient, i, match aimark == 2 { true -> swap_mark(v)  false -> v });
    i with mut i + 1;
  }
  Ttt::hidden_into(orient, units, hv, 0);
  let mut c: Int = 0;
  while<9> c < 9 {
    let mut s: Int = 0;
    let mut k: Int = 0;
    while<48> k < 48 {
      s with mut s + Ttt::iget(wh, c * 48 + k) * Ttt::iget(hv, k);
      k with mut k + 1;
    }
    Ttt::iput(gz, c, s);
    c with mut c + 1;
  }
  let mut best: Int = 0;
  let mut picked: Int = 0;
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match Ttt::iget(board, j) == 0 { true -> 1  false -> 0 };
    let gtr = match Ttt::iget(gz, j) > Ttt::iget(gz, best) { true -> 1  false -> 0 };
    let take = empty * (match picked == 0 { true -> 1  false -> gtr });
    best   with mut match take == 1 { true -> j  false -> best };
    picked with mut match empty == 1 { true -> 1  false -> picked };
    j with mut j + 1;
  }
  best
}

// 0 = play on, 1 = X (human) lined, 2 = O (AI) lined, 3 = draw (full board).
fn terminal_after(board: Region, lines: Region) -> Int {
  let x = Ttt::has_line(board, lines, 1);
  let o = Ttt::has_line(board, lines, 2);
  let full = match Ttt::count_of(board, 0) == 0 { true -> 1  false -> 0 };
  match x == 1 {
    true  -> 1
    false -> match o == 1 { true -> 2  false -> match full == 1 { true -> 3  false -> 0 } }
  }
}

// The human ply: prompt, read one legal digit, place X, render the next state.
// Returns the new game state (0 play on / 1 X win / 3 draw / 4 quit at EOF). On a
// quit the mark write is a no-op (writes the cell back) and nothing is rendered.
fn human_phase(board: Region, lines: Region, ictl: Region, inbuf: Region, outbuf: Region, cp: Region) -> Int {
  say("your move (1-9): "::String);
  say("\n"::String);
  let hm = next_move_cell(board, ictl, inbuf);
  let quit = match hm < 0 { true -> 1  false -> 0 };
  let cell = match quit == 1 { true -> 0  false -> hm };
  let mark = match quit == 1 { true -> Ttt::iget(board, cell)  false -> 1 };
  Ttt::iput(board, cell, mark);
  let len = render_board_into(board, outbuf, cp);
  Floor::write_bytes(1::i64, outbuf, match quit == 1 { true -> 0  false -> len }::i64);
  match quit == 1 { true -> 4  false -> terminal_after(board, lines) }
}

// The AI ply (only reached when the board is non-terminal, so a legal cell exists):
// compute the trained move, announce + place O, render the next state.
fn ai_phase(board: Region, orient: Region, lines: Region, units: Region, wh: Region, hv: Region, gz: Region, outbuf: Region, cp: Region) -> Int {
  let aim = Ttt::to_move(board);
  let am = ai_move(board, orient, units, wh, hv, gz, aim);
  say_move(outbuf, am);
  Ttt::iput(board, am, aim);
  let len = render_board_into(board, outbuf, cp);
  Floor::write_bytes(1::i64, outbuf, len::i64);
  terminal_after(board, lines)
}

fn announce(over: Int) -> Unit {
  say_when("X (you) win!\n"::String, match over == 1 { true -> 1  false -> 0 });
  say_when("O (AI) wins.\n"::String, match over == 2 { true -> 1  false -> 0 });
  say_when("Draw.\n"::String,        match over == 3 { true -> 1  false -> 0 });
  say_when("Bye.\n"::String,         match over == 4 { true -> 1  false -> 0 })
}

fn main() -> Int {
  let region = Alloc::os_acquire(1600000::usize);
  // ── Training scratch (the startup retrain — same layout as tensor_ttt). ──
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let units  = Alloc::slice(region, 264::usize, 1536::usize);
  let tcells = Alloc::slice(region, 1800::usize, 72::usize);
  let outc   = Alloc::slice(region, 1872::usize, 157464::usize);
  let dist   = Alloc::slice(region, 159336::usize, 157464::usize);
  let best   = Alloc::slice(region, 316800::usize, 157464::usize);
  let ex     = Alloc::slice(region, 474264::usize, 949192::usize);
  let z      = Alloc::slice(region, 1423456::usize, 72::usize);
  let dz     = Alloc::slice(region, 1423528::usize, 72::usize);
  let wh     = Alloc::slice(region, 1423600::usize, 3456::usize);
  // ── Gameplay regions (survive alongside the trained `wh`). ──
  let board  = Alloc::slice(region, 1427056::usize, 72::usize);
  let orient = Alloc::slice(region, 1427128::usize, 72::usize);
  let hv     = Alloc::slice(region, 1427200::usize, 384::usize);
  let gz     = Alloc::slice(region, 1427584::usize, 72::usize);
  let cellpos = Alloc::slice(region, 1427656::usize, 72::usize);
  let outbuf = Alloc::slice(region, 1427728::usize, 128::usize);
  let inbuf  = Alloc::slice(region, 1427856::usize, 256::usize);
  let ictl   = Alloc::slice(region, 1428112::usize, 16::usize);

  // ── Build the tables + retrain the head to convergence. ──
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::fill_units(lines, units);
  say("ml_tictactoe — training the tensor_ttt model...\n"::String);
  Ttt::sweep(pow3, lines, tcells, outc, dist, best);
  let nex = Ttt::build_examples(pow3, lines, units, tcells, best, ex);
  Ttt::train_head(ex, nex, wh, z, dz);
  say("ready. you are X; the AI is O and plays the trained policy.\n"::String);

  fill_cellpos(cellpos);
  say("cells are numbered:\n"::String);
  Floor::write_bytes(1::i64, outbuf, render_legend_into(outbuf, cellpos)::i64);
  say("board:\n"::String);
  Floor::write_bytes(1::i64, outbuf, render_board_into(board, outbuf, cellpos)::i64);

  // ── The game loop: each turn is a human ply then (if the game is live) an AI
  //    ply. A full game is ≤ 9 plies, so ≤ 5 iterations — `while<9>` is ample. ──
  let mut over: Int = 0;
  while<9> over == 0 {
    let o1 = human_phase(board, lines, ictl, inbuf, outbuf, cellpos);
    over with mut o1;
    let o2 = match over == 0 {
      true  -> ai_phase(board, orient, lines, units, wh, hv, gz, outbuf, cellpos)
      false -> over
    };
    over with mut o2;
  }
  announce(over);
  Alloc::os_release(region);
  0
}
