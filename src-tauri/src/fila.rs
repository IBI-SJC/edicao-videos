//! Executa as tarefas em segundo plano: uma pesada por vez (transcrição ou
//! renderização), para caber neste computador, e um envio em paralelo.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
};

use tauri::async_runtime::block_on;

use crate::{
    banco::{Tarefa, Tipo},
    erro::{Erro, Resultado},
    limpeza,
    nucleo::{Fim, Nucleo},
    render, sistema, transcricao, youtube,
};

pub struct Fila {
    pesadas: Linha,
    envios: Linha,
}

struct Linha {
    tipos: &'static [Tipo],
    novidade: Mutex<bool>,
    acorda: Condvar,
    parar: AtomicBool,
}

impl Default for Fila {
    fn default() -> Self {
        Self {
            pesadas: Linha::nova(&[Tipo::Transcricao, Tipo::Render]),
            envios: Linha::nova(&[Tipo::Envio]),
        }
    }
}

impl Linha {
    fn nova(tipos: &'static [Tipo]) -> Self {
        Self {
            tipos,
            novidade: Mutex::new(false),
            acorda: Condvar::new(),
            parar: AtomicBool::new(false),
        }
    }

    fn acordar(&self) {
        *self.novidade.lock().unwrap() = true;
        self.acorda.notify_one();
    }

    fn esperar(&self) {
        let guarda = self.novidade.lock().unwrap();
        *self.acorda.wait_while(guarda, |novidade| !*novidade).unwrap() = false;
    }
}

impl Fila {
    fn linha(&self, tipo: Tipo) -> &Linha {
        if tipo == Tipo::Envio { &self.envios } else { &self.pesadas }
    }
}

/// Começa a trabalhar, retomando o que ficou pendente da última vez.
pub fn iniciar(n: &Arc<Nucleo>) {
    for tipo in [Tipo::Render, Tipo::Envio] {
        let n = n.clone();
        thread::spawn(move || {
            let linha = n.fila.linha(tipo);
            loop {
                linha.parar.store(false, Relaxed);
                match n.banco.pegar_tarefa(linha.tipos) {
                    Ok(Some(tarefa)) => executar(&n, &tarefa, &linha.parar),
                    _ => linha.esperar(),
                }
            }
        });
    }
}

pub fn enfileirar(n: &Nucleo, gravacao: i64, tipo: Tipo) -> Resultado<()> {
    n.banco.enfileirar(gravacao, tipo)?;
    n.fila.linha(tipo).acordar();
    n.mudou();
    Ok(())
}

pub fn cancelar(n: &Nucleo, gravacao: i64, tipo: Tipo) -> Resultado<()> {
    if n.banco.tirar_da_fila(gravacao, tipo)? {
        n.mudou();
    } else {
        n.fila.linha(tipo).parar.store(true, Relaxed);
    }
    Ok(())
}

fn executar(n: &Arc<Nucleo>, t: &Tarefa, parar: &AtomicBool) {
    n.progresso(t.gravacao, t.tipo, 0.0);
    n.mudou();
    sistema::manter_acordado(true);
    let trabalho = || match t.tipo {
        Tipo::Transcricao => transcricao::executar(n, t.gravacao, parar),
        Tipo::Render => render::executar(n, t.gravacao, parar),
        Tipo::Envio => block_on(youtube::executar(n, t.gravacao, parar)),
    };
    let resultado = catch_unwind(AssertUnwindSafe(trabalho))
        .unwrap_or_else(|_| Err(Erro::aviso("O aplicativo falhou nesta tarefa. Tente de novo.")));
    sistema::manter_acordado(false);

    let _ = match resultado {
        Ok(Fim::Concluida) | Err(Erro::Cancelado) => n.banco.apagar_tarefa(t),
        Ok(Fim::CedeuAVez) => n.banco.devolver_tarefa(t.id),
        Err(e) => n.banco.falhar_tarefa(t.id, &e.to_string()),
    };
    // O que não sair agora sai depois: a lista tenta de novo a cada busca.
    let _ = limpeza::apagar_sobras(n);
    n.mudou();
}

#[cfg(test)]
mod testes {
    use std::fs;

    use super::*;
    use crate::render::testes::pronta_para_renderizar;

    #[test]
    fn renderizar_tira_o_bruto_da_pasta_e_guarda_o_som_para_transcrever() {
        let pasta = tempfile::tempdir().unwrap();
        let (n, id) = pronta_para_renderizar(pasta.path());
        n.banco.enfileirar(id, Tipo::Render).unwrap();
        let tarefa = n.banco.pegar_tarefa(&[Tipo::Render]).unwrap().unwrap();
        executar(&n, &tarefa, &AtomicBool::new(false));

        let g = n.banco.gravacao(id).unwrap();
        assert!(!fs::exists(&g.arquivo).unwrap() && fs::exists(g.arquivo_final.unwrap()).unwrap());
        // Ninguém pediu a transcrição, mas sem o vídeo é agora ou nunca.
        let tarefas: Vec<_> = g.tarefas.iter().map(|t| (t.tipo, t.estado.as_str())).collect();
        assert_eq!(tarefas, [(Tipo::Transcricao, "fila")]);
        transcricao::conferir_som(&n, id).unwrap();
        // As vinhetas servem para os próximos.
        assert!(pasta.path().join("abertura.mp4").exists());
    }
}
