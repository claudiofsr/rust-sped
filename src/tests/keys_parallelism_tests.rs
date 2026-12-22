use super::coletar_chaves;
use crate::{AppConfig, sysmem::PlanejamentoParalelo};

#[test]
fn coletar_chaves_sem_arquivos_retorna_conjunto_vazio() {
    // O conjunto vazio verifica a identidade da redução paralela.
    let config = AppConfig {
        all_files: Vec::new(),
        jobs: Some(2),
        ..Default::default()
    };
    let plan = PlanejamentoParalelo {
        threads_pool: 2,
        arquivos_simultaneos: 1,
    };
    let chaves = coletar_chaves(&config, plan).unwrap();
    assert!(chaves.is_empty());
}
