use chrono::NaiveDate;
use compact_str::CompactString;
use rayon::prelude::*;
use rust_decimal::Decimal;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{Bloco0, Cnpj, Cpf, EFDResult, blocos::*};

// ============================================================================
// 1. Contexto Imutável (Dados Globais e Tabelas)
// ============================================================================

/// Mantém as tabelas de referência carregadas do Bloco 0.
///
/// O uso de `Arc<str>` (Atomic Reference Counting) substitui `String` para garantir
/// que strings repetitivas (como nomes, CNPJs e descrições) sejam alocadas
/// apenas uma vez na Heap e compartilhadas entre milhares de registros `DocsFiscais`
/// através de ponteiros baratos, economizando significativamente a memória RAM.
#[derive(Debug, Default)]
pub struct SpedContext {
    pub path: PathBuf,

    // Cache do nome do arquivo para uso repetitivo
    pub arquivo_efd: Arc<str>,

    // --- Metadados Globais (Registro 0000 e afins) ---
    // Registro0000
    pub matriz_estabelecimento_cnpj: Arc<str>,
    pub matriz_estabelecimento_nome: Option<Arc<str>>,

    // Matriz e filiais devem possuir o mesmo CNPJ Base
    pub estabelecimento_cnpj_base: Arc<str>,

    pub periodo_de_apuracao: Option<NaiveDate>, // Período de Apuração
    pub dt_ini: NaiveDate,
    pub dt_fin: NaiveDate,

    // Registro0110
    pub ind_apro_cred: Option<Arc<str>>,

    // Registro0111
    pub rec_bru_ncum_trib_mi: Option<Decimal>,
    pub rec_bru_ncum_nt_mi: Option<Decimal>,
    pub rec_bru_ncum_exp: Option<Decimal>,
    pub rec_bru_cum: Option<Decimal>,
    pub rec_bru_total: Option<Decimal>,

    /// Armazena a struct completa para gerar o relatório apenas no final
    pub registro_0111: Option<Registro0111>,

    // --- Tabelas de consulta (Lookups com Arc<str>) ---
    // (Chaves Arc<str> economizam RAM se repetidas, Valores Arc<str> evitam cópia)
    pub complementar: HashMap<Arc<str>, Arc<str>>,
    pub contabil: HashMap<Arc<str>, Arc<str>>,
    pub estabelecimentos: HashMap<Arc<str>, Arc<str>>,
    pub nat_operacao: HashMap<Arc<str>, Arc<str>>,
    pub participantes: BTreeMap<Arc<str>, Registro0150>,
    pub produtos: BTreeMap<Arc<str>, Registro0200>,

    /// Nome consensual do 0150 por documento: CNPJ, CNPJ base ou CPF.
    /// Os três têm tamanhos distintos (14, 8 e 11), portanto não colidem.
    pub nomes_por_documento: HashMap<CompactString, Arc<str>>,
}

impl SpedContext {
    /// Extrair dados do Bloco 0 na construção do contexto e depois descartá-lo.
    ///
    /// Recebe Vec<Bloco0> por valor para consumir a memória imediatamente
    pub fn new(bloco_0: Vec<Bloco0>, path: &Path) -> EFDResult<Self> {
        // Configuração de performance: ajuste conforme o hardware (i9 costuma lidar bem com 500-2000)
        // Se o Bloco 0 tiver 100k linhas, criará no máximo 20 tarefas, reduzindo drasticamente os merges.
        // const MIN_BATCH_SIZE: usize = 5_000;

        let mut ctx = Self {
            path: path.to_path_buf(),
            arquivo_efd: path.to_string_lossy().into(),
            ..Self::default()
        };

        // Fail fast
        if bloco_0.is_empty() {
            return Ok(ctx);
        }

        // 1. FASE SEQUENCIAL: Metadados Críticos (0000, 0110, 0111)
        // Processamos o que é global e único antes do paralelismo
        for reg in bloco_0.iter() {
            match reg {
                Bloco0::R0000(r) => ctx.handle_0000(r),
                Bloco0::R0110(r) => ctx.handle_0110(r),
                Bloco0::R0111(r) => ctx.handle_0111(r),
                _ => {}
            }
        }

        // 2. PROCESSAMENTO PARALELO POR CHUNKS (Estilo Bloco A)
        // chunk_by agrupa tudo que NÃO é um 0140 com o 0140 anterior.
        // O primeiro chunk conterá registros antes do primeiro 0140 (como 0000, 0100).
        let partial_ctx = bloco_0
            .chunk_by(|_, next| !matches!(next, Bloco0::R0140(_)))
            .collect::<Vec<_>>() // Coleta apenas referências dos pedaços
            .into_par_iter()
            .fold(SpedContext::default, |mut acc, chunk| {
                // Se o chunk for massivo (ex: 1 estabelecimento com 1 milhão de itens),
                // podemos opcionalmente paralelizar internamente, mas para Bloco 0
                // o processamento sequencial do chunk costuma ser mais rápido devido ao baixo custo dos handlers.
                for reg in chunk {
                    Self::dispatch_handle(&mut acc, reg);
                }
                acc
            })
            .reduce(SpedContext::default, |mut a, b| {
                // Une os mapas usando BTreeMap::append e HashMap::extend
                // Mesclagem de mapas grandes (menos chamadas, mais dados por chamada)
                a.merge(b);
                a
            });

        // Mescla o resultado final
        ctx.merge(partial_ctx);

        // 3. FASE FINAL: Consolidação de caches de nomes (Sequencial, pois depende de todos os dados)

        // Ao chegar aqui, o Vec<Bloco0> original e todas as structs internas
        // que não foram salvas no 'ctx' já foram liberadas da RAM.

        ctx.nomes_por_documento = Self::consolidar_nomes_mais_frequentes(&ctx.participantes);

        Ok(ctx)
    }

    /// Helper para despachar os registros para os handlers corretos
    fn dispatch_handle(acc: &mut SpedContext, reg: &Bloco0) {
        match reg {
            Bloco0::R0140(r) => acc.handle_0140(r),
            Bloco0::R0150(r) => acc.handle_0150(r),
            Bloco0::R0200(r) => acc.handle_0200(r),
            Bloco0::R0400(r) => acc.handle_0400(r),
            Bloco0::R0450(r) => acc.handle_0450(r),
            Bloco0::R0500(r) => acc.handle_0500(r),
            _ => {}
        }
    }

    /// Une dois contextos de forma eficiente (utilizado no reduce do Rayon)
    /// Nota: BTreeMap::append move os elementos de 'other' para 'self' de forma eficiente.
    fn merge(&mut self, mut other: Self) {
        // HashMaps (O(n) para estender)
        self.complementar.extend(other.complementar);
        self.contabil.extend(other.contabil);
        self.estabelecimentos.extend(other.estabelecimentos);
        self.nat_operacao.extend(other.nat_operacao);

        // BTreeMaps (Especialmente eficientes com .append())
        self.participantes.append(&mut other.participantes);
        self.produtos.append(&mut other.produtos);
    }

    // --- Handlers Específicos (Inline logic separation) ---

    /// Registro 0000: Abertura do Arquivo Digital e Identificação da Pessoa Jurídica
    fn handle_0000(&mut self, r: &Registro0000) {
        self.matriz_estabelecimento_cnpj = r.get_cnpj();
        self.matriz_estabelecimento_nome = r.get_nome();
        self.estabelecimento_cnpj_base = r.get_cnpj_base();
        self.periodo_de_apuracao = Some(r.dt_ini);
        self.dt_ini = r.dt_ini;
        self.dt_fin = r.dt_fin;
    }

    /// Registro 0110: Regimes de Apuração da Contribuição Social e de Apropriação de Crédito
    fn handle_0110(&mut self, r: &Registro0110) {
        // Clone de Arc é barato (apenas incrementa contador)
        self.ind_apro_cred = r.ind_apro_cred.clone();
    }

    /// Registro 0111: Tabela de Receita Bruta Mensal Para Fins de Rateio de Créditos Comuns
    fn handle_0111(&mut self, r: &Registro0111) {
        self.rec_bru_ncum_trib_mi = r.rec_bru_ncum_trib_mi;
        self.rec_bru_ncum_nt_mi = r.rec_bru_ncum_nt_mi;
        self.rec_bru_ncum_exp = r.rec_bru_ncum_exp;
        self.rec_bru_cum = r.rec_bru_cum;
        self.rec_bru_total = r.rec_bru_total;

        // Armazenamos o registro clonado (clonagem barata, pois usa Arc internamente)
        self.registro_0111 = Some(r.clone());
    }

    /// Normaliza o CNPJ do estabelecimento (alfanumérico em maiúsculas, sem separadores).
    /// Mantém fallback em maiúsculas para não rejeitar massas fictícias de testes.
    pub(crate) fn normalizar_cnpj_estabelecimento(cnpj: &str) -> Arc<str> {
        match Cnpj::new(cnpj) {
            Some(valido) => Arc::from(valido.as_str()),
            None => Arc::from(cnpj.to_ascii_uppercase()),
        }
    }

    pub(crate) fn normalizar_cnpj_estabelecimento_opt(cnpj: Option<&str>) -> Option<Arc<str>> {
        cnpj.filter(|s| !s.is_empty())
            .map(Self::normalizar_cnpj_estabelecimento)
    }

    /// Registro 0140: Tabela de Cadastro de Estabelecimentos
    fn handle_0140(&mut self, r: &Registro0140) {
        if let (Some(cnpj), Some(nome)) = (&r.cnpj, &r.nome)
            && !cnpj.is_empty()
            && !nome.is_empty()
        {
            let cnpj_norm = Self::normalizar_cnpj_estabelecimento(cnpj);
            self.estabelecimentos.insert(cnpj_norm, nome.clone());
        }
    }

    /// Registro 0150: Tabela de Cadastro do Participante
    fn handle_0150(&mut self, r: &Registro0150) {
        let Some(cod_part) = r.cod_part.as_ref().filter(|s| !s.is_empty()) else {
            return;
        };

        // Insere o registro inteiro, mesmo sem NOME: CNPJ/CPF continuam declarados.
        // r.clone() aqui é barato porque clona apenas Arcs e Options.
        self.participantes.insert(cod_part.clone(), r.clone());
    }

    /// Registro 0200: Tabela de Identificação do Item (Produtos e Serviços)
    fn handle_0200(&mut self, r: &Registro0200) {
        if let Some(cod_item) = r.cod_item.as_ref().filter(|s| !s.is_empty()) {
            // Clone de registro 0200 é eficiente (contém Arcs).
            self.produtos.insert(cod_item.clone(), r.clone());
        }
    }

    /// Registro 0400: Tabela de Natureza da Operação/Prestação
    fn handle_0400(&mut self, r: &Registro0400) {
        if let (Some(cod_nat), Some(descr_nat)) = (&r.cod_nat, &r.descr_nat)
            && !cod_nat.is_empty()
            && !descr_nat.is_empty()
        {
            self.nat_operacao.insert(cod_nat.clone(), descr_nat.clone());
        }
    }

    /// Registro 0450: Tabela de Informação Complementar do Documento Fiscal
    /// Ver utilização nos registros A110, C110, C500, D100, D500
    fn handle_0450(&mut self, r: &Registro0450) {
        if let (Some(cod_inf), Some(txt)) = (&r.cod_inf, &r.txt)
            && !cod_inf.is_empty()
            && !txt.is_empty()
        {
            self.complementar.insert(cod_inf.clone(), txt.clone());
        }
    }

    /// Registro 0500: Plano de Contas Contábeis
    fn handle_0500(&mut self, reg: &Registro0500) {
        if let Some(cod_conta) = reg.cod_cta.as_ref().filter(|s| !s.is_empty()) {
            // Match funcional para decidir o formato final
            // Evita alocações (format!) a menos que necessário
            let conta_contabil: Arc<str> = match (&reg.cod_nat_cc, &reg.nome_cta) {
                (Some(grupo), Some(nome)) => {
                    // Caso ambos existam: Alocação necessária
                    Arc::from(format!("{}: {}", grupo.descricao_com_codigo(), nome))
                }
                (Some(grupo), None) => {
                    // Apenas grupo: Alocação String -> Arc
                    Arc::from(grupo.descricao_com_codigo())
                }
                (None, Some(nome)) => {
                    // Apenas nome: Zero Copy (move o Arc existente)
                    nome.clone()
                }
                (None, None) => {
                    // A forma mais idiomática e garantidamente "grátis"
                    // de criar um Arc<str> vazio é usar Default:
                    Arc::default()
                }
            };

            self.contabil.insert(cod_conta.clone(), conta_contabil);
        }
    }

    /// Obter CNPJ do estabelecimento. Prioridade: Filiais -> Matriz
    pub fn obter_cnpj_do_estabelecimento(&self, current_cnpj: Option<Arc<str>>) -> Arc<str> {
        // Zero-copy se CNPJ não mudar
        current_cnpj.unwrap_or_else(|| self.matriz_estabelecimento_cnpj.clone())
    }

    /// Obter nome do estabelecimento. Prioridade: Filiais -> Matriz
    pub fn obter_nome_do_estabelecimento(
        &self,
        estabelecimento_cnpj: &Arc<str>,
    ) -> Option<Arc<str>> {
        self.estabelecimentos
            .get(estabelecimento_cnpj)
            .cloned()
            .or_else(|| {
                let norm = Self::normalizar_cnpj_estabelecimento(estabelecimento_cnpj);
                self.estabelecimentos.get(&norm).cloned()
            })
            // Se não achar, usa o fallback (também Arc clone barato)
            .or_else(|| self.matriz_estabelecimento_nome.clone())
    }

    /// Elege um nome por CNPJ, CNPJ base e CPF: cada 0150 com NOME é um voto e
    /// vence o mais frequente. Empate: escolhe por ordem alfanumerica.
    ///
    /// Caixa, espaços e pontuação não distinguem nomes; a grafia devolvida é a
    /// do primeiro cadastro (ordem de `COD_PART`).
    ///
    /// cargo test -- --show-output sped_context
    fn consolidar_nomes_mais_frequentes(
        participantes: &BTreeMap<Arc<str>, Registro0150>,
    ) -> HashMap<CompactString, Arc<str>> {
        struct Voto<'a> {
            documento: CompactString,
            nome_normalizado: CompactString,
            ordem_cadastro: usize,
            nome_original: &'a Arc<str>,
        }

        let mut votos = Vec::with_capacity(2 * participantes.len());

        // `participantes` é um `BTreeMap` ordenado por `COD_PART`; o índice `ordem_cadastro`
        // preserva a prioridade da primeira grafia declarada no arquivo.
        for (ordem_cadastro, reg) in participantes.values().enumerate() {
            let Some(nome_original) = &reg.nome else {
                continue;
            };

            // Remove pontuação/espaços e converte para maiúsculas para agrupar grafias equivalentes.
            let nome_normalizado: CompactString = nome_original
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_uppercase)
                .collect();
            if nome_normalizado.is_empty() {
                continue;
            }

            let cnpj = reg.cnpj.as_deref().and_then(Cnpj::new);
            let cpf = reg.cpf.as_deref().and_then(Cpf::new);

            // Um CNPJ gera dois votos (CNPJ completo e CNPJ base) e um CPF gera um voto.
            // `Option::iter()` produz 0 ou 1 elemento, permitindo encadear as chaves
            // sem alocar um `Vec` intermediário (14, 8 e 11 dígitos não colidem entre si).
            let documentos = cnpj
                .iter()
                .flat_map(|c| [c.as_str(), c.base()])
                .chain(cpf.iter().map(Cpf::as_str));

            for documento in documentos {
                votos.push(Voto {
                    documento: CompactString::from(documento),
                    nome_normalizado: nome_normalizado.clone(),
                    ordem_cadastro,
                    nome_original,
                });
            }
        }

        // Ordenação em três níveis garante agrupamento contíguo e determinismo:
        // 1) `documento`: junta todos os votos da mesma chave;
        // 2) `nome_normalizado`: deixa os candidatos já em ordem alfanumérica crescente;
        // 3) `ordem_cadastro`: coloca a grafia do primeiro `COD_PART` no início de cada grupo.
        votos.sort_unstable_by(|a, b| {
            (&a.documento, &a.nome_normalizado, a.ordem_cadastro).cmp(&(
                &b.documento,
                &b.nome_normalizado,
                b.ordem_cadastro,
            ))
        });

        votos
            // Fatia contígua com todos os votos de um mesmo CNPJ, CNPJ base ou CPF.
            .chunk_by(|a, b| a.documento == b.documento)
            .filter_map(|votos_do_documento| {
                // Subfatia por nome normalizado e escolhe a mais frequente usando `Reverse(len)`.
                // Em caso de empate, `min_by_key` retorna o primeiro grupo encontrado,
                // que já é o menor em ordem alfanumérica graças à ordenação anterior.
                let grupo_vencedor = votos_do_documento
                    .chunk_by(|a, b| a.nome_normalizado == b.nome_normalizado)
                    .min_by_key(|votos_do_nome| std::cmp::Reverse(votos_do_nome.len()))?;

                // O primeiro voto do grupo vencedor possui o menor `ordem_cadastro`.
                let primeiro_voto = grupo_vencedor.first()?;
                Some((
                    primeiro_voto.documento.clone(),
                    Arc::clone(primeiro_voto.nome_original),
                ))
            })
            .collect()
    }

    /// Nome pelo CNPJ completo; sem consenso nele, pelo consenso do CNPJ base
    /// (mesma pessoa jurídica).
    pub fn obter_nome_por_cnpj(&self, cnpj: &str) -> Option<Arc<str>> {
        let cnpj = Cnpj::new(cnpj)?;
        self.nomes_por_documento
            .get(cnpj.as_str())
            .or_else(|| self.nomes_por_documento.get(cnpj.base()))
            .cloned()
    }

    /// Nome pelo CPF, somente por correspondência exata.
    pub fn obter_nome_por_cpf(&self, cpf: &str) -> Option<Arc<str>> {
        let cpf = Cpf::new(cpf)?;
        self.nomes_por_documento.get(cpf.as_str()).cloned()
    }
}

#[cfg(test)]
#[path = "../tests/sped_context_tests.rs"]
mod sped_context_tests;
