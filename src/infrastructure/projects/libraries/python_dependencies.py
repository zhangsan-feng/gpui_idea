import importlib.metadata as metadata
import json
from pathlib import Path
import re


def distribution_name(requirement):
    match = re.match(r"\s*([A-Za-z0-9][A-Za-z0-9_.-]*)", requirement)
    return match.group(1) if match else None


def requirements(path, visited):
    path = path.resolve()
    if path in visited or not path.is_file():
        return []
    visited.add(path)
    names = []
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        line = line.strip()
        if line.startswith(("-r ", "--requirement ")):
            names.extend(requirements(path.parent / line.split(maxsplit=1)[1], visited))
        elif line and not line.startswith(("-", "#")):
            names.append(line)
    return names


pending = requirements(Path("requirements.txt"), set())
if Path("pyproject.toml").is_file() or Path("Pipfile").is_file():
    import tomllib

    if Path("pyproject.toml").is_file():
        with open("pyproject.toml", "rb") as manifest:
            project = tomllib.load(manifest)
        pending.extend(project.get("project", {}).get("dependencies", []))
        poetry = project.get("tool", {}).get("poetry", {})
        pending.extend(name for name in poetry.get("dependencies", {}) if name.lower() != "python")
    if Path("Pipfile").is_file():
        with open("Pipfile", "rb") as manifest:
            pending.extend(tomllib.load(manifest).get("packages", {}))

resolved = set()
paths = []
while pending:
    name = distribution_name(pending.pop())
    if not name:
        continue
    key = re.sub(r"[-_.]+", "-", name).lower()
    if key in resolved:
        continue
    resolved.add(key)
    try:
        package = metadata.distribution(name)
    except metadata.PackageNotFoundError:
        continue
    pending.extend(package.requires or ())
    modules = set((package.read_text("top_level.txt") or "").splitlines())
    if not modules:
        for file in package.files or ():
            if not file.parts or file.parts[0] in ("..", "."):
                continue
            if file.suffix == ".py" and not file.parts[0].endswith((".dist-info", ".data")):
                modules.add(file.parts[0])
    for module in sorted(modules):
        if not re.fullmatch(r"[\w.]+", module) or module in (".", ".."):
            continue
        location = Path(package.locate_file(module))
        if not location.exists():
            location = location.with_suffix(".py")
        if location.is_dir() or location.is_file():
            label = f"{name} {package.version}"
            if len(modules) > 1:
                label += f" · {module}"
            paths.append((label, str(location.resolve())))
print(json.dumps(paths))
