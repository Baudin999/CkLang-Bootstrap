# Writing an application

This chapter builds one application from an empty folder: a bank's ledger. It holds accounts, moves cents between
them, refuses a transfer it cannot make and says why, writes a journal line for every transfer, and in its last step
runs as two actors, a clerk who hands in the day's transfers and a teller who posts them. Each step is a project of its
own that builds and runs, so you can type along and watch the program grow.

A ledger is the kind of program CkLang is for. Its sizes are known: a bank decides how many accounts a ledger holds.
Its errors are part of the domain, not accidents: an overdrawn account is an answer, not a crash. And every cent must
be accounted for, so the books must balance at the end of the day.

## Step 1: an empty project

A project is a folder with a `project.ck` that names it and a `Main.ck` that holds `main`:

```text
start/
  project.ck
  Main.ck
```

```ck 16-writing-an-application/start/project.ck
mod Project

const name: String = "start";
const deps: List<String> = [];
```

```ck 16-writing-an-application/start/Main.ck
mod Main

// The ledger holds no account yet, so it holds no cent.
// returns: 0
fn main() -> Int = 0
```

```sh
ckc run start
```

The run exits with 0. From here on, run `ckc check` after every change, the way you would run a type checker.

## Step 2: accounts in a module of their own

The ledger gets a module, `Ledger`, in two files. The header, `Ledger.ckh`, is its public surface: what other modules
may use. The `.ck` file holds the bodies.

```text
accounts/
  project.ck
  Main.ck
  Ledger.ckh
  Ledger.ck
```

```ck 16-writing-an-application/accounts/Ledger.ckh
mod Ledger

// A ledger holds at most eight accounts.
const holders: Int = 8;

// An account: its number and the cents it holds.
record Account { id: Int, balance: Int }

// The accounts of a ledger, up to holders of them.
type Accounts = List<Account, size: holders>

// The error of a number no account of the ledger has.
record UnknownAccount { id: Int }

// The cents the account with this number holds.
fn balance(accounts: Accounts, id: Int) -> Int or UnknownAccount
```

Every size is a number the compiler knows. `holders` is a constant, so `Accounts` is a list of exactly eight slots,
each filled or empty, and an `Accounts` value has one size wherever it lives.

Money is counted in cents, in an `Int`. Counting whole cents keeps every sum exact.

A lookup can fail: the number may belong to no account. That is no crash and no null. It is a functional error, a value
the function answers in a union: `Int or UnknownAccount` is either the balance or the error, and the caller matches
over it. The error is an ordinary record, so it carries what the caller needs to know, here the number that was not
found.

The body walks the accounts. It starts from the error and replaces it when it finds the account:

```ck 16-writing-an-application/accounts/Ledger.ck
mod Ledger

fn balance(accounts: Accounts, id: Int) -> Int or UnknownAccount {
    let mut found: Int or UnknownAccount = UnknownAccount { id: id };
    for account in accounts {
        if account.id == id {
            mut found with account.balance;
        }
    }
    found
}

// Account 2 holds 300 cents.
test fn balance_reads_the_account_of_its_number() -> Unit {
    let accounts: Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 300 }];
    match balance(accounts, 2) {
    | cents: Int => Assert::that(cents == 300)
    | UnknownAccount => Assert::that(false)
    }
}

// No account has the number 9.
test fn balance_of_a_number_no_account_has_is_an_error() -> Unit {
    let accounts: Accounts = [Account { id: 1, balance: 500 }];
    Assert::that(balance(accounts, 9) is UnknownAccount)
}
```

A `for` walks the filled slots of a list and skips the empty ones. `let mut` declares a local that may change, and
`mut found with ...` writes it. The two `test fn`s sit beside the code they test. A match arm names a side of the union
by its type: `cents: Int` binds the Int, and `UnknownAccount` takes the error. `is` tests a side without binding it.

`Main` opens three accounts and reads one. It reaches the module's type as `Ledger::Accounts` and its function as
`Ledger::balance`:

```ck 16-writing-an-application/accounts/Main.ck
mod Main

// Three accounts open with 500, 300 and 0 cents.
const opening: Ledger::Accounts = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

// Account 2 holds 300 cents.
// returns: 300
fn main() -> Int {
    match Ledger::balance(opening, 2) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
```

The list literal fills three of the eight slots. `main` answers 300, and the run exits with its low 8 bits, 44. The
tests run with `ckc test`:

```output 16-writing-an-application/accounts test
ok    accounts::balance_reads_the_account_of_its_number
ok    accounts::balance_of_a_number_no_account_has_is_an_error
tests: 2 passed, 0 failed
```

### When to write the module's name

`Main` writes `Ledger::balance` and `Ledger::Accounts` with the module's name, but `Account { ... }` and
`UnknownAccount` without it. The compiler applies two rules.

A function or a constant belongs to its module, and another module reaches it through the module's path:
`Ledger::balance`, `Ledger::holders`. A module in a folder has the folder in its path, as the shop of
[Examples](17-examples.md) shows. Written bare, the name is bound to nothing:

```ck 16-writing-an-application/bare_function/Main.ck
mod Main

// `balance` is a function of Ledger, and Main calls it without its module's path.
// refuses: E0852: 7, 11
fn main() -> Int {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }];
    match balance(accounts, 1) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
```

```output 16-writing-an-application/bare_function check
bare_function/Main.ck:7:11: error[E0852]: `balance` is not bound here
```

A type is one name for the whole program. A record, a `data` type, a `type` or a `newtype` that a header declares may
be written bare in any module, or through its module's path: `Ledger::Accounts` and `Accounts` name the same type. So
no two modules declare a type of the same name:

```ck 16-writing-an-application/one_name/Main.ck
mod Main

// Ledger's header declares the type `Account`, and Main declares a second type of that name.
// refuses: E0312: 5, 8
record Account { owner: Int }

fn main() -> Int = 0
```

```output 16-writing-an-application/one_name check
one_name/Main.ck:5:8: error[E0312]: `Account` would shadow the name it already means, declared at Ledger.ckh:7:8
```

A variant of a `data` type is written through its type, as `Mode::Heating`, or bare in a match arm and after `is`,
where the type is already known. The thermostat and the calculator of [Examples](17-examples.md) write each form.

## Step 3: transfers, and the errors they meet

A transfer moves cents from one account to another. It meets two errors: an account it names does not exist, or the
paying account holds less than the amount. The header grows by a record for the order, a record for the new error and
two functions:

```ck 16-writing-an-application/transfers/Ledger.ckh#transfer
// An order to move cents from one account to another.
record Transfer { from: Int, to: Int, amount: Int }

// The error of a paying account that holds less than the amount: it is short by that many cents.
record Overdrawn { short: Int }
```

```ck 16-writing-an-application/transfers/Ledger.ckh#signatures
// The accounts once the transfer moved its cents, or why it moved none.
fn transfer(accounts: Accounts, order: Transfer) -> Accounts or Overdrawn or UnknownAccount

// The cents every account holds, added up.
fn total(accounts: Accounts) -> Int
```

A union may have more than two sides. `transfer` answers the new accounts or one of the two errors, and its caller must
handle all three. Nothing changes in place: `transfer` takes the accounts and answers new ones, and a refused transfer
answers no accounts at all, so a caller cannot use half-moved books by mistake.

```ck 16-writing-an-application/transfers/Ledger.ck#transfer
// The accounts with the amount taken from the payer and given to the payee.
fn moved(accounts: Accounts, order: Transfer) -> Accounts {
    let mut after: Accounts = accounts;
    for (account, slot) in accounts {
        if account.id == order.from {
            mut after[slot].balance with account.balance - order.amount;
        } else if account.id == order.to {
            mut after[slot].balance with account.balance + order.amount;
        }
    }
    after
}

fn transfer(accounts: Accounts, order: Transfer) -> Accounts or Overdrawn or UnknownAccount {
    match balance(accounts, order.from) {
    | unknown: UnknownAccount => unknown
    | paying: Int => {
        if paying < order.amount {
            Overdrawn { short: order.amount - paying }
        } else {
            match balance(accounts, order.to) {
            | unknown: UnknownAccount => unknown
            | Int => moved(accounts, order)
            }
        }
    }
    }
}
```

`for (account, slot) in accounts` walks the filled slots with their slot numbers, and `mut after[slot].balance with
...` writes one field of one slot of the copy. `moved` is not in the header: it is `Ledger`'s own, and no other module
can call it. A module that tries is refused:

```ck 16-writing-an-application/private/Main.ck
mod Main

// Main calls `moved`, which Ledger.ck holds and Ledger.ckh does not declare: it is Ledger's own.
// refuses: E0313: 7, 43
fn main() -> Int {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 0 }];
    let after: Ledger::Accounts = Ledger::moved(accounts, Transfer { from: 1, to: 2, amount: 100 });
    Ledger::total(after)
}
```

```output 16-writing-an-application/private check
private/Main.ck:7:43: error[E0313]: `Ledger::moved` is not in the header of `Ledger`, so only `Ledger` reaches it
```

`total` adds up the balances:

```ck 16-writing-an-application/transfers/Ledger.ck#total
fn total(accounts: Accounts) -> Int {
    let mut sum: Int = 0;
    for account in accounts {
        mut sum with sum + account.balance;
    }
    sum
}
```

A transfer takes from one account what it gives to another, so it never changes the total. The tests say so, and say
what an overdraft answers:

```ck 16-writing-an-application/transfers/Ledger.ck#tests
const two: Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 300 }];

// 200 cents leave account 1 and reach account 2, and the two still hold 800.
test fn a_transfer_moves_its_amount() -> Unit {
    match transfer(two, Transfer { from: 1, to: 2, amount: 200 }) {
    | after: Accounts => {
        Assert::that(total(after) == 800);
        match balance(after, 1) {
        | cents: Int => Assert::that(cents == 300)
        | UnknownAccount => Assert::that(false)
        }
    }
    | Overdrawn => Assert::that(false)
    | UnknownAccount => Assert::that(false)
    }
}

// Account 2 holds 300 cents, so a transfer of 450 from it is 150 short.
test fn a_payer_without_the_amount_is_overdrawn() -> Unit {
    match transfer(two, Transfer { from: 2, to: 1, amount: 450 }) {
    | Accounts => Assert::that(false)
    | Overdrawn { short } => Assert::that(short == 150)
    | UnknownAccount => Assert::that(false)
    }
}
```

`Overdrawn { short }` takes the error side and binds its field.

`Main` runs the day's transfers. The list of orders takes its capacity from the header's constant, `Ledger::holders`: a
constant in a header is public, as a function there is. A refused transfer keeps the accounts as they were:

```ck 16-writing-an-application/transfers/Main.ck#main
// The day's transfers.
const orders: List<Ledger::Transfer, Ledger::holders> = [
    Transfer { from: 1, to: 3, amount: 200 },
    Transfer { from: 2, to: 3, amount: 400 },
    Transfer { from: 3, to: 9, amount: 50 },
    Transfer { from: 2, to: 1, amount: 100 }
];

// The first transfer moves 200 cents to account 3. The second is overdrawn, since account 2 holds 300, and the third
// names account 9, which does not exist: neither moves a cent. The fourth moves 100 from account 2 to account 1, so
// account 3 ends with 200.
// returns: 200
fn main() -> Int {
    let mut accounts: Ledger::Accounts = opening;
    for order in orders {
        match Ledger::transfer(accounts, order) {
        | after: Ledger::Accounts => { mut accounts with after; }
        | Overdrawn => {}
        | UnknownAccount => {}
        }
    }
    match Ledger::balance(accounts, 3) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
```

`ckc check` passes the program and warns four times:

```output 16-writing-an-application/transfers check
ckc: transfers is clean
transfers/Ledger.ck:19:42: warning[E0795]: `account.balance - order.amount` may overflow `i64`, and the program crashes at run time if it does
transfers/Ledger.ck:21:42: warning[E0795]: `account.balance + order.amount` may overflow `i64`, and the program crashes at run time if it does
transfers/Ledger.ck:32:32: warning[E0795]: `order.amount - paying` may overflow `i64`, and the program crashes at run time if it does
transfers/Ledger.ck:48:22: warning[E0795]: `sum + account.balance` may overflow `i64`, and the program crashes at run time if it does
```

A warning is not an error. The compiler proves what it can about every addition, and where it cannot prove that a sum
fits in an `Int`, it says so and leaves a check in the binary that crashes the run if the sum overflows. Nothing here
bounds a balance or an amount, so the warnings are true: a balance near the largest `Int` would overflow. `ckc flow`
shows each claim and what became of it; the chapter [Proofs and bounds](14-proofs-and-bounds.md) goes further.

## Step 4: a journal, through an effect

A bank keeps a journal: one line for every transfer, saying what came of it. Writing a line is an effect, and a
function that writes names the effect in its row. The journal gets a module of its own:

```ck 16-writing-an-application/journal/Journal.ckh
mod Journal

// Applies the transfer to the accounts and writes one line that says what came of it. A refused transfer leaves the
// accounts as they were.
fn post(accounts: Ledger::Accounts, order: Ledger::Transfer) effect Console -> Ledger::Accounts

// The text with the extra bytes written into its free slots. When the extra bytes do not fit in the 64 a String holds,
// the text comes back without them: a shorter line is better than none.
fn joined(text: String, extra: String) -> String
```

A line says what moved, or why nothing did, with the numbers in it. `n.show()` answers the decimal digits of an `Int`
as a `String`. A line is built by appending: `line.append(extra)` writes the bytes of `extra` into the free slots of
`line`, or answers `CollectionFull` and writes nothing. `joined` wraps that once, so each step of a line reads as one
write. Its arm that takes `CollectionFull` keeps the line as it was: the journal chooses so, since a shorter line is
better than none, and the test beside it shows a text too full for more coming back unchanged:

```ck 16-writing-an-application/journal/Journal.ck#joined
fn joined(text: String, extra: String) -> String {
    let mut line: String = text;
    match line.append(extra) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 60 bytes leave room for 4 more, so 10 more do not fit, and the text comes back as it was.
test fn joined_keeps_a_text_too_full_for_more() -> Unit {
    let full: String = "012345678901234567890123456789012345678901234567890123456789";
    Assert::that(joined(full, "0123456789") == full)
}
```

```ck 16-writing-an-application/journal/Journal.ck#lines
// "moved 200 from 1 to 3".
fn moved_line(order: Ledger::Transfer) -> String {
    let mut line: String = "moved ";
    mut line with joined(line, order.amount.show());
    mut line with joined(line, " from ");
    mut line with joined(line, order.from.show());
    mut line with joined(line, " to ");
    joined(line, order.to.show())
}

// "refused: account 2 is 100 short".
fn short_line(order: Ledger::Transfer, short: Int) -> String {
    let mut line: String = "refused: account ";
    mut line with joined(line, order.from.show());
    mut line with joined(line, " is ");
    mut line with joined(line, short.show());
    joined(line, " short")
}

// "refused: no account 9".
fn unknown_line(id: Int) -> String = joined("refused: no account ", id.show())
```

`post` writes the line that fits the outcome. `Overdrawn { short }` and `UnknownAccount { id }` bind the error's field,
so the line can say how short the payer is and which account does not exist:

```ck 16-writing-an-application/journal/Journal.ck#post
fn post(accounts: Ledger::Accounts, order: Ledger::Transfer) effect Console -> Ledger::Accounts {
    match Ledger::transfer(accounts, order) {
    | after: Ledger::Accounts => {
        Console::line(moved_line(order));
        after
    }
    | Overdrawn { short } => {
        Console::line(short_line(order, short));
        accounts
    }
    | UnknownAccount { id } => {
        Console::line(unknown_line(id));
        accounts
    }
    }
}
```

`Ledger` stays free of effects: its functions only compute. `Journal` is the one place that talks to the world. A row
names the effects the function's own body calls. `main` calls `Journal::post`, not `Console::line`, so its row names
no effect:

```ck 16-writing-an-application/journal/Main.ck#main
// The journal writes one line per transfer: the first and the fourth move their cents. The second is overdrawn: account
// 2 holds 300 and the transfer asks 400. The third names account 9, which does not exist. Account 3 ends with 200 cents.
// prints: moved 200 from 1 to 3
// prints: refused: account 2 is 100 short
// prints: refused: no account 9
// prints: moved 100 from 2 to 1
// returns: 200
fn main() -> Int {
    let mut accounts: Ledger::Accounts = opening;
    for order in orders {
        mut accounts with Journal::post(accounts, order);
    }
    match Ledger::balance(accounts, 3) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
```

```output 16-writing-an-application/journal run
moved 200 from 1 to 3
refused: account 2 is 100 short
refused: no account 9
moved 100 from 2 to 1
```

The effect is injected: `Console` is an interface, and the stdlib's `StdioConsole` provides it. The run `main` starts
calls the provider, which writes to stdout. A test's run calls the provider's mock instead, which keeps each line, so a
test reads what the code wrote:

```ck 16-writing-an-application/journal/Journal.ck#test
// A test's run writes through the mock of Console's provider, which keeps each line.
test fn each_transfer_writes_one_line() -> Unit {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }];
    let after: Ledger::Accounts = post(accounts, Transfer { from: 1, to: 2, amount: 100 });
    Assert::that(StdioConsole::mock.lines == ["refused: no account 2"])
}
```

```output 16-writing-an-application/journal test
journal/Ledger.ck:19:42: warning[E0795]: `account.balance - order.amount` may overflow `i64`, and the program crashes at run time if it does
journal/Ledger.ck:21:42: warning[E0795]: `account.balance + order.amount` may overflow `i64`, and the program crashes at run time if it does
journal/Ledger.ck:32:32: warning[E0795]: `order.amount - paying` may overflow `i64`, and the program crashes at run time if it does
journal/Ledger.ck:48:22: warning[E0795]: `sum + account.balance` may overflow `i64`, and the program crashes at run time if it does
ok    journal::joined_keeps_a_text_too_full_for_more
ok    journal::each_transfer_writes_one_line
ok    journal::a_transfer_moves_its_amount
ok    journal::a_payer_without_the_amount_is_overdrawn
tests: 4 passed, 0 failed
```

Each test is a run of its own, so the mock starts every test with no line.

## Step 5: a teller and a clerk, as actors

A real bank does not run its day as one loop. Transfers arrive as messages, and one teller posts them one at a time.
In CkLang that teller is an actor: it owns its state, has a bounded mailbox for each kind of message it takes, and
handles one message at a time, so nothing else ever touches the accounts while it works.

The project gets a config file, `config.dev.ck`, which lists the actors the program runs, in the order the Supervisor
starts and serves them:

```ck 16-writing-an-application/teller/config.dev.ck
config {
  effects: [ ],
  actors: [ Teller, Clerk ]
}
```

The `Bank` module holds both actors. The Teller's fields are its state, set from their declared values when the
program starts. `start` runs once. `receive<Ledger::Transfer, 4>` takes transfers, and its mailbox holds up to 4 of
them:

```ck 16-writing-an-application/teller/Bank.ck#teller
// The Teller owns the accounts. It posts each transfer it receives, one at a time, and after the day's last it checks
// that the cents add up to what the accounts opened with and stops.
actor Teller {
    let mut accounts: Ledger::Accounts = opening;
    let mut posted: Int = 0;

    fn start() -> Unit {
    }

    fn receive<Ledger::Transfer, 4>(order: Ledger::Transfer) effect Supervisor, Console -> Unit {
        mut accounts with Journal::post(accounts, order);
        mut posted with posted + 1;
        if posted == day {
            let total: Int = Ledger::total(accounts);
            let mut line: String = "closed: ";
            mut line with Journal::joined(line, total.show());
            if total == Ledger::total(opening) {
                Console::line(Journal::joined(line, " cents, the books balance"));
            } else {
                Console::line(Journal::joined(line, " cents, the books do not balance"));
            }
            Supervisor::stop<Teller>();
        } else {
        }
    }
}
```

The last statement of a block whose value is `Unit` may be an `if`, and then it has its `else`, even an empty one, as
the appendix [Diagnostics](18-diagnostics.md) shows. The Clerk sends the day's transfers to the Teller and stops
itself. Every send goes through the `Supervisor` effect:

```ck 16-writing-an-application/teller/Bank.ck#clerk
// The Clerk hands the Teller the day's transfers and is done.
actor Clerk {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Teller>(Transfer { from: 1, to: 3, amount: 200 });
        Supervisor::SendMessage<Teller>(Transfer { from: 2, to: 3, amount: 400 });
        Supervisor::SendMessage<Teller>(Transfer { from: 3, to: 9, amount: 50 });
        Supervisor::SendMessage<Teller>(Transfer { from: 2, to: 1, amount: 100 });
        Supervisor::stop<Clerk>();
    }
}
```

`main` starts the Supervisor, which starts each listed actor and then serves them round after round until none runs:

```ck 16-writing-an-application/teller/Main.ck
mod Main

// The Supervisor starts the Teller, then the Clerk, which sends the four transfers into the Teller's mailbox. The Teller
// posts them in the order they were sent, and after the fourth the books balance: 800 cents before and after.
// prints: moved 200 from 1 to 3
// prints: refused: account 2 is 100 short
// prints: refused: no account 9
// prints: moved 100 from 2 to 1
// prints: closed: 800 cents, the books balance
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// A test's run calls the mock of Console's provider, which keeps the five lines the day writes.
test fn the_day_posts_every_transfer_in_order() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == [
        "moved 200 from 1 to 3",
        "refused: account 2 is 100 short",
        "refused: no account 9",
        "moved 100 from 2 to 1",
        "closed: 800 cents, the books balance"
    ])
}
```

```output 16-writing-an-application/teller run
moved 200 from 1 to 3
refused: account 2 is 100 short
refused: no account 9
moved 100 from 2 to 1
closed: 800 cents, the books balance
```

The `Ledger` and `Journal` modules did not change: the actors use them as `main` did, and in the book's listings each
later step's copy is a link to the file of the step that wrote it. `Bank` has a header, as every module but `Main` has,
and its header declares nothing:

```ck 16-writing-an-application/teller/Bank.ckh
mod Bank

// Bank holds the Teller and the Clerk. The config lists them, and the Supervisor starts them and carries their messages,
// so no other module names anything of Bank.
```

The finished project:

```text
teller/
  project.ck
  config.dev.ck
  Main.ck
  Bank.ckh
  Bank.ck
  Journal.ckh
  Journal.ck
  Ledger.ckh
  Ledger.ck
```

## What to try next

Change the program and run `ckc check` after each change to see what the compiler says:

- Give the ledger a ninth account in `opening`, past the 8 that `holders` sets.
- Add a third error, `Frozen { id: Int }`, to the union `transfer` answers, and see which `match` must name it.
- Have the Clerk send a fifth transfer, past the 4 the Teller's mailbox holds.

The chapter [Examples](17-examples.md) has more programs to read and change.
