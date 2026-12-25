# Packaging

`install.ps1` is the one-line installer. It downloads the latest
release from GitHub, checks the SHA-256 against `SHA256SUMS.txt`
from the same release, and only then runs the installer:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/install.ps1
```

`winget/murmur.yaml` and `scoop/murmur.json` are templates. Before
submitting either one, replace the `TODO` values with the version,
URL and hash of a real release. The hash comes from the release
`SHA256SUMS.txt` line for `Murmur-Windows-Setup.exe`.

- winget: open a PR at https://github.com/microsoft/winget-pkgs
  with the filled manifest.
- scoop: add `scoop/murmur.json` to a bucket repository, for
  example https://github.com/ScoopInstaller/Main.
