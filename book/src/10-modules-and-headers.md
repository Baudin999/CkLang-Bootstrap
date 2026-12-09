# Modules and headers

A program of any size is split into modules. A module is a `.ck` file whose first line names it, `mod Prices`. Its
header, the `.ckh` file of the same name, is its public surface: what other modules may use. Everything else in the
module is its own.

## A project

A project is a directory: a `project.ck`, a `Main.ck` with `fn main`, and the other modules beside them. `ckc` reads
every `.ck` and `.ckh` file of the directory. This chapter's project is a small shop:

```text
shop/
  project.ck
  Main.ck
  Limits.ckh
  Prices.ckh
  Prices.ck
```

`project.ck` is the module `Project`. The projects of this book write two consts in it, `name` and `deps`:

```ck 10-modules-and-headers/shop/project.ck
mod Project

const name: String = "shop";
const deps: List<String> = [];
```

`ckc` checks `project.ck` as any module, and uses neither const. A project gets its code from its own directory and the stdlib alone, and a `project.ck` of its
`mod` line alone builds:

```ck 10-modules-and-headers/plain/project.ck
mod Project
```

```ck 10-modules-and-headers/plain/Main.ck
mod Main

// returns: 0
fn main() -> Int = 0

test fn a_project_needs_only_its_module_line() -> Unit = Assert::that(main() == 0)
```

```output 10-modules-and-headers/plain test
ok    plain::a_project_needs_only_its_module_line
tests: 1 passed, 0 failed
```

## The header

A header declares what its module offers: consts, types, records, data types, traits and functions. A function is
declared by its signature alone, and its body lives in the `.ck` file:

```ck 10-modules-and-headers/shop/Prices.ckh
mod Prices

// The tax on every price, in percent.
const tax: Int = 20;

// What an item is called.
type Name = String<Limits::name_size>

// An item on sale and its price in cents.
record Item { name: Name, cents: Int }

// What a shopper pays with.
data Payment {
  | Cash
  | Card { fee: Int }
}

// What has a price, in cents with the tax.
trait Priced<T> {
    fn price(x: T) -> Int
}

// The basket's prices added up, with the tax, in cents.
fn total(items: List<Item, Limits::basket>) -> Int

// What a payment adds to the total: nothing for cash, the card's fee for a card.
fn surcharge(pay: Payment) -> Int
```

`Prices.ck` holds the bodies. A function, a type or a const it declares and its header does not is its own: `taxed`
here. An impl and a test belong in the `.ck` file too:

```ck 10-modules-and-headers/shop/Prices.ck
mod Prices

// The price with the tax added. It is in no header, so it is Prices' own.
fn taxed(cents: Int) -> Int = cents + cents * tax / 100

// An impl belongs in a `.ck` file, never in a header.
impl Priced<Item> {
    fn price(x: Item) -> Int = taxed(x.cents)
}

fn total(items: List<Item, Limits::basket>) -> Int {
    let mut sum: Int = 0;
    for item in items {
        mut sum with sum + item.price();
    }
    sum
}

fn surcharge(pay: Payment) -> Int =
    match pay {
    | Cash => 0
    | Card { fee } => fee
    }

// A test reaches the module's own functions.
test fn the_tax_adds_a_fifth() -> Unit = Assert::that(taxed(500) == 600)
```

A const has no body, so a module may be a header alone. One such module can hold the numbers the whole program
shares:

```ck 10-modules-and-headers/shop/Limits.ckh
mod Limits

// The numbers the whole program shares. A const has no body, so a module may be a header alone.
const basket: Int = 4;
const name_size: Int = 16;
```

## Using a module

Another module reaches what a header declares through the module's name: `Prices::total`, `Prices::tax`,
`Prices::Item`, and a variant through its type, `Prices::Payment::Card`. A const read so may size a list,
`List<Prices::Item, Limits::basket>`. A type keeps its name across the program, so `Item` written bare is the same
type. `Main` has no header: it exposes nothing.

```ck 10-modules-and-headers/shop/Main.ck
mod Main

// A basket of two items: 100 and 250 cents, each with a fifth added, is 120 + 300. The card adds 5, and the tax is 20.
// The bread alone costs 120. 420 + 5 + 20 + 120 is 565.
// returns: 565
fn main() -> Int {
    let bread: Prices::Item = Prices::Item { name: "bread", cents: 100 };
    let items: List<Prices::Item, Limits::basket> = [bread, Item { name: "cheese", cents: 250 }];
    let pay: Prices::Payment = Prices::Payment::Card { fee: 5 };
    Prices::total(items) + Prices::surcharge(pay) + Prices::tax + bread.price()
}
```

The bread's `price()` is a method of the trait `Priced`, which the header declares and `Prices.ck` implements.

```sh
ckc test shop
```

```output 10-modules-and-headers/shop test
ok    shop::the_tax_adds_a_fifth
tests: 1 passed, 0 failed
```

## The walls

A name kept out of the header is the module's own. Another module that names it is refused:

```ck 10-modules-and-headers/private/Util.ckh
mod Util

// Double a number.
fn double(x: Int) -> Int
```

```ck 10-modules-and-headers/private/Util.ck
mod Util

fn double(x: Int) -> Int = twice(x)

// twice is in no header, so it is Util's own.
fn twice(x: Int) -> Int = x + x
```

```ck 10-modules-and-headers/private/Main.ck
mod Main

// Main reaches double through the header, and twice not at all.
// refuses: E0313: 5, 44
fn main() -> Int = Util::double(2) + Util::twice(2)
```

```output 10-modules-and-headers/private check
private/Main.ck:5:44: error[E0313]: `Util::twice` is not in the header of `Util`, so only `Util` reaches it
```

A header holds signatures, never bodies:

```ck 10-modules-and-headers/body-in-header/Counter.ckh
mod Counter

record Count { n: Int }

// A header holds the signature alone.
fn start() -> Count = Count { n: 0 }
```

```output 10-modules-and-headers/body-in-header check
body-in-header/Counter.ckh:6:21: error[E0316]: the header declares `start` with a body
```

The surface is closed: what a header names is public too, so a header that names a type its module keeps to itself is
refused:

```ck 10-modules-and-headers/hidden-name/Util.ckh
mod Util

// The header names Secret, which only Util.ck declares.
fn open(s: Secret) -> Int
```

```ck 10-modules-and-headers/hidden-name/Util.ck
mod Util

record Secret { code: Int }

fn open(s: Secret) -> Int = s.code
```

```output 10-modules-and-headers/hidden-name check
hidden-name/Util.ckh:4:12: error[E0317]: the header of `Util` names `Util::Secret`, which is not in the header of `Util`
```

## How the stdlib is found

Every `ckc` command takes the stdlib's directory with `--stdlib <dir>`, and the launcher of
[Getting started](02-getting-started.md) adds it. `ckc` reads every `.ck` and `.ckh` file of that directory and finds
each unit by the module it declares, not by its file name. `Types` declares the types every program needs, such as
`Int`, `String`, `List` and `Option`; `Prelude` the operator traits and their impls; `Operators` the operators; and
`Terminal` and `Assertions` the effects `Console` and `Assert`. A program uses them without naming a module.
