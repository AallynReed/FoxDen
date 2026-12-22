# Contributing to FoxDen

Thanks for helping. This page says how to build FoxDen, what a pull request needs, and how to add
a device.

Questions go to [Discord](https://discord.gg/VGTaqW3vwn). Security problems go through
[SECURITY.md](SECURITY.md), never a public issue. Everyone taking part follows the
[code of conduct](CODE_OF_CONDUCT.md).

## Ways to help

- **Report a device.** Tell us whether yours works, half works or is not found. See
  [Reporting a device](#reporting-a-device). This is the most useful thing most people can do.
- **Report a bug or ask for a feature** with the [issue forms](../../issues/new/choose).
- **Fix a translation** in `native/lang/<language>.json` if you speak the language.
- **Send code.** For anything larger than a small fix, open an issue first so nobody builds
  something that will not be merged.

## Build and run

You need Windows 10 or 11 and the stable Rust toolchain from [rustup](https://rustup.rs) with the
MSVC build tools.

```powershell
cargo build --workspace
```

```powershell
cargo run -p foxden
```

RAM, motherboard and fan control go through the PawnIO driver and FoxDen's service, which the
[installer](../../releases) sets up. Install a release once if you work on those parts.
`packaging/README.md` explains the installer and how releases are built.

The workspace:

| Path | What it holds |
| --- | --- |
| `native/` | The app: Slint UI in `native/ui`, app logic in `native/src`, UI text in `native/lang` |
| `crates/foxden-core` | Devices, colours, effects and layers shared by everything |
| `crates/foxden-hid` | USB HID lighting drivers, one folder per family in `src/families` |
| `crates/foxden-xpack` | Lighting and USB fan drivers for hardware `foxden-hid` does not cover |
| `crates/foxden-smbus`, `foxden-gpu`, `foxden-wmi`, `foxden-net` | RAM and motherboard lighting, graphics card lighting, laptops, network lights |
| `crates/foxden-fan`, `foxden-superio`, `foxden-hwmon`, `foxden-adlx` | Fan curves, board fans, sensors, AMD graphics card fans |
| `crates/foxden-battery`, `foxden-headset`, `foxden-8bitdo` | Batteries, headset settings, controllers |
| `crates/foxden-mixer`, `foxden-audio`, `foxden-vcable` | Audio mixer, microphone processing, virtual microphone |
| `crates/foxden-service`, `foxden-client`, `foxden-pawnio` | The Windows service, its client and the PawnIO driver interface |
| `crates/foxden-script`, `foxden-macros`, `foxden-mcp` | Effect language, macros, AI assistant server |
| `vendor/hidapi` | A patched copy of hidapi. Do not edit it in a normal pull request |

## Checks

CI runs these on every pull request, on Windows:

```powershell
cargo test --workspace --locked --exclude foxden-screen
```

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Locally, run them only for the crates you touched. The whole workspace takes a long time and a lot
of disk:

```powershell
cargo test -p foxden-hid
```

```powershell
cargo clippy -p foxden-hid --all-targets -- -D warnings
```

Format only the crates you touched, never the whole workspace, so the diff holds only your change:

```powershell
cargo fmt -p foxden-hid
```

`Cargo.toml` keeps debug info small (`[profile.dev]`) so `target/` stays a reasonable size. Please
leave those settings alone, and run `cargo clean` if `target/` grows past about 30 GB.

Pull requests from forks run without any secret, and the first run from a new contributor waits
for the maintainer to approve it.

## Pull requests

- Branch from `main`.
- **One logical change per commit**, with a subject of a few plain words that says what changed,
  such as `Fix G515 wireless detection` or `Add Cryorig H7 driver`. No prefixes, no ticket numbers.
- Keep the change small. A fix and an unrelated tidy-up are two pull requests.
- Fill in the pull request template: what changes, and how you tested it.
- A review bot reads the pull request first. Answer or fix what it finds, and say so when it is
  wrong. The maintainer reviews after that and decides.
- Write few comments. A comment says why, when the code cannot.
- No em or en dashes in code, comments, commits or text.

By sending a pull request you agree that your contribution is licensed under GPL-2.0-or-later,
like the rest of FoxDen, and that you have the right to contribute it.

### Text and translations

- Text shown in the app is one plain sentence that says what the thing does. No selling, no
  jargon.
- Write new UI text in English only. Run `python tools/i18n_extract.py` to refresh
  `native/lang/en.json`. The maintainer adds the other 15 languages before a release.
- Do not edit `changelog.json`. Release notes are written for each release in English and 15
  other languages, and a test checks that every language has the same number of lines. Describe
  your change in the pull request in one plain sentence and the maintainer writes the entry.
- Do not change the version number.

## Adding a device driver

Read this before you start. Drivers talk to real hardware, and a wrong write can leave a device in
a bad state.

### The rules

1. **Your own code.** A driver is written from knowledge of the protocol: your own USB captures,
   the vendor's documentation, or a description of what the bytes mean. Do not copy or translate
   code from another project, and do not name other projects in code, comments, commits or the
   pull request.
2. **Identify before you write.** Never send anything to a device until it is identified by vendor
   ID, product ID and, where the device has several, interface or usage page. On shared buses
   (SMBus, I2C, Super I/O) check the chip's identity before the first write and never probe by
   writing.
3. **Off until proven.** A driver that nobody has run on the real device stays off: say
   "Untested on hardware" in the module's doc comment and in the pull request, and do not make it
   the default route for that device. The maintainer switches it on once someone confirms it on
   the device itself.
4. **Fans and pumps fail safe.** A pump never goes below its floor, whatever a curve asks. A fan
   whose sensor is lost goes to a safe speed, not to zero. Zero RPM is only for fans the user
   chose it for. Handing control back to the board on exit must keep working.
5. **Nothing permanent without the user.** Writing to a device's own memory, firmware or onboard
   profiles happens only when the user asks for it in the app.
6. **No secrets and nothing personal.** No keys or tokens in code or tests, and no serial numbers,
   names or paths in logs or reports.

### Where drivers live

Most lighting devices are USB HID and go in `crates/foxden-hid/src/families/`. Each family is a
folder, and each device or protocol is a file in it. A single small device goes in
`families/small/`. To add one:

1. Add `families/small/<name>.rs`. Write the functions that build each packet, a type that
   implements `Proto` (`start` for the handshake, `frame` for one frame of colours), an `open`
   function, and `pub static DETECTORS` with the device's name and IDs.
2. Register it in the family's `mod.rs`, next to its neighbours.
3. `families/small/cryorig.rs` is a short, complete example.

Other hardware has its own crate: see the table above. If you are not sure where a device belongs,
ask in the issue.

### Tests record the bytes

Every driver has unit tests that run it against a fake device and compare the exact bytes it
sends. No hardware is needed to run them. In `foxden-hid` the `rec` helpers do this:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use rec::*;

    #[test]
    fn firmware_then_channels() {
        let colors: Vec<Color> = (0..10).map(|i| Color(i, 10 + i, 20 + i)).collect();
        // Scripted replies, then the frames to push. Returns what each push sent.
        let [first, _, _] = pushes(Cryorig, 10, vec![vec![0; 17]], &colors, &[]);
        assert_eq!(first[0], w(pad(&[2, 0x5C], 65)));
        assert_eq!(first[1], Op::Read);
    }
}
```

`pushes` sends a frame, the same frame again and then a second frame, and fails if the unchanged
frame is sent twice. Check the handshake, one full frame, and any packet with a checksum or an
offset that is easy to get wrong. A test that only checks "it did not panic" is not enough.

Tests pass without the device, so they do not replace running the driver on it. Say in the pull
request which device you ran it on.

## Reporting a device

1. In FoxDen, open **Devices** and find the device. If it is not listed, note its USB ID from
   Device Manager (Details, Hardware Ids) and skip to step 4.
2. Press **Send device info**. FoxDen shows everything it read: the device's ids and how it
   describes itself, nothing about you or your PC.
3. Press **Send** to send it to the maintainer anonymously, or **Copy** to paste it into a
   [device report](../../issues/new/choose).
4. In the issue, say what works and what does not: which LEDs are off or wrong, and which other
   lighting software is installed.

For a device FoxDen has no driver for, a USB capture of the vendor's software setting one colour,
then another, is what makes a driver possible. Attach it to the issue if you can make one.
