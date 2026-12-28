"""Verify exact source snapshots. --update refreshes the named crates."""
from pathlib import Path
import argparse

base = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--update", action="store_true")
args = parser.parse_args()


def paths(root):
    result = {Path("Cargo.lock"), Path("Cargo.toml")}
    if (root / "LICENSE").exists():
        result.add(Path("LICENSE"))
    for subdir in ("src", "tests"):
        for path in (root / subdir).rglob("*"):
            if path.is_file():
                result.add(path.relative_to(root))
    return result


for name in ("RNextCore", "RNextIO", "RMojo-Memory"):
    src, dst = base.parent / name, base / "vendor" / name
    files = paths(src)
    extra = paths(dst) - files
    if extra:
        raise SystemExit(f"Review stale bundled files in {dst}: {extra}")
    for relative in sorted(files):
        target = dst / relative
        if not target.resolve().is_relative_to(base):
            raise SystemExit(f"Invalid destination {target}")
        data = (src / relative).read_bytes()
        if args.update:
            target.parent.mkdir(exist_ok=True, parents=True)
            target.write_bytes(data)
        if target.read_bytes() != data:
            raise SystemExit(f"Source mismatch: {target}")
    print(f"{name}: {len(files)} files matched")
