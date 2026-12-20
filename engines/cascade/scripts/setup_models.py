# SPDX-License-Identifier: AGPL-3.0-only

import argparse

from setup_data import *
from setup_fetch import *
from setup_install import *

MOONSHINE_NAMES = ("moonshine-base", "moonshine-tiny")
TORCH_NAMES = ("whisper-torch-large-v3-turbo", "whisper-torch-large-v3")
WHISPER_MODELS = tuple(
    f"whisper-{size}" for size in ("tiny", "base", "small", "medium", "large-v2", "large-v3", "large-v3-turbo", "distil-large-v3")
)
UNITS = (
    "parakeet",
    "parakeet-v2",
    "moonshine-base",
    "moonshine-tiny",
    "sensevoice",
    *TORCH_NAMES,
    "whisperx",
    "whispercpp",
    "sherpa-whisper-tiny",
    *WHISPER_MODELS,
)


def install_unit(unit: str) -> None:
    if unit == "parakeet":
        install_parakeet()
    elif unit == "parakeet-v2":
        install_parakeet_v2()
    elif unit in MOONSHINE_NAMES:
        install_moonshine(unit.split("-", 1)[1])
    elif unit == "sensevoice":
        install_sensevoice()
    elif unit in TORCH_NAMES:
        install_torch_whisper(unit.split("-", 2)[2])
    elif unit == "whisperx":
        install_whisperx()
    elif unit == "whispercpp":
        install_whispercpp()
    elif unit == "sherpa-whisper-tiny":
        install_sherpa_whisper()
    elif unit.startswith("whisper-"):
        warm_whisper(unit.split("-", 1)[1])
    else:
        raise SystemExit(f"unknown model {unit}, expected one of {', '.join(UNITS)}")


def main(argv=None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stt", choices=["parakeet", "whisper", "both"], default="parakeet")
    parser.add_argument(
        "--whisper",
        choices=[
            "tiny",
            "base",
            "small",
            "medium",
            "large-v2",
            "large-v3",
            "large-v3-turbo",
            "distil-large-v3",
        ],
        default="base",
    )
    parser.add_argument("--only", nargs="+", choices=list(UNITS), default=None)
    args = parser.parse_args(argv)

    if args.only:
        for unit in args.only:
            install_unit(unit)
        return 0
    if args.stt in ("parakeet", "both"):
        install_parakeet()
    if args.stt in ("whisper", "both"):
        warm_whisper(args.whisper)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
