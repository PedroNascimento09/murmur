# Docs site

This repo keeps docs in `docs/`. `.github/workflows/pages.yml` builds and deploys them with GitHub Pages on every push to `main` that changes `docs/`.

One manual step: in the repo Settings, go to Pages and choose "GitHub Actions" as the source. Then set the repo About URL to the published URL.

`docs/index.html` is the home page: a standalone storytelling page with its own embedded CSS and JS and no external requests. `docs/_config.yml` sets the theme for the other `.md` pages. Add new docs links to the final chapter of `docs/index.html` so they are reachable.
