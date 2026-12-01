# Overnet

Overnet is a Rust workspace.

## Development

Install [Nix](https://nixos.org/) and [direnv](https://direnv.net/), then run
`direnv allow` from the repository root to load the Rust development toolchain.
Alternatively, enter the shell with `nix develop`.

Run `nix flake check` to run the configured checks and `nix fmt` to format
supported files.
