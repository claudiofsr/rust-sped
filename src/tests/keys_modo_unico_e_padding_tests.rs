use super::*;

fn chave_ficticia(modelo: &str, numero: usize) -> String {
    format!("35240100000000000191{modelo}001{numero:09}1000000010")
}

#[test]
fn padding_dinamico_de_zeros_nas_particoes() {
    assert_eq!(
        nome_da_parte(TipoChave::Nfe, 1, 1),
        "chaves-nfe-parte01.txt"
    );
    assert_eq!(
        nome_da_parte(TipoChave::Nfe, 7, 99),
        "chaves-nfe-parte07.txt"
    );
    assert_eq!(
        nome_da_parte(TipoChave::Nfe, 7, 100),
        "chaves-nfe-parte007.txt"
    );
    assert_eq!(
        nome_da_parte(TipoChave::Nfe, 42, 999),
        "chaves-nfe-parte042.txt"
    );
    assert_eq!(
        nome_da_parte(TipoChave::Cte, 12, 1000),
        "chaves-cte-parte0012.txt"
    );
}

#[test]
fn gravar_chaves_completo_grava_unico_ordenado_e_limpa_partes_antigas() -> EFDResult<()> {
    let dir = std::env::temp_dir().join(format!("efd_keys_unico_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    let chaves: BTreeSet<String> = [
        chave_ficticia("57", 2),
        chave_ficticia("55", 1),
        chave_ficticia("55", 3),
    ]
    .into_iter()
    .collect();

    // 1. Primeiro particionado
    let resumos = gravar_chaves_particionadas(&chaves, &dir, 1)?;
    assert_eq!(resumos.len(), 2);
    assert!(dir.join("chaves-nfe-parte01.txt").is_file());
    assert!(dir.join("chaves-nfe-parte02.txt").is_file());
    assert!(dir.join("chaves-cte-parte01.txt").is_file());

    // 2. Depois completo (sem -y): cria chaves.txt e remove partes antigas
    let parte = gravar_chaves_completo(&chaves, &dir)?.expect("deve gravar chaves.txt");
    assert_eq!(parte.caminho, dir.join("chaves.txt"));
    assert_eq!(parte.linhas, 3);
    assert!(!dir.join("chaves-nfe-parte01.txt").exists());
    assert!(!dir.join("chaves-cte-parte01.txt").exists());

    let conteudo = fs::read_to_string(&parte.caminho)?;
    let linhas: Vec<&str> = conteudo.lines().collect();
    assert_eq!(
        linhas,
        vec![
            chave_ficticia("55", 1),
            chave_ficticia("55", 3),
            chave_ficticia("57", 2),
        ]
    );

    // 3. Volta para particionado: remove chaves.txt antigo
    let _ = gravar_chaves_particionadas(&chaves, &dir, 2)?;
    assert!(!dir.join("chaves.txt").exists());
    assert!(dir.join("chaves-nfe-parte01.txt").is_file());

    // 4. Conjunto vazio remove arquivos antigos e não grava arquivo vazio
    let vazio = BTreeSet::new();
    assert!(gravar_chaves_completo(&vazio, &dir)?.is_none());
    assert!(!dir.join("chaves.txt").exists());
    assert!(!dir.join("chaves-nfe-parte01.txt").exists());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
