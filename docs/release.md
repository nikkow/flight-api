# Releases

The program looks for newer versions in the [releases](https://github.com/nikkow/flightdeck-link/releases)
of this repository.

| Version | Channel |
|---|---|
| `0.2.0` | Stable: offered to everyone |
| `0.2.0-beta.1` | Pre-release: offered to those who asked for them |

`0.2.0-beta.1` comes before `0.2.0`, and after `0.1.0`.

1. On a branch, change `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and merge.
2. Tag that commit of `main` with the same version, and push the tag:

   ```
   git tag v0.2.0-beta.1
   git push origin v0.2.0-beta.1
   ```

3. GitHub tests and builds the program, then writes a draft release with
   `flightdeck-link-<version>.exe`. A
   version with a `-` is marked as a pre-release.
4. Read the draft, correct its notes, and publish it. Nobody is told about it before that.

The program is not signed: Windows may warn when it is opened for the first time.
