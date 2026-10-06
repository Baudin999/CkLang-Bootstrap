// ml_tictactoe — the INTERACTIVE tic-tac-toe TUI: play against the SELF-PLAY-LEARNED
// end-boss (the tabular negamax Q-learning agent), 100% CkLang over the tiny floor
// (the ml-challenges capstone).
//
// THE APP. `fn main` TRAINS the Q-table at startup — 5 exploring-starts self-play
// sweeps (`Ttt::train_sweep` ×5, ~1 s) that converge to PERFECT play — then loops:
// render the 3×3 grid, read a digit 1-9 from stdin (fd 0), place the human's X,
// generate + render the next state, then let the AI (O) respond with the LEARNED
// policy: `Ttt::greedy_move(q, board, code)` — argmax over LEGAL cells of the Q-row.
// Win/draw is detected by the same `has_line`/full-board check; the result is
// announced and the game exits.
//
// PERFECT PLAY. The Q-table stores the value to the SIDE-TO-MOVE at each state and
// covers ALL reachable states (both X-to-move and O-to-move), so on the AI's turn
// `greedy_move` returns the AI's optimal move directly — NO mark-swap, regardless of
// whether the AI is X or O (the negamax convention). The agent learns 100% from its
// own terminal self-play outcomes — NO oracle, NO retrograde JUDGE at play time. It
// never loses: a human draws at best, and any blunder is punished with a loss.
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
// The board is a decoded 9-cell region (0 empty, 1 X, 2 O) mutated in place; the
// AI's turn re-encodes it to the base-3 state key (`Ttt::encode`) to index the
// Q-table. Integer-native throughout: NO `/`, NO `%`, NO float, NO new intrinsic, NO
// floor change. The learning kernels are COPIED into `Ttt.ck` (a corpus app compiles
// only its own dir — copy, never cross-reference).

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
// re-encode the board to its base-3 state key, pick the LEARNED greedy move (the
// side-to-move Q-row → the AI's optimal cell, no mark-swap), announce + place O,
// render the next state.
fn ai_phase(board: Region, lines: Region, pow3: Region, q: Region, outbuf: Region, cp: Region) -> Int {
  let aim = Ttt::to_move(board);
  let code = Ttt::encode(board, pow3);
  let am = Ttt::greedy_move(q, board, code);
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
  let region = Alloc::os_acquire(1500000::usize);
  // ── Constant tables + self-play training scratch. ──
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let tcells = Alloc::slice(region, 264::usize, 72::usize);    // train root-decode scratch
  let gcells = Alloc::slice(region, 336::usize, 72::usize);    // self-play game-board scratch
  let ncells = Alloc::slice(region, 408::usize, 72::usize);    // negamax decode scratch
  let traj   = Alloc::slice(region, 480::usize, 288::usize);   // 9 plies × 4 lanes
  // ── Gameplay regions. ──
  let board   = Alloc::slice(region, 768::usize, 72::usize);
  let cellpos = Alloc::slice(region, 840::usize, 72::usize);
  let outbuf  = Alloc::slice(region, 912::usize, 128::usize);
  let inbuf   = Alloc::slice(region, 1040::usize, 256::usize);
  let ictl    = Alloc::slice(region, 1296::usize, 16::usize);
  // ── The learned Q-table (19683 states × 9 cells = 177147 Int lanes). ──
  let q       = Alloc::slice(region, 1312::usize, 1417176::usize);

  // ── Build the tables + learn the Q-table by self-play (5 exploring-starts sweeps
  //    ⇒ perfect play). The Q region comes zeroed from `os_acquire`. ──
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  say("learning tic-tac-toe by self-play...\n"::String);
  let mut sw: Int = 0;
  while<5> sw < 5 {
    Ttt::train_sweep(q, pow3, lines, tcells, gcells, ncells, traj);
    sw with mut sw + 1;
  }
  say("ready. you are X; the AI is O.\n"::String);
  say("it plays PERFECTLY - you draw at best.\n"::String);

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
      true  -> ai_phase(board, lines, pow3, q, outbuf, cellpos)
      false -> over
    };
    over with mut o2;
  }
  announce(over);
  Alloc::os_release(region);
  0
}
