# Calculator

A native Linux calculator built with [enzUI](https://github.com/enz1m/enzui).
Evaluate expressions, use scientific functions and convert units in a compact
window that follows your desktop's theme.

[Calculator on enzim.dev](https://enzim.dev/apps/calculator)

<table>
  <tr>
    <td align="center"><a href="docs/screenshots/window-light.png"><img src="docs/screenshots/window-light.png" width="260" alt="Calculator with a history of recent results, light"></a><br><sub>Light</sub></td>
    <td align="center"><a href="docs/screenshots/window-dark.png"><img src="docs/screenshots/window-dark.png" width="260" alt="Calculator with a history of recent results, dark"></a><br><sub>Dark</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><a href="docs/screenshots/desktop-rosewood.webp"><img src="docs/screenshots/desktop-rosewood.webp" width="390" alt="Calculator beside Music, rosewood colours"></a><br><sub>Calculator beside Music, rosewood colours</sub></td>
  </tr>
</table>

Click a screenshot to enlarge. The screenshots show example data.

## Features

- Expressions with precedence, parentheses, powers, percentages and memory.
- Scientific functions, factorial, π, e, previous answer, degrees and radians.
- Length, mass, temperature, area and time conversion; expressions work as inputs.
- Live results, selectable results and reusable calculation history.
- Native text drag and drop, clipboard, keyboard shortcuts and accessible controls.
- Light and dark themes, desktop text scaling, English, German and Arabic.

## Install with Flatpak

Run these commands on an x86-64 Linux desktop with Flatpak.

```sh
flatpak remote-add --user --if-not-exists enzim https://flatpak.enzim.dev/enzim.flatpakrepo
flatpak install --user enzim dev.enzim.Calculator
```

If the launcher opens an older build, see [Flatpak troubleshooting](https://enzim.dev/docs/apps#install-with-flatpak).

## Build and run

Linux with Rust **1.99.1**, a C compiler, pkg-config and Wayland development
libraries is required. The minimum supported Rust version is **1.95**.
On Arch Linux, install `base-devel rustup pkgconf wayland libxkbcommon fontconfig`.
On Ubuntu, use `build-essential pkg-config libwayland-dev libxkbcommon-dev
libfontconfig1-dev`. Install a Vulkan driver or Mesa software renderer for the
default GPU backend. The repository's toolchain file selects Rust automatically.

```sh
git clone https://github.com/enz1m/calculator.git
cd calculator
cargo fetch --locked
cargo build --locked
cargo run --locked
```

The app uses [enzUI](https://github.com/enz1m/enzui)
and pinned public enzim forks. Cargo downloads all sources; no framework
submodule, sibling checkout or private SDK is needed. Commit Cargo.lock when
updating dependencies. Wayland is the default; build with `--features x11` for
X11 sessions.

## Theme and storage

The app follows the shared enzUI theme at `$XDG_CONFIG_HOME/enzui/theme.toml`
(normally `~/.config/enzui/theme.toml`). An adjacent
`dev.enzim.Calculator.toml` can override Calculator's tokens. Both reload live. Text follows the desktop font
or the theme override. Run with `--light` or `--dark` for a session override.

The latest 100 calculations are stored in
`$XDG_DATA_HOME/enzim-calculator/history.json` (normally
`~/.local/share/enzim-calculator/history.json`). Clear history removes them.
Memory is session-only. History writes are atomic; a lock prevents competing
writers. Invalid, oversized, symlinked or non-regular history files are preserved
and saving is disabled for that session. A second launch activates the running
window when a session bus is available.

## Privacy

Calculator collects no analytics and sends no data over the network.
Calculation history stays on your device. Use **Clear history** in the app
to remove it. Memory stays in the current session. Clipboard and drag-and-drop
share text with another app when you choose to transfer it.

## Development checks

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Licensed under [MIT](LICENSE).

## Community

Questions, ideas or something to show? Join the [enzimOS forum](https://forum.enzim.dev).
