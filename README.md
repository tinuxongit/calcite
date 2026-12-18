<p align="center">
  <img src=".github/logo.svg" width="96" height="96" alt="Calcite logo">
</p>

<h1 align="center">Calcite</h1>

<p align="center">
  A Minecraft: Java Edition server written from scratch in Rust.
</p>

<p align="center">
  <a href="https://calcite.commonpowered.com">Website</a> ·
  <a href="https://calcite.commonpowered.com/downloads.html">Downloads</a> ·
  <a href="https://calcite.commonpowered.com/docs.html">Docs</a> ·
  <a href="https://calcite.commonpowered.com/benchmarks.html">Benchmarks</a> ·
  <a href="https://x.com/tinuxcommit">Twitter</a>
</p>

Calcite runs your world the same way the vanilla server does, down to the bugs that farms and redstone builds rely on, while using much less memory and CPU. Point it at an existing world and it carries on where vanilla left off.

## Running

Grab the latest build from the [downloads page](https://calcite.commonpowered.com/downloads.html). The [docs](https://calcite.commonpowered.com/docs.html) show how to start it on Linux and Windows, and cover moving a world over, settings, hosting panels and updating.

## Building

You need a recent stable Rust toolchain, `curl`, `jq`, `unzip` and an internet connection. The first script downloads the vanilla server that Calcite is built and checked against.

```sh
tools/vanilla.sh
cargo build --release -p calcite-server
```

The binary lands in `target/release`. Add `--features gui` to include the server window.

On Windows, run the same commands in Git Bash with Rust's GNU toolchain and [MinGW-w64](https://github.com/niXman/mingw-builds-binaries/releases) on your PATH. MSVC can't compile one of the C dependencies.

```sh
rustup toolchain install stable-x86_64-pc-windows-gnu
tools/vanilla.sh
cargo +stable-x86_64-pc-windows-gnu build --release -p calcite-server --features gui
```

On macOS (Apple silicon or Intel), install Rust with [rustup](https://rustup.rs) and the Xcode command line tools (`xcode-select --install`). `curl`, `jq` and `unzip` already ship with macOS, and `tools/vanilla.sh` downloads a JDK for your Mac.

```sh
tools/vanilla.sh
cargo build --release -p calcite-server --features gui
```

To host on macOS, run the binary from the folder that should hold the world. Pass `nogui` to run it in the terminal only.

```sh
mkdir -p ~/calcite && cd ~/calcite
/path/to/calcite/target/release/calcite-server nogui
```

## Contributing

Calcite is written by one person and doesn't take pull requests. If something behaves differently from vanilla, please open an issue with the steps to reproduce it.

## Support

If Calcite is useful to you, the [support page](https://calcite.commonpowered.com/support.html) lists ways to help keep it going. For anything else, write to contact@commonpowered.com.

## License

Calcite is licensed under the [GNU Affero General Public License v3.0](LICENSE). Code and data from other projects are credited in [NOTICE](NOTICE). Calcite is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.
