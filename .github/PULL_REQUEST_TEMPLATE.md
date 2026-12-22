## What this changes

<!-- One or two plain sentences. Link the issue if there is one: Fixes #123 -->

## How it was tested

<!-- Which crates you ran tests and clippy on. For a driver: the exact device (name and USB ID)
you ran it on, or "not tested on hardware". -->

## Checklist

- [ ] `cargo test -p <crate>` and `cargo clippy -p <crate> --all-targets -- -D warnings` pass for every crate I touched
- [ ] Only the crates I touched are formatted, with no unrelated reformatting
- [ ] One logical change per commit, each with a subject of a few plain words
- [ ] This is my own code, written from how the device behaves, not copied from another project
- [ ] A new or changed driver has a test that checks the bytes it sends
- [ ] A driver I could not run on the real device says so above, and is not switched on by default
- [ ] Text shown in the app is one plain sentence, and `changelog.json` is left to the maintainer
