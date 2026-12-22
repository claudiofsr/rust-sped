#!/usr/bin/env python3
import csv
import re
from collections import Counter, defaultdict
from pathlib import Path

f_antes = Path("novo/Info do Contribuinte EFD Contribuicoes--copia.csv")
f_depois = Path("novo/Info do Contribuinte EFD Contribuicoes.csv")


def norm_efd(texto: str) -> str:
    return re.sub(r" {2,}", " ", texto.strip())


def decodificar_linha(raw: bytes) -> str:
    raw = raw.rstrip(b"\r\n")
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return raw.decode("cp1252", errors="replace")


def ler_linhas_efd(caminho: Path, numeros: set[int]) -> dict[int, str]:
    alvo = max(numeros)
    resultado = {}
    with caminho.open("rb") as fh:
        for n, raw in enumerate(fh, start=1):
            if n in numeros:
                resultado[n] = decodificar_linha(raw)
            if n >= alvo:
                break
    return resultado


with f_antes.open(newline="", encoding="utf-8") as fh1, f_depois.open(newline="", encoding="utf-8") as fh2:
    r1 = csv.reader(fh1, delimiter="|")
    r2 = csv.reader(fh2, delimiter="|")
    hdr = next(r1)
    hdr2 = next(r2)
    assert hdr == hdr2, "Cabeçalhos diferem!"

    idx_arq = hdr.index("Arquivo da EFD Contribuições")
    idx_lin = hdr.index("Nº da Linha da EFD")
    idx_reg = hdr.index("Registro")
    idx_num_doc = hdr.index("Nº do Documento Fiscal")
    idx_descr = hdr.index("Descrição do Item")
    idx_compl = hdr.index("Informação Complementar do Documento Fiscal")

    mapa_campo_efd = {
        idx_compl: {"M505": 10, "F500": 16, "F510": 16, "F525": 10, "F550": 16, "F560": 16, "F200": 22, "I100": 12, "C175": 18},
        idx_num_doc: {"F525": 5},
        idx_descr: {"F120": 18, "F130": 21, "F150": 13},
    }

    mudancas = []
    por_arquivo = defaultdict(set)
    resumo = Counter()

    for nr, (a, b) in enumerate(zip(r1, r2), start=2):
        if a != b:
            arq = b[idx_arq]
            lin = int(b[idx_lin])
            reg = b[idx_reg]
            diffs = [(i, hdr[i], a[i], b[i]) for i in range(len(hdr)) if a[i] != b[i]]
            mudancas.append((nr, arq, lin, reg, diffs))
            por_arquivo[arq].add(lin)
            for i, nome, _, _ in diffs:
                resumo[(reg, i + 1, nome)] += 1

efd_cache = {arq: ler_linhas_efd(Path(arq), lins) for arq, lins in por_arquivo.items()}

conferem = 0
divergem = []

for nr, arq, lin, reg, diffs in mudancas:
    raw = efd_cache[arq][lin]
    campos = [c.strip() for c in raw.split("|")]
    for i, nome, antes, depois in diffs:
        efd_idx = mapa_campo_efd.get(i, {}).get(reg)
        esperado = norm_efd(campos[efd_idx]) if efd_idx is not None and efd_idx < len(campos) else None
        if esperado == depois:
            conferem += 1
        else:
            divergem.append((nr, arq, lin, reg, nome, antes, depois, esperado, raw))

print(f"Total de linhas alteradas no CSV: {len(mudancas)}")
print("\nResumo por (Registro, Coluna):")
for (reg, col, nome), qtd in sorted(resumo.items()):
    print(f"  {qtd:6d} x {reg:<4} -> Col {col:2d} ({nome})")

print(f"\nAuditoria contra EFDs fonte: {conferem} campo(s) conferem 100% | {len(divergem)} divergência(s)")

print("\nPrimeiros 10 exemplos auditados com linha bruta da EFD:")
for nr, arq, lin, reg, diffs in mudancas[:10]:
    raw = efd_cache[arq][lin]
    print(f"\nCSV L{nr} | {arq}:{lin} [{reg}]")
    for _, nome, antes, depois in diffs:
        print(f"  {nome}: {antes!r} -> {depois!r}")
    print(f"  EFD raw: {raw}")

if divergem:
    print("\nPrimeiras divergências inesperadas:")
    for item in divergem[:5]:
        print(" ", item)
