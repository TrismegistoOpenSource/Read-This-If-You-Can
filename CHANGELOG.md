# Changelog

## [0.2.1] - 2026-12-10

### Added
- **`rtiyc-contesto --riduci`**: shrinks an existing context file by dropping pairs and longer sequences seen fewer than N times (`--minimo N`, `--minimo-lungo M`); without `--uscita` it only prints how many entries remain per length.
- **`rtiyc-contesto --minimo N`**: sets the minimum count when a context is built (default 10).
- **`rtiyc-lessico --con-bigrammi`**: bigrams are now written only when asked for.

### Changed
- **Lighter correction package**: `lessico.txt` ships without the bigram section (30.8 MB instead of 54.5) and `contesto.bin` keeps only pairs and sequences seen at least 20 times (41.6 MB instead of 282). Same errors as before in the measured test sets.

[0.2.1]: https://github.com/TrismegistoOpenSource/Read-This-If-You-Can/releases/tag/v0.2.1
