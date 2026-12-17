"""Build from the locked sources and reject embedded local build paths."""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target" / "package"


def build_roots():
    home = Path.home()
    cargo = Path(os.environ.get("CARGO_HOME", home / ".cargo")).resolve()
    toolchain = Path(subprocess.check_output(["rustc", "--print", "sysroot"],
                                             text=True).strip())
    # rustc uses the last matching prefix. Prefer specific roots over the home.
    return [(home, "/home/builder"), (cargo, "/cargo"), (toolchain, "/rust"),
            (ROOT, "/desknest")]


def check_paths(executable, roots):
    data = executable.read_bytes().lower()
    for directory, _ in roots:
        for spelling in (str(directory), directory.as_posix()):
            for encoding in ("utf-8", "utf-16-le"):
                if spelling.encode(encoding).lower() in data:
                    raise RuntimeError("Local build path in executable. Do not distribute.")


def main():
    roots = build_roots()
    env = os.environ.copy()
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    args = flags.split("\x1f") if flags else env.get("RUSTFLAGS", "").split()
    args.extend(f"--remap-path-prefix={path}={alias}" for path, alias in roots)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(args)
    subprocess.run(["cargo", "build", "--locked", "--release", "--target-dir", TARGET],
                   cwd=ROOT, env=env, check=True)
    check_paths(TARGET / "release" / "desknest.exe", roots)


if __name__ == "__main__":
    main()
