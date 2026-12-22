#!/usr/bin/env python3
"""
atualizar_ncm.py — Baixa a tabela NCM oficial do Portal Único Siscomex (Classif/RFB)
e gera o arquivo único `src/fiscal/ncm.rs` com o tipo-valor `Ncm`, busca binária O(log N)
zero-alloc (`lookup_ncm_desc`) e descrições hierárquicas concatenadas no padrão Receita Federal.

Uso:
    ./scripts/atualizar_ncm.py
    ./scripts/atualizar_ncm.py --json caminho/local/Tabela_NCM.json
"""

import argparse
import json
import re
import sys
from datetime import datetime
from pathlib import Path
from urllib.request import Request, urlopen

SISCOMEX_NCM_URL = (
    "https://portalunico.siscomex.gov.br/classif/api/publico/nomenclatura/download/json"
)


def clean_desc(raw: str) -> str:
    text = re.sub(r"<[^>]+>", "", raw)
    text = re.sub(r"^\s*-+\s*", "", text)
    text = " ".join(text.split()).strip()
    if text and not text.endswith((".", "!", "?", ":", ";", ",")):
        text += "."
    return text


def build_hierarchical_table(data: dict) -> list[tuple[int, str]]:
    items = data.get("Nomenclaturas", [])
    if not items:
        raise RuntimeError("Campo 'Nomenclaturas' vazio ou ausente no JSON.")

    desc_by_digits: dict[str, str] = {}
    items_8: list[str] = []

    for entry in items:
        cod_raw = str(entry.get("Codigo", "")).strip()
        digits = re.sub(r"\D", "", cod_raw)
        desc = clean_desc(str(entry.get("Descricao", "")))
        if not digits or not desc:
            continue
        desc_by_digits[digits] = desc
        if len(digits) == 8:
            items_8.append(digits)

    dedup: dict[int, str] = {}
    for digits in items_8:
        parts: list[str] = []
        # Hierarquia Receita Federal: Posição (4) + Subposição (5/6) + Item (7) + Subitem (8)
        for prefix_len in (4, 5, 6, 7, 8):
            p = digits[:prefix_len]
            d = desc_by_digits.get(p)
            if d and (not parts or parts[-1] != d):
                parts.append(d)
        dedup[int(digits)] = " ".join(parts)

    return sorted(dedup.items(), key=lambda x: x[0])


def render_rust(rows: list[tuple[int, str]], meta: str) -> str:
    lines = [
        "//! # NCM: tipo-valor de 8 caracteres e Tabela Oficial Siscomex/RFB.",
        "//!",
        f"//! Arquivo único gerado por `./scripts/atualizar_ncm.py` ({meta}).",
        "//! Fonte: Portal Único Siscomex / Receita Federal (Sistema Classif).",
        "",
        "use serde::{Deserialize, Deserializer, Serialize, Serializer, de};",
        "use std::fmt;",
        "",
        "const NCM_LEN: usize = 8;",
        "",
        "/// NCM em pilha (`Copy`, 8 bytes ASCII em caixa alta).",
        "#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]",
        "pub struct Ncm([u8; NCM_LEN]);",
        "",
        "impl Ncm {",
        "    /// Aceita exatamente 8 caracteres alfanuméricos; preserva os demais valores via `format`.",
        "    pub fn new(valor: &str) -> Option<Self> {",
        "        let bytes = valor.as_bytes();",
        "        if bytes.len() != NCM_LEN || !bytes.iter().all(|b| b.is_ascii_alphanumeric()) {",
        "            return None;",
        "        }",
        "        let mut buf = [0u8; NCM_LEN];",
        "        for (i, &b) in bytes.iter().enumerate() {",
        "            buf[i] = b.to_ascii_uppercase();",
        "        }",
        "        Some(Self(buf))",
        "    }",
        "",
        "    #[inline]",
        "    pub fn as_str(&self) -> &str {",
        "        std::str::from_utf8(&self.0).unwrap_or_default()",
        "    }",
        "",
        "    /// Descrição oficial da NCM na tabela Siscomex/RFB vigente (ou None se ausente).",
        "    #[inline]",
        "    pub fn descricao(&self) -> Option<&'static str> {",
        "        lookup_ncm_desc(self.as_str())",
        "    }",
        "",
        "    /// Escreve `NNNN.NN.NN` em qualquer `fmt::Write`; preserva o valor original fora do padrão.",
        "    pub fn write_formatted(valor: &str, f: &mut impl fmt::Write) -> fmt::Result {",
        "        match Self::new(valor) {",
        "            Some(n) => {",
        "                let s = n.as_str();",
        '                write!(f, "{}.{}.{}", &s[..4], &s[4..6], &s[6..8])',
        "            }",
        "            None => f.write_str(valor),",
        "        }",
        "    }",
        "",
        "    /// Escreve `NNNN.NN.NN` em `buf`; preserva o valor original fora do padrão.",
        "    pub fn format(valor: &str, buf: &mut String) {",
        "        buf.clear();",
        "        let _ = Self::write_formatted(valor, buf);",
        "    }",
        "",
        "    /// Formatação padrão `NNNN.NN.NN` (caminhos frios).",
        "    #[inline]",
        "    pub fn formatado(&self) -> String {",
        "        let mut buf = String::new();",
        "        Self::format(self.as_str(), &mut buf);",
        "        buf",
        "    }",
        "}",
        "",
        "impl fmt::Display for Ncm {",
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
        "        f.write_str(self.as_str())",
        "    }",
        "}",
        "",
        "impl fmt::Debug for Ncm {",
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
        '        write!(f, "Ncm({})", self.formatado())',
        "    }",
        "}",
        "",
        "impl Serialize for Ncm {",
        "    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {",
        "        serializer.serialize_str(self.as_str())",
        "    }",
        "}",
        "",
        "impl<'de> Deserialize<'de> for Ncm {",
        "    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {",
        "        struct V;",
        "        impl de::Visitor<'_> for V {",
        "            type Value = Ncm;",
        "            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {",
        '                f.write_str("NCM de 8 caracteres")',
        "            }",
        "            fn visit_str<E: de::Error>(self, v: &str) -> Result<Ncm, E> {",
        '                Ncm::new(v).ok_or_else(|| E::custom(format!("NCM inválido: {v}")))',
        "            }",
        "        }",
        "        deserializer.deserialize_str(V)",
        "    }",
        "}",
        "",
        "/// Busca binária O(log N) na tabela NCM vigente, sem alocação no heap.",
        "pub fn lookup_ncm_desc(ncm: &str) -> Option<&'static str> {",
        "    let mut code: u32 = 0;",
        "    let mut digits = 0u8;",
        "    for b in ncm.bytes() {",
        "        if b.is_ascii_digit() {",
        "            if digits == 8 {",
        "                return None;",
        "            }",
        "            code = code * 10 + u32::from(b - b'0');",
        "            digits += 1;",
        "        }",
        "    }",
        "    if digits != 8 {",
        "        return None;",
        "    }",
        "",
        "    NCM_TABLE",
        "        .binary_search_by_key(&code, |&(k, _)| k)",
        "        .ok()",
        "        .map(|idx| NCM_TABLE[idx].1)",
        "}",
        "",
        f"/// {len(rows)} códigos NCM de 8 dígitos ordenados para busca binária.",
        "pub(crate) static NCM_TABLE: &[(u32, &str)] = &[",
    ]
    for code, desc in rows:
        lines.append(f"    ({code}, {json.dumps(desc, ensure_ascii=False)}),")
    lines.extend(
        [
            "];",
            "",
            "#[cfg(test)]",
            '#[path = "../tests/ncm_tests.rs"]',
            "mod ncm_tests;",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Atualiza src/fiscal/ncm.rs via JSON oficial Siscomex."
    )
    parser.add_argument("--json", type=Path, help="Caminho para JSON local já baixado")
    args = parser.parse_args()

    if args.json:
        raw = args.json.read_text(encoding="utf-8")
    else:
        print(f"Baixando tabela NCM oficial de {SISCOMEX_NCM_URL} ...")
        req = Request(SISCOMEX_NCM_URL, headers={"User-Agent": "efd-contribuicoes/1.0"})
        with urlopen(req, timeout=60) as resp:
            charset = resp.headers.get_content_charset() or "utf-8"
            raw = resp.read().decode(charset, errors="replace")

    data = json.loads(raw)
    rows = build_hierarchical_table(data)
    meta = data.get("Data_Ultima_Atualizacao_NCM", datetime.now().strftime("%Y-%m-%d"))

    out_path = Path(__file__).resolve().parent.parent / "src/fiscal/ncm.rs"
    if not out_path.parent.exists():
        print("Erro: diretório src/fiscal/ não encontrado.", file=sys.stderr)
        return 1

    out_path.write_text(render_rust(rows, meta), encoding="utf-8")
    print(f"Atualizado {out_path} com {len(rows)} códigos NCM (atualização: {meta}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
