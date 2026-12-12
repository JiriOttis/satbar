# Contributing to Satbar

Satbar is a native Windows app written in Rust. Keep the taskbar readable at a glance and move secondary controls into the panel.

## Build

Use Windows 11 x64, stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with **Desktop development with C++**, and a Windows SDK. The resource compiler embeds the icon and version metadata.

```powershell
rustup component add rustfmt clippy
cargo build --locked
cargo run --locked
```

Exit any running copy before launching another build. Release packaging uses the static MSVC runtime. See the [release guide](docs/releasing.md).

## Check a change

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The same checks run in `scripts/check.ps1`. The default tests use synthetic data. Three additional checks are opt-in.

| Command | What it exercises |
| --- | --- |
| `cargo test --locked live_feed -- --ignored --nocapture` | Live Bitstamp quotes and all eight periods. Requires internet access. |
| `cargo test --locked --release desktop_widget -- --ignored --nocapture` | Placement, recovery from taskbar occlusion, the panel and range selectors. Exit any existing ticker first. Use an interactive Windows session with the taskbar visible and internet access. |
| `.\scripts\preview.ps1` | Renders both PNG previews with synthetic data. It does not capture your desktop. |

For changes to window handling, check 100% and 125% scaling, light and dark mode, auto-hide, a full-screen window and switching between apps. Confirm that opening the tray does not take focus away from the active app unexpectedly.

## Code map

- `src/main.rs` owns the Windows message loop, menus and app state.
- `src/placement.rs` measures Explorer and target-window bounds. `src/taskbar.rs` reacts to window events.
- `src/market.rs` retrieves prices and aligns candle history. `src/period.rs` defines the rolling periods.
- `src/view.rs` and `src/canvas.rs` render the ticker and chart. `src/icon.rs` also supplies the executable icon to `build.rs`.

## Pull requests

Explain the problem, the change and how you checked it. Include a cropped example for visual changes. Keep local prices, build output, personal paths and credentials out of commits. Update `Cargo.lock` with intentional dependency changes and record user-facing changes in [the changelog](CHANGELOG.md).

Contributions are made under the project’s [MIT License](LICENSE). For sensitive issues, use [private reporting](SECURITY.md).
