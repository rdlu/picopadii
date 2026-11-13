//! A stack's high-water mark (2026-11-13; design §6.8.3, the Stats
//! page's `Stack 0` and `Stack 1` rows): the scan from the bottom finds
//! the lowest changed word, in steps of a budget, and the mark only goes
//! down.

use pad_rp_host_tests::stack_mark::{STACK_PAINT, STEP_WORDS, Scan};

/// A stack of `words` words, painted, with the words from `used_from`
/// up changed (a core used them).
fn stack(words: usize, used_from: usize) -> Vec<u32> {
    (0..words).map(|i| if i >= used_from { 0x2000_1234 } else { STACK_PAINT }).collect()
}

/// Steps until the pass ends; the steps it took.
fn pass(scan: &mut Scan, mem: &[u32], budget: usize) -> usize {
    let mut n = 0;
    loop {
        scan.step(budget, |i| mem[i]);
        n += 1;
        if scan.cursor == 0 {
            return n;
        }
    }
}

#[test]
fn the_first_pass_finds_the_lowest_changed_word() {
    let mem = stack(1000, 600);
    let mut scan = Scan::new(mem.len());
    assert_eq!(scan.used_bytes(), None, "no mark before the first pass ends");
    // 600 words below the mark, 100 words a step: 7 steps (the 7th finds it).
    assert_eq!(pass(&mut scan, &mem, 100), 7);
    assert_eq!(scan.mark, Some(600));
    assert_eq!(scan.used_bytes(), Some(400 * 4));
    // While a pass runs, the last mark shows.
    scan.step(100, |i| mem[i]);
    assert_eq!(scan.used_bytes(), Some(400 * 4));
}

#[test]
fn the_mark_only_goes_down() {
    let mut mem = stack(1000, 600);
    let mut scan = Scan::new(mem.len());
    pass(&mut scan, &mem, STEP_WORDS);
    // A deeper call writes lower words; the next pass finds them.
    mem[450] = 0;
    pass(&mut scan, &mem, STEP_WORDS);
    assert_eq!(scan.mark, Some(450));
    // The stack goes back up, the paint does not come back: the mark
    // stays. A pass stops at the last mark.
    let mut reads = 0;
    pass(&mut scan, &mem, 100);
    scan.step(STEP_WORDS, |i| {
        reads += 1;
        mem[i]
    });
    assert!(reads <= 451, "{reads}");
    assert_eq!(scan.mark, Some(450));
}

/// A frame that skips words (a buffer it never wrote) leaves paint above
/// the mark: the scan from the bottom still finds the lowest word.
#[test]
fn paint_above_the_mark_does_not_hide_it() {
    let mut mem = stack(1000, 900);
    mem[300] = 7;
    let mut scan = Scan::new(mem.len());
    pass(&mut scan, &mem, 64);
    assert_eq!(scan.used_bytes(), Some(700 * 4));
}

#[test]
fn an_unused_stack_and_an_empty_one() {
    let mem = stack(100, 100);
    let mut scan = Scan::new(mem.len());
    pass(&mut scan, &mem, 30);
    assert_eq!(scan.used_bytes(), Some(0));
    let mut empty = Scan::new(0);
    empty.step(STEP_WORDS, |_| unreachable!("no word to read"));
    assert_eq!(empty.used_bytes(), Some(0));
}

/// A step reads at most the budget.
#[test]
fn a_step_reads_at_most_the_budget() {
    let mem = stack(10_000, 9_000);
    let mut scan = Scan::new(mem.len());
    let mut reads = 0;
    scan.step(STEP_WORDS, |i| {
        reads += 1;
        mem[i]
    });
    assert_eq!(reads, STEP_WORDS);
    assert_eq!(scan.cursor, STEP_WORDS);
}
