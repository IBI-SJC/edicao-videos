//! O que os comandos da tela e as tarefas em segundo plano compartilham.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

use serde::Serialize;

use crate::{
    banco::{Banco, Gravacao, Tipo},
    erro::Resultado,
    ffmpeg::Ferramentas,
    fila::Fila,
    ia::Pedido,
};

pub struct Nucleo {
    pub banco: Banco,
    pub ferramentas: Ferramentas,
    pub fila: Fila,
    dados: PathBuf,
    avisar: Box<dyn Fn(Evento) + Send + Sync>,
    progresso: Mutex<HashMap<(i64, Tipo), f64>>,
    pensando: Mutex<HashSet<(i64, Pedido)>>,
}

/// O que a tela precisa saber enquanto o trabalho anda.
pub enum Evento {
    /// Alguma gravação mudou: vale a pena listar de novo.
    Mudou,
    Progresso(Progresso),
}

#[derive(Clone, Serialize)]
pub struct Progresso {
    gravacao: i64,
    tipo: Tipo,
    valor: f64,
}

/// Como uma tarefa terminou, quando não deu erro.
pub enum Fim {
    Concluida,
    /// Parou no meio para outra passar na frente; volta para a fila.
    CedeuAVez,
}

impl Nucleo {
    pub fn novo(
        banco: Banco,
        dados: PathBuf,
        ferramentas: Ferramentas,
        avisar: impl Fn(Evento) + Send + Sync + 'static,
    ) -> Self {
        Self {
            banco,
            ferramentas,
            fila: Fila::default(),
            dados,
            avisar: Box::new(avisar),
            progresso: Mutex::default(),
            pensando: Mutex::default(),
        }
    }

    pub fn pasta_de(&self, nome: &str) -> Resultado<PathBuf> {
        let pasta = self.dados.join(nome);
        fs::create_dir_all(&pasta)?;
        Ok(pasta)
    }

    pub fn mudou(&self) {
        (self.avisar)(Evento::Mudou);
    }

    pub fn progresso(&self, gravacao: i64, tipo: Tipo, valor: f64) {
        self.progressos().insert((gravacao, tipo), valor);
        (self.avisar)(Evento::Progresso(Progresso { gravacao, tipo, valor }));
    }

    fn progressos(&self) -> MutexGuard<'_, HashMap<(i64, Tipo), f64>> {
        self.progresso.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Pedidos à IA em andamento; mantém um só de cada tipo por gravação.
    pub fn pensando(&self) -> MutexGuard<'_, HashSet<(i64, Pedido)>> {
        self.pensando.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A gravação com o andamento das tarefas, que não fica no banco.
    pub fn gravacao(&self, id: i64) -> Resultado<Gravacao> {
        let mut gravacao = self.banco.gravacao(id)?;
        let progressos = self.progressos();
        for tarefa in &mut gravacao.tarefas {
            tarefa.progresso = progressos.get(&(id, tarefa.tipo)).copied().unwrap_or(0.0);
        }
        Ok(gravacao)
    }
}

#[cfg(test)]
impl Nucleo {
    pub fn de_teste(pasta: &std::path::Path) -> std::sync::Arc<Self> {
        Self::novo(
            Banco::de_teste(),
            pasta.to_owned(),
            crate::ffmpeg::testes::ferramentas(),
            |_| {},
        )
        .into()
    }
}
