<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://u2dm.github.io/logo/logo-dark.svg">
  <img alt="U2DM logo" src="https://u2dm.github.io/logo/logo.svg" width="120">
</picture>

# u2dm

Unable to Decrypt Message: a Matrix client built with Rust and Slint.

</div>

![u2dm screenshot](docs/screenshot.png)

Early development. Close to first release.

## Features

- 🫃 as default reaction
- Password and OAuth login
- End-to-end encryption, device verification
- Reactions, polls, stickers
- Video and audio playback
- Pronouns ([MSC4247](https://github.com/matrix-org/matrix-spec-proposals/pull/4247))
- Touch gestures
- Calls
- Space and rooms management

## Planned

- More gestures
- Multiple accounts
- User settings
- More responsive layouts
- Android support
- Web support
- Theming
- A11y improvements
- More space and rooms settings

## Building

```sh
cargo run
cargo run --features demo                                            # fake data, no account
cargo run --no-default-features --features interpreted,video,matrix  # if you want to edit the UI without rebuilding
just e2e                                                             # end-to-end tests against the demo, headless
```

The first build downloads the emoji font from [u2dm/twemoji](https://github.com/u2dm/twemoji). Run `just` for shortcuts.

## License

AGPL-3.0-or-later. Third-party assets: [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).
