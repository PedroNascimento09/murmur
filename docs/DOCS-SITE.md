# Docs site

This repo keeps docs in `docs/`. `.github/workflows/pages.yml` builds and deploys them with GitHub Pages on every push to `main` that changes `docs/`.

One manual step: in the repo Settings, go to Pages and choose "GitHub Actions" as the source. Then set the repo About URL to the published URL.

`docs/index.md` is the home page and `docs/_config.yml` sets the theme. Add new docs to `docs/index.md` so they are reachable.
