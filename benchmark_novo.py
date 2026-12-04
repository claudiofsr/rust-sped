#!/usr/bin/env python3
"""Compara tempo, pico de RAM e saídas de duas versões do efd-contribuicoes (Linux).

Uso:
  ./benchmark_novo.py build antes
  ./fix03.py
  ./benchmark_novo.py build depois
  ./benchmark_novo.py compare antes depois --data ~/sped -- -r 1 12 -p
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import zipfile
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BENCH = ROOT / ".bench"
APP = "efd-contribuicoes"
SPED_NAME = re.compile(r"piscofins_\d\d.*_\d\d.*\.txt", re.IGNORECASE)
# Linhas do resumo que mudam a cada execução.
VOLATILE = ("Data Local:", "Tempo de Execução")


def fail(message: str) -> None:
    sys.exit(f"Erro: {message}")


def prepare_bench_dir() -> None:
    BENCH.mkdir(exist_ok=True)
    (BENCH / ".gitignore").write_text("*\n", encoding="utf-8")


def binary(label: str) -> Path:
    return BENCH / "bin" / label / APP


def build(label: str) -> None:
    """Compila em release e guarda uma cópia do executável com o rótulo dado."""
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    metadata = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    )
    source = Path(json.loads(metadata.stdout)["target_directory"]) / "release" / APP
    prepare_bench_dir()
    binary(label).parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, binary(label))
    print(f"Guardado: {binary(label)}")


def find_data(data: Path) -> list[Path]:
    files = sorted(
        path for path in data.rglob("*")
        if SPED_NAME.fullmatch(path.name)
        and path.is_file()
        and not {"novo", ".bench"} & set(path.relative_to(data).parts)
    )
    if not files:
        fail(f"nenhum arquivo PISCOFINS_*.txt em {data}")
    return files


def digest(path: Path) -> str:
    """Hash do conteúdo, ignorando apenas carimbos de data e de tempo."""
    sha = hashlib.sha256()
    if path.suffix == ".xlsx":
        with zipfile.ZipFile(path) as archive:
            for name in sorted(archive.namelist()):
                if name != "docProps/core.xml":  # data de criação
                    sha.update(name.encode())
                    with archive.open(name) as entry:
                        while block := entry.read(1 << 20):
                            sha.update(block)
    else:
        summary = path.name.endswith("-output.txt")
        with path.open("rb") as stream:
            for line in stream:
                if not (summary and line.decode(errors="replace").startswith(VOLATILE)):
                    sha.update(line)
    return sha.hexdigest()


def outputs(work: Path) -> dict[str, str]:
    candidates = [*work.glob("*-output.txt"), *(work / "novo").rglob("*")]
    # Os checkpoints .agg são intermediários, sem ordem estável.
    return {
        str(path.relative_to(work)): digest(path)
        for path in sorted(candidates)
        if path.is_file() and path.suffix in {".csv", ".txt", ".xlsx"}
    }


def measure(exe: Path, data: Path, files: list[Path], args: list[str]) -> dict:
    """Executa em um diretório limpo, com links para os dados originais."""
    # Em disco, e não em /tmp, que pode residir na RAM (tmpfs).
    with tempfile.TemporaryDirectory(dir=BENCH, prefix="work-") as tmp:
        work = Path(tmp)
        for source in files:
            link = work / source.relative_to(data)
            link.parent.mkdir(parents=True, exist_ok=True)
            link.symlink_to(source)

        with tempfile.TemporaryFile() as errors:
            start = time.perf_counter()
            process = subprocess.Popen(
                [exe, *args], cwd=work, stdout=subprocess.DEVNULL, stderr=errors
            )
            _, status, usage = os.wait4(process.pid, 0)
            wall = time.perf_counter() - start
            process.returncode = os.waitstatus_to_exitcode(status)
            if process.returncode != 0:
                errors.seek(0)
                fail(f"{exe} terminou com código {process.returncode}:\n"
                     f"{errors.read().decode(errors='replace')[-2000:]}")

        return {
            "tempo (s)": wall,
            "CPU (s)": usage.ru_utime + usage.ru_stime,
            "pico de RAM (MiB)": usage.ru_maxrss / 1024,  # KiB no Linux
            "outputs": outputs(work),
        }


def report(labels: list[str], runs: dict[str, list[dict]]) -> None:
    before, after = labels
    print(f"\n{'métrica (mediana [mín-máx])':30}{before:>28}{after:>28}{'variação':>11}")
    for metric in ("tempo (s)", "CPU (s)", "pico de RAM (MiB)"):
        series = [[run[metric] for run in runs[label]] for label in labels]
        cells = [f"{statistics.median(s):.2f} [{min(s):.2f}-{max(s):.2f}]" for s in series]
        base, new = (statistics.median(s) for s in series)
        change = f"{(new - base) / base:+.1%}" if base else "-"
        overlap = max(map(min, series)) <= min(map(max, series))
        note = "  (ruído?)" if overlap else ""
        print(f"{metric:30}{cells[0]:>28}{cells[1]:>28}{change:>11}{note}")


def check_outputs(labels: list[str], runs: dict[str, list[dict]]) -> bool:
    ok = True
    for label in labels:
        first = runs[label][0]["outputs"]
        if not first:
            print(f"\n'{label}' não gerou arquivos para comparar.")
            ok = False
        if any(run["outputs"] != first for run in runs[label]):
            print(f"\n'{label}' gera saídas diferentes entre execuções.")
            ok = False
    base, new = (runs[label][0]["outputs"] for label in labels)
    different = sorted(k for k in base.keys() | new.keys() if base.get(k) != new.get(k))
    if different:
        print("\nSAÍDAS DIFERENTES:", *different, sep="\n  ")
        return False
    if ok:
        print(f"\nSaídas equivalentes: {len(base)} arquivo(s).")
    return ok


def compare(options: argparse.Namespace, program_args: list[str]) -> None:
    labels = [options.before, options.after]
    if labels[0] == labels[1]:
        fail("informe dois rótulos diferentes")
    for label in labels:
        if not binary(label).is_file():
            fail(f"execute antes: ./{Path(__file__).name} build {label}")

    data = options.data.expanduser().resolve()
    files = find_data(data)
    if not program_args:
        interval = ["1", str(len(files))] if len(files) > 1 else ["1"]
        program_args = ["-r", *interval, "-p"]
    size = sum(f.stat().st_size for f in files) / 2**20
    print(f"{len(files)} arquivo(s), {size:.1f} MiB; argumentos: {' '.join(program_args)}")

    prepare_bench_dir()
    runs: dict[str, list[dict]] = {label: [] for label in labels}
    for round_ in range(options.runs + 1):  # a rodada 0 apenas aquece o cache
        # Alterna a ordem para diluir variações da máquina.
        for label in labels if round_ % 2 else labels[::-1]:
            result = measure(binary(label), data, files, program_args)
            print(f"  rodada {round_} {label}: {result['tempo (s)']:.2f} s, "
                  f"{result['pico de RAM (MiB)']:.0f} MiB")
            if round_:
                runs[label].append(result)

    report(labels, runs)
    equivalent = check_outputs(labels, runs)

    saved = BENCH / f"resultado-{datetime.now():%Y%m%d-%H%M%S}.json"
    saved.write_text(json.dumps(
        {"args": program_args, "files": len(files), "MiB": size, "runs": runs}, indent=2
    ), encoding="utf-8")
    print(f"Detalhes: {saved}")
    if not equivalent:
        sys.exit(1)


def main() -> None:
    argv = sys.argv[1:]
    split = argv.index("--") if "--" in argv else len(argv)

    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build", help="compila e guarda o executável").add_argument("label")
    cmp = commands.add_parser("compare", help="compara dois executáveis guardados")
    cmp.add_argument("before")
    cmp.add_argument("after")
    cmp.add_argument("--data", type=Path, required=True, help="diretório dos arquivos SPED")
    cmp.add_argument("-n", "--runs", type=int, default=5, help="rodadas medidas (padrão: 5)")
    options = parser.parse_args(argv[:split])

    if options.command == "build":
        build(options.label)
    elif options.runs < 1:
        fail("--runs deve ser pelo menos 1")
    else:
        compare(options, argv[split + 1:])


if __name__ == "__main__":
    main()
