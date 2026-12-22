#!/usr/bin/env python3
"""
atualizar_cfop.py — Gera `src/fiscal/cfop.rs` (tipo-valor `Cfop` + tabela oficial).

FONTE DA VERDADE (única):
  Planilha do Portal Nacional da NF-e, IT 2023.002 (XLSX):
    https://www.nfe.fazenda.gov.br/portal/principal.aspx
    -> Documentos -> Diversos -> Informe Técnico 2023.002 -> Tabela de CFOP
  Adotam-se CÓDIGO e TÍTULO conforme a planilha — sempre.
  Na planilha, usa-se a coluna TÍTULO. A coluna DESCRIÇÃO é nota explicativa.

Sem dependências externas (usa apenas biblioteca padrão do Python).
"""

from __future__ import annotations

import argparse
import csv
import re
import sys
import xml.etree.ElementTree as ET
import zipfile
from datetime import datetime
from pathlib import Path

NF_E_PORTAL_URL = "https://www.nfe.fazenda.gov.br/portal/principal.aspx"
NF_E_XLSX_COMO_BAIXAR = (
    f"Baixe a planilha IT 2023.002 em {NF_E_PORTAL_URL} "
    "(Documentos -> Diversos -> Informe Técnico 2023.002 -> Tabela de CFOP) "
    "e salve em scripts/ como Tabela_CFOP.xlsx."
)


def clean_desc(raw: str) -> str:
    text = " ".join(raw.split()).strip()
    return text.rstrip(".") if text.endswith("..") else text


def parse_xlsx_stdlib(xlsx_path: Path) -> dict[int, str]:
    """Lê a planilha (IT 2023.002, Portal NF-e) — FONTE DA VERDADE."""
    ns = {"s": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
    with zipfile.ZipFile(xlsx_path) as zf:
        shared: list[str] = []
        if "xl/sharedStrings.xml" in zf.namelist():
            root_ss = ET.fromstring(zf.read("xl/sharedStrings.xml"))
            for si in root_ss.findall("s:si", ns):
                shared.append("".join(t.text or "" for t in si.iterfind(".//s:t", ns)))

        sheet_name = next(
            n
            for n in sorted(zf.namelist())
            if n.startswith("xl/worksheets/sheet") and n.endswith(".xml")
        )
        root_ws = ET.fromstring(zf.read(sheet_name))

        def cell_val(c: ET.Element) -> str:
            t = c.attrib.get("t", "")
            v = c.find("s:v", ns)
            if v is None or v.text is None:
                is_el = c.find("s:is", ns)
                return (
                    "".join(x.text or "" for x in is_el.iterfind(".//s:t", ns))
                    if is_el is not None
                    else ""
                )
            if t == "s":
                return shared[int(v.text)]
            return v.text

        def col_index_from_ref(ref: str) -> int | None:
            letters = "".join(ch for ch in ref if ch.isalpha()).upper()
            if not letters:
                return None
            idx = 0
            for ch in letters:
                idx = idx * 26 + (ord(ch) - ord("A") + 1)
            return idx - 1

        table_rows: list[list[str]] = []
        for row in root_ws.findall(".//s:sheetData/s:row", ns):
            row_vals: list[str] = []
            for pos, c in enumerate(row.findall("s:c", ns)):
                col_idx = col_index_from_ref(c.attrib.get("r", ""))
                if col_idx is None:
                    col_idx = pos
                while len(row_vals) <= col_idx:
                    row_vals.append("")
                row_vals[col_idx] = cell_val(c).strip()
            if any(row_vals):
                table_rows.append(row_vals)

    if not table_rows:
        raise RuntimeError(f"Nenhuma linha encontrada em {xlsx_path}.")

    header_idx = 0
    cfop_col = 0
    titulo_col: int | None = None
    descri_col: int | None = None
    found_header = False
    for idx, r in enumerate(table_rows[:15]):
        upper = [c.upper() for c in r]
        for ci, col in enumerate(upper):
            if "CFOP" in col and "GRUPO" not in col:
                header_idx = idx
                cfop_col = ci
                for di, dcol in enumerate(upper):
                    if di == ci:
                        continue
                    if "TÍTULO" in dcol or "TITULO" in dcol:
                        titulo_col = di
                    elif "DESCRI" in dcol:
                        descri_col = di
                found_header = True
                break
        if found_header:
            break
    if titulo_col is None and descri_col is None:
        titulo_col = 1

    rows: dict[int, str] = {}
    for r in table_rows[header_idx + 1 :]:
        if cfop_col >= len(r):
            continue
        digits = re.sub(r"\D", "", r[cfop_col])
        titulo = (
            clean_desc(r[titulo_col])
            if titulo_col is not None and titulo_col < len(r)
            else ""
        )
        descri = (
            clean_desc(r[descri_col])
            if descri_col is not None and descri_col < len(r)
            else ""
        )
        desc = titulo
        if not desc and descri and not descri.lower().startswith("classificam"):
            desc = descri
        if len(digits) == 4 and desc:
            rows[int(digits)] = desc
    return rows


def parse_csv_file(csv_path: Path) -> dict[int, str]:
    """CSV local — aceito SOMENTE como exportação manual da planilha IT 2023.002."""
    raw = csv_path.read_text(encoding="utf-8-sig")
    delim = ";" if raw.count(";") >= raw.count(",") else ","
    rows: dict[int, str] = {}
    for r in csv.reader(raw.splitlines(), delimiter=delim):
        if len(r) < 2:
            continue
        digits = re.sub(r"\D", "", r[0])
        desc = clean_desc(r[1])
        if len(digits) == 4 and desc:
            rows[int(digits)] = desc
    return rows


def _rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def render_rust(rows: dict[int, str], source_note: str) -> str:
    """Gera src/fiscal/cfop.rs: único tipo Cfop + tabela interna ordenada."""
    sorted_items = sorted(rows.items(), key=lambda x: x[0])
    lines: list[str] = [
        "//! # CFOP: tipo-valor de 4 dígitos e Tabela Oficial (Portal NF-e / IT 2023.002).",
        "//!",
        f"//! Arquivo único gerado por `./scripts/atualizar_cfop.py` ({source_note}).",
        "//! Fonte da verdade: Portal Nacional da NF-e, IT 2023.002 (XLSX), coluna TÍTULO.",
        "",
        "use serde::{Deserialize, Deserializer, Serialize, Serializer, de};",
        "use std::fmt;",
        "",
        "const CFOP_LEN: usize = 4;",
        "",
        "/// CFOP em pilha (`Copy`, 4 bytes ASCII dígitos).",
        "#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]",
        "pub struct Cfop([u8; CFOP_LEN]);",
        "",
        "impl Cfop {",
        "    /// Aceita exatamente 4 dígitos (ignora separadores não numéricos).",
        '    /// Exemplos válidos: `"1101"`, `"1.101"`, `" 1101 "`.',
        "    pub fn new(valor: &str) -> Option<Self> {",
        "        let mut buf = [0u8; CFOP_LEN];",
        "        let mut n = 0usize;",
        "        for b in valor.bytes() {",
        "            if b.is_ascii_digit() {",
        "                if n >= CFOP_LEN {",
        "                    return None;",
        "                }",
        "                buf[n] = b;",
        "                n += 1;",
        "            }",
        "        }",
        "        if n != CFOP_LEN {",
        "            return None;",
        "        }",
        "        Some(Self(buf))",
        "    }",
        "",
        "    /// Constrói a partir de `u16` na faixa 1000..=9999 (4 dígitos).",
        "    #[inline]",
        "    pub fn from_u16(code: u16) -> Option<Self> {",
        "        if !(1000..=9999).contains(&code) {",
        "            return None;",
        "        }",
        "        let mut buf = [0u8; CFOP_LEN];",
        "        let mut v = code;",
        "        for i in (0..CFOP_LEN).rev() {",
        "            buf[i] = b'0' + (v % 10) as u8;",
        "            v /= 10;",
        "        }",
        "        Some(Self(buf))",
        "    }",
        "",
        "    #[inline]",
        "    pub fn as_str(&self) -> &str {",
        "        // Invariante de `new`/`from_u16`: 4 dígitos ASCII.",
        "        std::str::from_utf8(&self.0).unwrap_or_default()",
        "    }",
        "",
        "    #[inline]",
        "    pub fn as_u16(&self) -> u16 {",
        "        let b = &self.0;",
        "        u16::from(b[0] - b'0') * 1000",
        "            + u16::from(b[1] - b'0') * 100",
        "            + u16::from(b[2] - b'0') * 10",
        "            + u16::from(b[3] - b'0')",
        "    }",
        "",
        "    /// Descrição oficial na tabela vigente, ou `None` se o código não existir.",
        "    #[inline]",
        "    pub fn descricao(&self) -> Option<&'static str> {",
        "        let code = self.as_u16();",
        "        CFOP_TABLE",
        "            .binary_search_by_key(&code, |&(k, _)| k)",
        "            .ok()",
        "            .map(|idx| CFOP_TABLE[idx].1)",
        "    }",
        "",
        "    /// `CCCC - Descrição` se conhecido; senão apenas `CCCC`.",
        "    pub fn formatado(&self) -> String {",
        "        match self.descricao() {",
        '            Some(d) => format!("{} - {d}", self.as_str()),',
        "            None => self.as_str().to_owned(),",
        "        }",
        "    }",
        "",
        "    /// Importação: faixa 3000..=3999.",
        "    #[inline]",
        "    pub fn is_importacao(self) -> bool {",
        "        let code = self.as_u16();",
        "        is_importacao(code)",
        "    }",
        "}",
        "",
        "impl fmt::Display for Cfop {",
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
        "        f.write_str(self.as_str())",
        "    }",
        "}",
        "",
        "impl fmt::Debug for Cfop {",
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
        '        write!(f, "Cfop({})", self.as_str())',
        "    }",
        "}",
        "",
        "impl Serialize for Cfop {",
        "    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {",
        "        serializer.serialize_str(self.as_str())",
        "    }",
        "}",
        "",
        "impl<'de> Deserialize<'de> for Cfop {",
        "    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {",
        "        struct V;",
        "        impl de::Visitor<'_> for V {",
        "            type Value = Cfop;",
        "            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {",
        '                f.write_str("CFOP de 4 dígitos")',
        "            }",
        "            fn visit_str<E: de::Error>(self, v: &str) -> Result<Cfop, E> {",
        '                Cfop::new(v).ok_or_else(|| E::custom(format!("CFOP inválido: {v}")))',
        "            }",
        "            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Cfop, E> {",
        "                if v > u64::from(u16::MAX) {",
        '                    return Err(E::custom(format!("CFOP fora da faixa: {v}")));',
        "                }",
        "                Cfop::from_u16(v as u16)",
        '                    .ok_or_else(|| E::custom(format!("CFOP inválido: {v}")))',
        "            }",
        "        }",
        "        deserializer.deserialize_any(V)",
        "    }",
        "}",
        "",
        "/// Verifica se um CFOP corresponde a operação de importação (faixa 3000..=3999).",
        "#[inline]",
        "pub const fn is_importacao(cfop: u16) -> bool {",
        "    matches!(cfop, 3000..=3999)",
        "}",
        "",
        f"/// {len(sorted_items)} códigos CFOP de 4 dígitos ordenados para busca binária.",
        "pub(crate) static CFOP_TABLE: &[(u16, &str)] = &[",
    ]
    for code, desc in sorted_items:
        lines.append(f"    ({code}, {_rust_str(desc)}),")
    lines.extend(
        [
            "];",
            "",
            "#[cfg(test)]",
            '#[path = "../tests/cfop_tests.rs"]',
            "mod cfop_tests;",
            "",
        ]
    )
    return "\n".join(lines)


def _find_default_xlsx() -> Path | None:
    scripts_dir = Path(__file__).resolve().parent
    candidates = [
        q
        for q in scripts_dir.glob("*.xlsx")
        if "cfop" in q.name.lower() or "2023" in q.name or "tabela" in q.name.lower()
    ]
    if not candidates:
        candidates = list(scripts_dir.glob("*.xlsx"))
    if candidates:
        return max(candidates, key=lambda q: q.stat().st_mtime)

    irmao = scripts_dir.parent.parent / "read_xml" / "scripts" / "Tabela_CFOP.xlsx"
    return irmao if irmao.is_file() else None


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Gera src/fiscal/cfop.rs (Cfop + tabela) a partir da planilha NF-e IT 2023.002."
    )
    parser.add_argument(
        "--xlsx",
        type=Path,
        help="Planilha XLSX oficial (Portal NF-e IT 2023.002) — fonte da verdade",
    )
    parser.add_argument(
        "--csv",
        type=Path,
        help="CSV exportado manualmente da planilha IT 2023.002 (codigo;descricao)",
    )
    args = parser.parse_args()

    if args.xlsx:
        rows = parse_xlsx_stdlib(args.xlsx)
        note = f"XLSX {args.xlsx.name} em {datetime.now().strftime('%Y-%m-%d')}"
    elif args.csv:
        rows = parse_csv_file(args.csv)
        note = f"CSV {args.csv.name} em {datetime.now().strftime('%Y-%m-%d')}"
    else:
        default_xlsx = _find_default_xlsx()
        if default_xlsx is not None:
            print(f"Usando fonte da verdade: {default_xlsx} (Portal NF-e, IT 2023.002)")
            rows = parse_xlsx_stdlib(default_xlsx)
            note = f"XLSX {default_xlsx.name} em {datetime.now().strftime('%Y-%m-%d')}"
        else:
            print(
                "Erro: nenhum XLSX da NF-e encontrado em scripts/ (nem em ../read_xml/scripts/).",
                file=sys.stderr,
            )
            print(f"  {NF_E_XLSX_COMO_BAIXAR}", file=sys.stderr)
            return 1

    if len(rows) < 100:
        print(
            f"Erro: apenas {len(rows)} códigos CFOP extraídos; verifique o formato da fonte.",
            file=sys.stderr,
        )
        return 1

    out_path = Path(__file__).resolve().parent.parent / "src/fiscal/cfop.rs"
    if not out_path.parent.exists():
        print("Erro: diretório src/fiscal/ não encontrado.", file=sys.stderr)
        return 1

    out_path.write_text(render_rust(rows, note), encoding="utf-8")
    print(f"Atualizado {out_path} com {len(rows)} códigos CFOP ({note}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
