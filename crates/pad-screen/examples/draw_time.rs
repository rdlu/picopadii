//! Rough host timing of a full main-screen redraw into the 1 KB frame
//! buffer, per theme and sidebar style:
//! `cargo run --release -p pad-screen --example draw_time`.
//! The host is far faster than the RP2040; this only shows the relative
//! cost and that nothing is wildly slow.

use std::hint::black_box;
use std::time::Instant;

use pad_boards::Platform;
use pad_boards::haute42_cosmox::{BOARD, S16};
use pad_core::{Dpad, DpadMode, SocdMode};
use pad_screen::themes::THEMES;
use pad_screen::{FrameBuffer, History, Led, MainScreen, SidebarStyle, Theme, View};

fn main() {
    const N: u32 = 20_000;
    let mut h = History::default();
    for (t, d, k) in
        [(0, Dpad::DOWN, 0), (100, Dpad::RIGHT, 0), (150, Dpad::NONE, 1 << 12), (1500, Dpad::DOWN, 1 << 11)]
    {
        h.update(t, d, k);
    }
    for theme in THEMES {
        for sidebar in [SidebarStyle::Text, SidebarStyle::Icons] {
            let s = MainScreen::new(&BOARD, &S16, Theme { sidebar, ..**theme }, Some(Platform::Xbox));
            let view = View {
                profile: 1,
                profile_name: "Tekken",
                unsaved: true,
                mode: "XInput",
                socd: SocdMode::LastWins,
                dpad_mode: DpadMode::Digital,
                led: Led::Level(60),
                pressed: 0b1010_0101,
                turbo: 0,
                history: &h,
            };
            let mut fb = FrameBuffer::new();
            let start = Instant::now();
            for _ in 0..N {
                s.draw(black_box(&mut fb), black_box(&view)).unwrap();
            }
            let per = start.elapsed() / N;
            let layout = Instant::now();
            let _ = black_box(MainScreen::new(&BOARD, &S16, **theme, Some(Platform::Xbox)));
            println!("{:<10} {:?}: draw {per:?}, layout {:?}", theme.id, sidebar, layout.elapsed());
        }
    }
}
