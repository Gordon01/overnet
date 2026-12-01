# Development workflow

1. Run `nix flake check` before starting work and again after making changes.
2. Nix excludes untracked files. Stage only new files required by a build or
   check before Nix verification; do not stage unrelated changes.
3. Use the Nix development shell for the Rust toolchain.
4. Write Nix files as flake-parts modules.

# Documentation

- Keep documentation concise and useful; prefer one-line rustdoc where
  sufficient.
- Put API behavior and examples in rustdoc rather than duplicating README
  explanations.

# References

- [Google Rust style guide](https://google.github.io/styleguide/rustguide.html)
- [Rust API guidelines](https://rust-lang.github.io/api-guidelines/about.html)
- [Error handling in Rust](https://mmapped.blog/posts/12-rust-error-handling)
- [treefmt-nix](https://github.com/numtide/treefmt-nix)
- [flake-parts](https://flake.parts/options/flake-parts.html)
