# Rust migration log

## 2026-11-28: Keep the status message inside the window

- Methodology: traced the clipped status in the Rust form to the layout of the
  Arm/Disarm row and checked egui's locally installed layout documentation.
- Design: allocate the row at the standard interaction height while retaining
  its full width and right alignment. The previous `with_layout` consumed all
  remaining height, pushing the status below the fixed 450 by 220 client area.
  The status and settings notices now follow a button-height row.
- Verification: `cargo build --locked`, `cargo fmt --check`,
  `cargo clippy --locked --all-targets -- -D warnings`, and
  `cargo test --locked --all-targets` passed (28 tests). A live Windows visual
  check was attempted, but app-launch approval timed out, so visual confirmation
  remains outstanding.
- Lesson: bound the height of a horizontal layout nested in a vertical form
  when additional content must appear underneath it.

## 2026-11-28: Fill the client area after constraining the button row

- Methodology: used the follow-up screenshot to identify the unpainted strip
  below the form; checked how egui frames derive their painted bounds.
- Design: give the desktop frame's content the full available minimum size.
  This fills the client area while preserving the bounded button row and
  visible status from the preceding fix.
- Verification: formatting, Clippy with warnings denied, and all 28 Rust tests
  passed. `cargo build --locked` could not replace the running debug executable
  (Windows access denied). Computer-use access to Autoclicker was denied, so
  restarting and visually checking the rebuilt app remain outstanding.
- Lesson: a frame paints its content bounds; filling the window must be explicit
  rather than relying on a child layout to consume the remaining space.
