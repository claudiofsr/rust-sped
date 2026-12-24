#!/usr/bin/env python3
"""
Audita os nomes de participantes gravados em
`novo/Info do Contribuinte EFD Contribuicoes.csv` comparando-os com a fonte da
verdade (`PISCOFINS*.txt`) segundo as regras reais do projeto:

1. Leitura e Parse (`analyze_one.rs`, `parser.rs`, `traits.rs`):
   - Quebra de linhas exclusivamente por `b'\\n'` (sem quebrar em `\\r` isolado).
   - Decodificação linha a linha: UTF-8 com fallback para cp1252.
   - Cada campo sofre `strip()` e colapso de múltiplos espaços ASCII (`"  "` -> `" "`).
2. Consolidação (`sped_context.rs::consolidar_nomes_mais_frequentes`):
   - Cada 0150 (ordenado por COD_PART) com NOME não vazio após normalização
     (apenas alfanuméricos em maiúsculas) vota no CNPJ completo (14 chars) +
     CNPJ base (8 chars), ou no CPF (11 chars).
   - Vence o mais frequente; em empate, o menor em ordem alfanumérica.
   - A grafia devolvida é a do primeiro COD_PART do grupo vencedor.
3. Aplicação no documento (`extractor.rs::apply_participant_info`):
   - Registros com COD_PART (`A100->A170`, `C100->C170/C175`, `C395->C396`,
     `C500->C501/C505`, `D100->D101/D105`, `D500->D501/D505`, `F100`):
     usam `0150.nome` quando declarado; só consultam `consolidar_nomes_mais_frequentes`
     quando `0150.nome` está ausente.
   - Registros com documento direto (`C191`, `C195`, `F200`, `F525`):
     consultam sempre `consolidar_nomes_mais_frequentes` (CNPJ -> CNPJ base, ou CPF).
"""

from __future__ import annotations

import argparse
import csv
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

ESPACOS_DUPLOS_RE = re.compile(r" {2,}")

# Registros que usam `get_part_override` (`Participante::Documento`) no `extractor.rs`.
REGISTROS_DOC_DIRETO = {"C191", "C195", "F200", "F525"}


@dataclass(frozen=True)
class Registro0150:
    cod_part: str
    nome: str | None
    cnpj: str | None
    cpf: str | None


@dataclass(frozen=True)
class Voto:
    documento: str
    nome_normalizado: str
    ordem_cadastro: int
    cod_part: str
    nome_original: str


@dataclass
class ResultadoDocumento:
    documento: str
    nome_eleito: str
    nome_normalizado: str
    total_votos_vencedor: int
    houve_empate: bool
    candidatos: list[tuple[str, int, str]]  # (nome_normalizado, votos, primeira_grafia)


@dataclass
class DadosSped:
    participantes: dict[str, Registro0150]
    consolidados: dict[str, ResultadoDocumento]
    cod_part_por_linha: dict[int, str]
    reg_por_linha: dict[int, str]


def colapsar_espacos(texto: str) -> str:
    if "  " not in texto:
        return texto
    return ESPACOS_DUPLOS_RE.sub(" ", texto)


def campo_sped_arc(campos: list[str], idx: int) -> str | None:
    if idx >= len(campos):
        return None
    val = colapsar_espacos(campos[idx].strip())
    return val if val else None


def limpar_doc(valor: str | None) -> str:
    if not valor:
        return ""
    return "".join(ch.upper() for ch in valor if ch.isalnum())


def extrair_cnpj(valor: str | None) -> str | None:
    doc = limpar_doc(valor)
    return doc if len(doc) == 14 and doc[-2:].isdigit() else None


def extrair_cpf(valor: str | None) -> str | None:
    doc = limpar_doc(valor)
    return doc if len(doc) == 11 and doc.isdigit() else None


def normalizar_nome(nome: str) -> str:
    return "".join(ch.upper() for ch in nome if ch.isalnum())


def ler_linhas_sped(caminho: Path) -> list[str]:
    """Espelha `analyze_one.rs`: quebra apenas em `b'\\n'` e decodifica linha a linha."""
    bruto = caminho.read_bytes()
    linhas_bytes = bruto.split(b"\n")
    if linhas_bytes and linhas_bytes[-1] == b"":
        linhas_bytes.pop()

    linhas: list[str] = []
    for i, linha_bytes in enumerate(linhas_bytes):
        if i == 0 and linha_bytes.startswith(b"\xef\xbb\xbf"):
            linha_bytes = linha_bytes[3:]
        try:
            linhas.append(linha_bytes.decode("utf-8"))
        except UnicodeDecodeError:
            linhas.append(linha_bytes.decode("cp1252", errors="replace"))
    return linhas


def consolidar_nomes_mais_frequentes(
    participantes: dict[str, Registro0150],
) -> dict[str, ResultadoDocumento]:
    votos: list[Voto] = []

    for ordem_cadastro, cod_part in enumerate(sorted(participantes)):
        reg = participantes[cod_part]
        if not reg.nome:
            continue

        nome_normalizado = normalizar_nome(reg.nome)
        if not nome_normalizado:
            continue

        cnpj = extrair_cnpj(reg.cnpj)
        cpf = extrair_cpf(reg.cpf)

        documentos: list[str] = []
        if cnpj is not None:
            documentos.append(cnpj)
            documentos.append(cnpj[:8])
        if cpf is not None:
            documentos.append(cpf)

        for documento in documentos:
            votos.append(
                Voto(
                    documento=documento,
                    nome_normalizado=nome_normalizado,
                    ordem_cadastro=ordem_cadastro,
                    cod_part=cod_part,
                    nome_original=reg.nome,
                )
            )

    votos.sort(key=lambda v: (v.documento, v.nome_normalizado, v.ordem_cadastro))

    por_documento: dict[str, list[Voto]] = defaultdict(list)
    for voto in votos:
        por_documento[voto.documento].append(voto)

    resultados: dict[str, ResultadoDocumento] = {}
    for documento, votos_doc in por_documento.items():
        grupos: dict[str, list[Voto]] = {}
        for voto in votos_doc:
            grupos.setdefault(voto.nome_normalizado, []).append(voto)

        candidatos = [
            (norm, len(grupo), grupo[0].nome_original) for norm, grupo in grupos.items()
        ]
        vencedor_norm, vencedor_votos, vencedor_nome = min(
            candidatos, key=lambda c: (-c[1], c[0])
        )
        qtd_empatados = sum(1 for _, qtd, _ in candidatos if qtd == vencedor_votos)

        resultados[documento] = ResultadoDocumento(
            documento=documento,
            nome_eleito=vencedor_nome,
            nome_normalizado=vencedor_norm,
            total_votos_vencedor=vencedor_votos,
            houve_empate=qtd_empatados > 1,
            candidatos=candidatos,
        )

    return resultados


def carregar_sped(caminho_sped: Path) -> DadosSped:
    participantes: dict[str, Registro0150] = {}
    cod_part_por_linha: dict[int, str] = {}
    reg_por_linha: dict[int, str] = {}

    cod_part_a100: str | None = None
    cod_part_c100: str | None = None
    cod_part_c395: str | None = None
    cod_part_c500: str | None = None
    cod_part_d100: str | None = None
    cod_part_d500: str | None = None

    for num_linha, linha in enumerate(ler_linhas_sped(caminho_sped), start=1):
        linha_trim = linha.strip()
        if not linha_trim.startswith("|"):
            continue

        campos = linha_trim.split("|")
        if len(campos) < 4:
            continue

        reg = campos[1].strip().upper()
        reg_por_linha[num_linha] = reg

        if reg == "0150":
            cod_part = campo_sped_arc(campos, 2)
            if cod_part:
                participantes[cod_part] = Registro0150(
                    cod_part=cod_part,
                    nome=campo_sped_arc(campos, 3),
                    cnpj=campo_sped_arc(campos, 5),
                    cpf=campo_sped_arc(campos, 6),
                )
        elif reg == "A010":
            cod_part_a100 = None
        elif reg == "A100":
            cod_part_a100 = campo_sped_arc(campos, 4)
        elif reg == "A170":
            if cod_part_a100:
                cod_part_por_linha[num_linha] = cod_part_a100
        elif reg == "C010":
            cod_part_c100 = None
            cod_part_c395 = None
            cod_part_c500 = None
        elif reg == "C100":
            cod_part_c100 = campo_sped_arc(campos, 4)
        elif reg in ("C170", "C175"):
            if cod_part_c100:
                cod_part_por_linha[num_linha] = cod_part_c100
        elif reg == "C395":
            cod_part_c395 = campo_sped_arc(campos, 3)
        elif reg == "C396":
            if cod_part_c395:
                cod_part_por_linha[num_linha] = cod_part_c395
        elif reg == "C500":
            cod_part_c500 = campo_sped_arc(campos, 2)
        elif reg in ("C501", "C505"):
            if cod_part_c500:
                cod_part_por_linha[num_linha] = cod_part_c500
        elif reg == "D010":
            cod_part_d100 = None
            cod_part_d500 = None
        elif reg == "D100":
            cod_part_d100 = campo_sped_arc(campos, 4)
        elif reg in ("D101", "D105"):
            if cod_part_d100:
                cod_part_por_linha[num_linha] = cod_part_d100
        elif reg == "D500":
            cod_part_d500 = campo_sped_arc(campos, 4)
        elif reg in ("D501", "D505"):
            if cod_part_d500:
                cod_part_por_linha[num_linha] = cod_part_d500
        elif reg == "F100":
            if cod_part := campo_sped_arc(campos, 3):
                cod_part_por_linha[num_linha] = cod_part
        elif reg == "9999":
            break

    consolidados = consolidar_nomes_mais_frequentes(participantes)
    return DadosSped(
        participantes=participantes,
        consolidados=consolidados,
        cod_part_por_linha=cod_part_por_linha,
        reg_por_linha=reg_por_linha,
    )


def obter_esperado_por_doc(
    consolidados: dict[str, ResultadoDocumento],
    cnpj: str | None,
    cpf: str | None,
) -> tuple[ResultadoDocumento | None, str]:
    if cnpj is not None:
        if cnpj in consolidados:
            return consolidados[cnpj], "cnpj_exato"
        base = cnpj[:8]
        if base in consolidados:
            return consolidados[base], "cnpj_base"
        return None, "sem_consenso_cnpj"

    if cpf is not None:
        if cpf in consolidados:
            return consolidados[cpf], "cpf_exato"
        return None, "sem_consenso_cpf"

    return None, "sem_doc"


def detectar_indices_colunas(
    primeira_linha: list[str],
    args: argparse.Namespace,
) -> tuple[bool, dict[str, int]]:
    padrao = {
        "arquivo": args.col_arquivo,
        "linha_efd": args.col_linha_efd,
        "registro": args.col_registro,
        "cnpj": args.col_cnpj,
        "cpf": args.col_cpf,
        "nome": args.col_nome,
    }
    if primeira_linha and primeira_linha[0].strip().isdigit():
        return False, padrao

    norm = [c.strip().lower() for c in primeira_linha]

    def achar_exato(nome: str, fallback: int) -> int:
        for idx, col in enumerate(norm):
            if col == nome:
                return idx
        return fallback

    return True, {
        "arquivo": achar_exato("arquivo da efd contribuições", padrao["arquivo"]),
        "linha_efd": achar_exato("nº da linha da efd", padrao["linha_efd"]),
        "registro": achar_exato("registro", padrao["registro"]),
        "cnpj": achar_exato("cnpj do participante", padrao["cnpj"]),
        "cpf": achar_exato("cpf do participante", padrao["cpf"]),
        "nome": achar_exato("nome do participante", padrao["nome"]),
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Valida nomes de participantes do CSV contra os registros 0150 dos SPEDs."
    )
    parser.add_argument(
        "--csv",
        type=Path,
        default=Path("novo/Info do Contribuinte EFD Contribuicoes.csv"),
        help="Caminho do CSV gerado (padrão: novo/Info do Contribuinte EFD Contribuicoes.csv)",
    )
    parser.add_argument(
        "--sped-dir",
        type=Path,
        default=Path("."),
        help="Diretório contendo os arquivos PISCOFINS*.txt (padrão: .)",
    )
    parser.add_argument("--col-arquivo", type=int, default=1)
    parser.add_argument("--col-linha-efd", type=int, default=2)
    parser.add_argument("--col-registro", type=int, default=13)
    parser.add_argument("--col-cnpj", type=int, default=17)
    parser.add_argument("--col-cpf", type=int, default=18)
    parser.add_argument("--col-nome", type=int, default=19)
    parser.add_argument(
        "--max-exemplos",
        type=int,
        default=25,
        help="Quantidade máxima de divergências/empates detalhados no relatório (padrão: 25)",
    )
    parser.add_argument(
        "--mostrar-empates",
        action="store_true",
        help="Exibe casos em que o nome eleito por consenso veio de empate no 0150.",
    )
    args = parser.parse_args()

    if not args.csv.is_file():
        print(f"ERRO: arquivo CSV não encontrado: {args.csv}", file=sys.stderr)
        return 1

    if not args.sped_dir.is_dir():
        print(f"ERRO: diretório SPED não encontrado: {args.sped_dir}", file=sys.stderr)
        return 1

    speds_disponiveis = {
        p.name: p for p in sorted(args.sped_dir.glob("PISCOFINS*.txt")) if p.is_file()
    }
    if not speds_disponiveis:
        print(
            f"ERRO: nenhum arquivo PISCOFINS*.txt encontrado em {args.sped_dir}",
            file=sys.stderr,
        )
        return 1

    cache_sped: dict[str, DadosSped] = {}
    speds_ausentes: set[str] = set()

    total_linhas_csv = 0
    linhas_malformadas = 0
    linhas_ok = 0
    linhas_ok_por_origem: dict[str, int] = defaultdict(int)
    linhas_ok_com_empate = 0

    # valor: lista de (num_linha_csv, registro_csv, num_linha_efd)
    divergencias: dict[
        tuple[str, str, str, str, str, str], list[tuple[int, str, int | None]]
    ] = defaultdict(list)
    empates_validados: dict[tuple[str, str, str, str, str], int] = defaultdict(int)

    with args.csv.open("r", encoding="utf-8-sig", newline="") as f:
        leitor = csv.reader(f, delimiter="|", quotechar='"')
        try:
            primeira = next(leitor)
        except StopIteration:
            print(f"ERRO: CSV vazio: {args.csv}", file=sys.stderr)
            return 1

        tem_cabecalho, cols = detectar_indices_colunas(primeira, args)
        linhas_iter = leitor if tem_cabecalho else [primeira, *leitor]
        indice_max_col = max(cols.values())

        for num_linha_csv, row in enumerate(
            linhas_iter, start=2 if tem_cabecalho else 1
        ):
            total_linhas_csv += 1
            if len(row) <= indice_max_col:
                linhas_malformadas += 1
                continue

            nome_arquivo = Path(row[cols["arquivo"]].strip()).name
            if nome_arquivo not in cache_sped:
                caminho_sped = speds_disponiveis.get(nome_arquivo)
                if caminho_sped is None:
                    speds_ausentes.add(nome_arquivo)
                    continue
                cache_sped[nome_arquivo] = carregar_sped(caminho_sped)

            dados_sped = cache_sped[nome_arquivo]
            registro = row[cols["registro"]].strip().upper()
            num_linha_efd_str = row[cols["linha_efd"]].strip()
            num_linha_efd = (
                int(num_linha_efd_str) if num_linha_efd_str.isdigit() else None
            )

            cnpj_csv = extrair_cnpj(row[cols["cnpj"]])
            cpf_csv = extrair_cpf(row[cols["cpf"]])
            nome_csv = row[cols["nome"]]

            res_consolidado: ResultadoDocumento | None = None

            if registro in REGISTROS_DOC_DIRETO:
                res_consolidado, sub_origem = obter_esperado_por_doc(
                    dados_sped.consolidados, cnpj_csv, cpf_csv
                )
                origem = f"doc_direto:{sub_origem}"
                nome_esperado = res_consolidado.nome_eleito if res_consolidado else ""
                tipo_doc = "CNPJ" if cnpj_csv else ("CPF" if cpf_csv else "SEM_DOC")
                doc_chave = cnpj_csv or cpf_csv or "-"
            elif (
                num_linha_efd is not None
                and num_linha_efd in dados_sped.cod_part_por_linha
            ):
                cod_part = dados_sped.cod_part_por_linha[num_linha_efd]
                reg_0150 = dados_sped.participantes.get(cod_part)
                if reg_0150 is None:
                    origem = "cod_part_inexistente"
                    nome_esperado = ""
                    tipo_doc = "COD_PART"
                    doc_chave = cod_part
                elif reg_0150.nome is not None:
                    origem = "0150_direto"
                    nome_esperado = reg_0150.nome
                    tipo_doc = (
                        "CNPJ" if cnpj_csv else ("CPF" if cpf_csv else "COD_PART")
                    )
                    doc_chave = cnpj_csv or cpf_csv or cod_part
                else:
                    cnpj_0150 = extrair_cnpj(reg_0150.cnpj)
                    cpf_0150 = extrair_cpf(reg_0150.cpf)
                    res_consolidado, sub_origem = obter_esperado_por_doc(
                        dados_sped.consolidados, cnpj_0150, cpf_0150
                    )
                    origem = f"0150_sem_nome:{sub_origem}"
                    nome_esperado = (
                        res_consolidado.nome_eleito if res_consolidado else ""
                    )
                    tipo_doc = (
                        "CNPJ" if cnpj_0150 else ("CPF" if cpf_0150 else "COD_PART")
                    )
                    doc_chave = cnpj_0150 or cpf_0150 or cod_part
            else:
                origem = "sem_participante"
                nome_esperado = ""
                tipo_doc = "SEM_PART"
                doc_chave = "-"

            if nome_csv == nome_esperado:
                linhas_ok += 1
                linhas_ok_por_origem[origem] += 1
                if res_consolidado is not None and res_consolidado.houve_empate:
                    linhas_ok_com_empate += 1
                    empates_validados[
                        (
                            nome_arquivo,
                            tipo_doc,
                            doc_chave,
                            res_consolidado.documento,
                            nome_esperado,
                        )
                    ] += 1
            else:
                divergencias[
                    (nome_arquivo, tipo_doc, doc_chave, origem, nome_csv, nome_esperado)
                ].append((num_linha_csv, registro, num_linha_efd))

    total_divergencias = sum(len(v) for v in divergencias.values())

    print("======================================================================")
    print("AUDITORIA: nomes-mais-frequentes.py")
    print("======================================================================")
    print(f"CSV analisado          : {args.csv}")
    print(f"SPEDs no diretório     : {len(speds_disponiveis)}")
    print(f"SPEDs usados no CSV    : {len(cache_sped)}")
    print(f"Total de linhas no CSV : {total_linhas_csv}")
    print(f"  - Corretas (OK)      : {linhas_ok}")
    for origem, qtd in sorted(linhas_ok_por_origem.items()):
        print(f"      * {origem:<30} : {qtd}")
    print(
        f"      * via consenso com empate 0150 : {linhas_ok_com_empate} ({len(empates_validados)} chaves distintas)"
    )
    if linhas_malformadas:
        print(f"  - Malformadas        : {linhas_malformadas}")
    print(
        f"  - Divergentes        : {total_divergencias} ({len(divergencias)} casos distintos)"
    )

    if speds_ausentes:
        print(
            "\nAVISO: arquivos SPED referenciados no CSV e não encontrados em --sped-dir:"
        )
        for arq in sorted(speds_ausentes):
            print(f"  - {arq}")

    if args.mostrar_empates and empates_validados:
        print(
            f"\nExemplos de empates resolvidos corretamente (até {args.max_exemplos}):"
        )
        for idx, ((arq, tipo_doc, doc_csv, doc_voto, eleito), qtd_linhas) in enumerate(
            sorted(empates_validados.items())[: args.max_exemplos], start=1
        ):
            res = cache_sped[arq].consolidados.get(doc_voto)
            candidatos_fmt = (
                ", ".join(f"{orig!r} ({votos}x)" for _, votos, orig in res.candidatos)
                if res
                else ""
            )
            print(
                f"  [{idx:02}] {arq[:31]}... | {tipo_doc} {doc_csv} (voto em {doc_voto}) | {qtd_linhas} linha(s) CSV"
            )
            print(f"       eleito={eleito!r} | candidatos=[{candidatos_fmt}]")

    if divergencias:
        print(f"\nDIVERGÊNCIAS ENCONTRADAS (até {args.max_exemplos} casos distintos):")
        for idx, (
            (arq, tipo_doc, doc, origem, nome_csv, nome_esp),
            linhas_afetadas,
        ) in enumerate(
            sorted(divergencias.items(), key=lambda item: (-len(item[1]), item[0]))[
                : args.max_exemplos
            ],
            start=1,
        ):
            amostra = ", ".join(
                f"csv:{nc} (reg={reg}, efd:{ne} -> sped:{cache_sped[arq].reg_por_linha.get(ne, '?')})"
                for nc, reg, ne in linhas_afetadas[:3]
            )
            if len(linhas_afetadas) > 3:
                amostra += ", ..."
            print(
                f"  [{idx:02}] {arq} | {tipo_doc} {doc} ({origem}) | {len(linhas_afetadas)} linha(s) [{amostra}]"
            )
            print(f"       CSV     : {nome_csv!r}")
            print(f"       Esperado: {nome_esp!r}")

            if arq in cache_sped and tipo_doc in ("CNPJ", "CPF"):
                res, _ = obter_esperado_por_doc(
                    cache_sped[arq].consolidados,
                    doc if tipo_doc == "CNPJ" else None,
                    doc if tipo_doc == "CPF" else None,
                )
                if res is not None:
                    cands = ", ".join(
                        f"{orig!r} [{norm}]={qtd}x"
                        for norm, qtd, orig in res.candidatos
                    )
                    print(f"       Votos 0150 ({res.documento}): {cands}")

        print("======================================================================")
        return 1

    if speds_ausentes or linhas_malformadas:
        print("======================================================================")
        return 1

    print(
        "\nRESULTADO: 100% dos nomes no CSV conferem com a fonte da verdade (SPED EFD)."
    )
    print("======================================================================")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
