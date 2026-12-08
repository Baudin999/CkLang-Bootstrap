mod Strings

// The byte of a space.
const space: byte = 32;

// The words of a text, in the order they stand.
type Words = List<String, 32>

// The words found so far with the word added in the first free slot. An empty word is no word and is not added. A word
// is at most the 64 bytes of the text it was cut from, and the 32 entries hold every word such a text has, so the
// append never finds the entries full.
fn keep(found: Words, word: String) -> Words {
    let mut kept: Words = found;
    if word.pos() > 0 {
        mut kept {
            match kept.append([word]) {
            | Unit => {}
            | CollectionFull => {}
            }
        }
    }
    kept
}

fn words(text: String) -> Words {
    let mut found: Words = [];
    let mut word: String = [];
    for b in text {
        if b == space {
            mut found with keep(found, word);
            mut word with word.clear();
        } else {
            mut word {
                match word.append([b]) {
                | Unit => {}
                | CollectionFull => {}
                }
            }
        }
    }
    keep(found, word)
}

// The loop walks the slots of the text from the last to the first and writes each filled one into the next free slot
// of the result. A hole is skipped, so the filled bytes come out in the opposite order.
fn reverse(text: String) -> String {
    let mut reversed: String = [];
    let last: Int = text.len() - 1;
    for i in text.len() {
        match text[last - i] {
        | Some(b) => {
            mut reversed {
                match reversed.append([b]) {
                | Unit => {}
                | CollectionFull => {}
                }
            }
        }
        | None => {}
        }
    }
    reversed
}

fn count(text: String, target: byte) -> Int {
    let mut found: Int = 0;
    for b in text {
        if b == target {
            mut found with found + 1;
        }
    }
    found
}

fn sentence(first: String<8>, second: String<8>) -> String<17> {
    let gap: String<1> = [space];
    (first ++ gap) ++ second
}

fn extend(text: String<8>, extra: String<8>) -> String<8> {
    let mut grown: String<8> = text;
    mut grown {
        match grown.append(extra) {
        | Unit => {}
        | CollectionFull => {}
        }
    }
    grown
}

fn fits(text: String<8>, extra: String<8>) -> Bool {
    let mut grown: String<8> = text;
    let mut room: Bool = false;
    mut {
        match grown.append(extra) {
        | Unit => room = true
        | CollectionFull => {}
        }
    }
    room
}

test fn count_counts_each_equal_byte() -> Unit {
    Assert::that(count("banana split", 97) == 3);
    Assert::that(count("banana split", 122) == 0);
    Assert::that(count("", 97) == 0)
}

test fn two_strings_are_equal_when_they_fill_the_same_slots_with_the_same_bytes() -> Unit {
    let abc: String = "abc";
    let abd: String = "abd";
    let longer: String = "abcd";
    let spaced: String = "abc ";
    Assert::that(abc == abc);
    Assert::that(abc != abd);
    Assert::that(abc != longer);
    Assert::that(abc != spaced)
}

test fn words_splits_on_each_run_of_spaces() -> Unit {
    let found: Words = words(" one  two three ");
    let wanted: Words = ["one", "two", "three"];
    Assert::that(found == wanted);
    Assert::that(found.pos() == 3)
}

test fn a_text_without_a_space_is_one_word_and_an_empty_text_none() -> Unit {
    Assert::that(words("alone").pos() == 1);
    Assert::that(words("").pos() == 0)
}

test fn reverse_writes_the_bytes_in_the_opposite_order() -> Unit {
    let desserts: String = "desserts";
    let empty: String = "";
    let a: String = "a";
    Assert::that(reverse("stressed") == desserts);
    Assert::that(reverse("") == empty);
    Assert::that(reverse("a") == a)
}

// `++` moves no item: slot i of the result is slot i of the first, filled or empty, and slot 8 + j is slot j of the
// second. "hello" fills slots 0 to 4 of its 8, so the joined string has holes at 5, 6 and 7, the space in slot 8 and
// "world" in slots 9 to 13. It is not equal to the string "hello world", whose slots 5 to 10 are filled; it shows as it.
test fn sentence_joins_slot_by_slot_into_the_sum_of_the_sizes() -> Unit {
    let joined: String<17> = sentence("hello", "world");
    let compact: String<17> = "hello world";
    let shown: String = "hello world";
    Assert::that(joined.pos() == 5);
    Assert::that(joined != compact);
    Assert::that(joined.show() == shown)
}

test fn extend_fills_the_free_slots_or_writes_nothing() -> Unit {
    let both: String<8> = "abcdefgh";
    let kept: String<8> = "abcdef";
    Assert::that(fits("abcdef", "gh"));
    Assert::that(!fits("abcdef", "ghi"));
    Assert::that(extend("abcdef", "gh") == both);
    Assert::that(extend("abcdef", "ghi") == kept)
}

// "abcdef" with slot 0 cleared has three free slots: 0, 6 and 7, and its first empty slot is 0. "gh" fills two of them,
// "ghij" needs four. "ghi" with slot 1 cleared holds two items, which fit the two free slots of "abcdef".
test fn fits_counts_free_slots_and_filled_items_not_the_first_empty_slot() -> Unit {
    let mut holed: String<8> = "abcdef";
    mut holed with holed.clear(0);
    let mut sparse: String<8> = "ghi";
    mut sparse with sparse.clear(1);
    Assert::that(holed.pos() == 0);
    Assert::that(fits(holed, "gh"));
    Assert::that(!fits(holed, "ghij"));
    Assert::that(fits("abcdef", sparse))
}
