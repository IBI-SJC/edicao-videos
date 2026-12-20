//! Tudo o que o app guarda: configurações, pregadores, gravações e tarefas.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use rusqlite::{Connection, OptionalExtension, Row, ToSql, params, types::FromSql};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::erro::{Erro, Resultado};

pub struct Banco(Mutex<Connection>);

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub pasta_gravacoes: String,
    pub pasta_finais: String,
    pub vinheta_abertura: String,
    pub vinheta_fechamento: String,
    /// Duração do crossfade com as vinhetas, em segundos.
    pub transicao: f64,
    pub modelo_ia: String,
    /// `None` usa o prompt padrão, que pode melhorar em versões novas do app.
    pub prompt_cortes: Option<String>,
    pub prompt_titulo: Option<String>,
    pub descricao_padrao: String,
    /// Nome do canal conectado, só para mostrar na tela.
    pub canal: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pasta_gravacoes: String::new(),
            pasta_finais: String::new(),
            vinheta_abertura: String::new(),
            vinheta_fechamento: String::new(),
            transicao: 1.0,
            modelo_ia: "claude-opus-5-5".into(),
            prompt_cortes: None,
            prompt_titulo: None,
            descricao_padrao: String::new(),
            canal: None,
        }
    }
}

/// Os visitantes ficam em um registro separado dos irmãos e pastores da igreja.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cadastro {
    Pregadores,
    Visitantes,
}

impl Cadastro {
    fn tabela(self) -> &'static str {
        match self {
            Self::Pregadores => "pregadores",
            Self::Visitantes => "visitantes",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Pessoa {
    pub id: Option<i64>,
    /// `Ir` ou `Pr`.
    pub titulo: String,
    pub nome: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tipo {
    Transcricao,
    Render,
    Envio,
}

impl Tipo {
    fn texto(self) -> &'static str {
        match self {
            Self::Transcricao => "transcricao",
            Self::Render => "render",
            Self::Envio => "envio",
        }
    }

    fn do_texto(texto: &str) -> Self {
        match texto {
            "render" => Self::Render,
            "envio" => Self::Envio,
            _ => Self::Transcricao,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tarefa {
    pub id: i64,
    pub gravacao: i64,
    pub tipo: Tipo,
    /// `fila`, `rodando` ou `falhou`.
    pub estado: String,
    pub erro: Option<String>,
    /// De 0 a 1; preenchido por quem está rodando a tarefa.
    pub progresso: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confianca {
    Alta,
    Media,
    Baixa,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Ponto {
    pub tempo: f64,
    pub confianca: Confianca,
    pub motivo: String,
}

/// Cortes apontados pela IA; `None` quando ela não achou o ponto no texto.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Sugestao {
    pub inicio: Option<Ponto>,
    pub fim: Option<Ponto>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gravacao {
    pub id: i64,
    pub arquivo: String,
    pub gravada_em: String,
    pub duracao: Option<f64>,
    pub culto: String,
    pub pregador: String,
    pub transcrita: bool,
    pub sugestao: Option<Sugestao>,
    pub aviso_ia: Option<String>,
    pub inicio: Option<f64>,
    pub fim: Option<f64>,
    pub titulo: String,
    pub opcoes: Vec<String>,
    pub descricao: String,
    pub arquivo_final: Option<String>,
    pub publicar_em: Option<String>,
    #[serde(skip)]
    pub envio_url: Option<String>,
    pub youtube_id: Option<String>,
    pub tarefas: Vec<Tarefa>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trecho {
    pub inicio: f64,
    pub fim: f64,
    pub texto: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parte {
    pub ordem: u32,
    pub inicio: f64,
    pub fim: f64,
}

impl Banco {
    pub fn abrir(caminho: &Path) -> Resultado<Self> {
        Self::preparar(Connection::open(caminho)?)
    }

    fn preparar(con: Connection) -> Resultado<Self> {
        con.pragma_update(None, "journal_mode", "WAL")?;
        con.pragma_update(None, "synchronous", "NORMAL")?;
        con.pragma_update(None, "foreign_keys", true)?;
        let versao: i64 = con.pragma_query_value(None, "user_version", |l| l.get(0))?;
        if versao == 0 {
            let esquema = include_str!("esquema.sql");
            con.execute_batch(&format!("BEGIN; {esquema} PRAGMA user_version = 1; COMMIT;"))?;
        }
        // O que estava rodando quando o app fechou volta para a fila.
        con.execute("UPDATE tarefas SET estado = 'fila' WHERE estado = 'rodando'", [])?;
        Ok(Self(Mutex::new(con)))
    }

    /// Passa tudo para o arquivo principal, que assim pode ser copiado sozinho
    /// para outro computador.
    pub fn juntar(&self) -> Resultado<()> {
        Ok(self.con().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?)
    }

    fn con(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- configurações ----

    pub fn config(&self) -> Resultado<Config> {
        let json: Option<String> =
            self.con().query_row("SELECT json FROM config", [], |l| l.get(0)).optional()?;
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?.unwrap_or_default())
    }

    pub fn salvar_config(&self, config: &Config) -> Resultado<()> {
        let antiga = self.config()?.descricao_padrao;
        let con = self.con();
        con.execute(
            "INSERT INTO config (id, json) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET json = excluded.json",
            [serde_json::to_string(config)?],
        )?;
        // A descrição padrão vale também para as gravações que já estão na
        // lista, menos as enviadas e aquelas em que a pessoa escreveu outra.
        con.execute(
            "UPDATE gravacoes SET descricao = ?1, envio_url = NULL
             WHERE descricao = ?2 AND ?1 <> ?2 AND youtube_id IS NULL",
            [&config.descricao_padrao, &antiga],
        )?;
        Ok(())
    }

    // ---- pregadores e visitantes ----

    pub fn pessoas(&self, cadastro: Cadastro) -> Resultado<Vec<Pessoa>> {
        let sql = format!("SELECT id, titulo, nome FROM {}", cadastro.tabela());
        let con = self.con();
        let mut consulta = con.prepare(&sql)?;
        let pessoas = consulta.query_map([], |l| {
            Ok(Pessoa { id: l.get(0)?, titulo: l.get(1)?, nome: l.get(2)? })
        })?;
        Ok(pessoas.collect::<Result<_, _>>()?)
    }

    pub fn salvar_pessoa(&self, cadastro: Cadastro, pessoa: &Pessoa) -> Resultado<()> {
        let nome = pessoa.nome.split_whitespace().collect::<Vec<_>>().join(" ");
        if nome.is_empty() {
            return Err(Erro::aviso("Escreva o nome."));
        }
        let tabela = cadastro.tabela();
        let sql = match pessoa.id {
            Some(_) => format!("UPDATE {tabela} SET titulo = ?2, nome = ?3 WHERE id = ?1"),
            None => format!("INSERT INTO {tabela} (id, titulo, nome) VALUES (?1, ?2, ?3)"),
        };
        match self.con().execute(&sql, params![pessoa.id, pessoa.titulo, nome]) {
            Err(e) if e.to_string().contains("UNIQUE") => {
                Err(Erro::aviso(format!("{nome} já está cadastrado.")))
            }
            resultado => Ok(resultado.map(|_| ())?),
        }
    }

    pub fn remover_pessoa(&self, cadastro: Cadastro, id: i64) -> Resultado<()> {
        let sql = format!("DELETE FROM {} WHERE id = ?1", cadastro.tabela());
        self.con().execute(&sql, [id])?;
        Ok(())
    }

    // ---- gravações ----

    /// Registra um arquivo encontrado na pasta. Se ele cresceu desde a última
    /// vez, ainda estava sendo gravado: a duração é medida de novo.
    pub fn registrar(&self, arquivo: &str, tamanho: u64, quando: &str, culto: &str) -> Resultado<i64> {
        let descricao = self.config()?.descricao_padrao;
        Ok(self.con().query_row(
            "INSERT INTO gravacoes (arquivo, tamanho, gravada_em, culto, descricao)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (arquivo) DO UPDATE SET
                 duracao = iif(tamanho = excluded.tamanho, duracao, NULL),
                 tamanho = excluded.tamanho
             RETURNING id",
            params![arquivo, tamanho as i64, quando, culto, descricao],
            |l| l.get(0),
        )?)
    }

    pub fn gravacao(&self, id: i64) -> Resultado<Gravacao> {
        let mut gravacao = self.con().query_row(
            "SELECT * FROM gravacoes WHERE id = ?1",
            [id],
            ler_gravacao,
        )?;
        gravacao.tarefas = self.tarefas(id)?;
        Ok(gravacao)
    }

    /// Altera uma coluna da gravação; o nome da coluna vem sempre do código.
    pub fn gravar<V: ToSql>(&self, id: i64, coluna: &'static str, valor: V) -> Resultado<()> {
        let sql = format!("UPDATE gravacoes SET {coluna} = ?2 WHERE id = ?1");
        self.con().execute(&sql, params![id, valor])?;
        Ok(())
    }

    /// Guarda a sugestão e a adota nos cortes em que a pessoa não mexeu: os que
    /// faltam e os que continuam onde a sugestão anterior os deixou.
    pub fn guardar_sugestao(&self, id: i64, nova: &Sugestao) -> Resultado<()> {
        let g = self.gravacao(id)?;
        let antes = g.sugestao.unwrap_or_default();
        let corte = |atual: Option<f64>, antes: Option<Ponto>, nova: &Option<Ponto>| {
            let mexeu = atual.is_some_and(|t| antes.is_none_or(|p| (p.tempo - t).abs() > 0.05));
            nova.as_ref().filter(|_| !mexeu).map(|p| p.tempo).or(atual)
        };
        self.con().execute(
            "UPDATE gravacoes SET sugestao = ?2, inicio = ?3, fim = ?4, aviso_ia = NULL WHERE id = ?1",
            params![
                id,
                serde_json::to_string(nova)?,
                corte(g.inicio, antes.inicio, &nova.inicio),
                corte(g.fim, antes.fim, &nova.fim),
            ],
        )?;
        Ok(())
    }

    // ---- transcrição ----

    pub fn tem_partes(&self, id: i64) -> Resultado<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM partes WHERE gravacao = ?1)";
        Ok(self.con().query_row(sql, [id], |l| l.get(0))?)
    }

    pub fn planejar_partes(&self, id: i64, partes: &[Parte]) -> Resultado<()> {
        let mut con = self.con();
        let transacao = con.transaction()?;
        for p in partes {
            transacao.execute(
                "INSERT INTO partes (gravacao, ordem, inicio, fim) VALUES (?1, ?2, ?3, ?4)",
                params![id, p.ordem, p.inicio, p.fim],
            )?;
        }
        Ok(transacao.commit()?)
    }

    pub fn proxima_parte(&self, id: i64) -> Resultado<Option<Parte>> {
        Ok(self
            .con()
            .query_row(
                "SELECT ordem, inicio, fim FROM partes WHERE gravacao = ?1 AND NOT feita
                 ORDER BY ordem LIMIT 1",
                [id],
                |l| Ok(Parte { ordem: l.get(0)?, inicio: l.get(1)?, fim: l.get(2)? }),
            )
            .optional()?)
    }

    pub fn concluir_parte(&self, id: i64, ordem: u32, trechos: &[Trecho]) -> Resultado<()> {
        let mut con = self.con();
        let transacao = con.transaction()?;
        for t in trechos {
            transacao.execute(
                "INSERT INTO trechos (gravacao, inicio, fim, texto) VALUES (?1, ?2, ?3, ?4)",
                params![id, t.inicio, t.fim, t.texto],
            )?;
        }
        transacao.execute(
            "UPDATE partes SET feita = 1 WHERE gravacao = ?1 AND ordem = ?2",
            params![id, ordem],
        )?;
        Ok(transacao.commit()?)
    }

    /// Fração da gravação já transcrita.
    pub fn progresso_da_transcricao(&self, id: i64) -> Resultado<f64> {
        Ok(self.con().query_row(
            "SELECT coalesce(total(iif(feita, fim - inicio, 0)) / total(fim - inicio), 0)
             FROM partes WHERE gravacao = ?1",
            [id],
            |l| l.get(0),
        )?)
    }

    pub fn trechos(&self, id: i64) -> Resultado<Vec<Trecho>> {
        let con = self.con();
        let mut consulta = con.prepare_cached(
            "SELECT inicio, fim, texto FROM trechos WHERE gravacao = ?1 ORDER BY inicio, id",
        )?;
        let trechos = consulta
            .query_map([id], |l| Ok(Trecho { inicio: l.get(0)?, fim: l.get(1)?, texto: l.get(2)? }))?;
        Ok(trechos.collect::<Result<_, _>>()?)
    }

    // ---- tarefas ----

    fn tarefas(&self, gravacao: i64) -> Resultado<Vec<Tarefa>> {
        let con = self.con();
        let mut consulta = con.prepare_cached("SELECT * FROM tarefas WHERE gravacao = ?1")?;
        let tarefas = consulta.query_map([gravacao], ler_tarefa)?;
        Ok(tarefas.collect::<Result<_, _>>()?)
    }

    /// Põe na fila, ou põe de novo se tinha falhado.
    pub fn enfileirar(&self, gravacao: i64, tipo: Tipo) -> Resultado<()> {
        self.con().execute(
            "INSERT INTO tarefas (gravacao, tipo) VALUES (?1, ?2)
             ON CONFLICT (gravacao, tipo) DO UPDATE SET estado = 'fila', erro = NULL
             WHERE estado = 'falhou'",
            params![gravacao, tipo.texto()],
        )?;
        Ok(())
    }

    /// Tira da fila a próxima tarefa destes tipos. A renderização passa na
    /// frente da transcrição, porque alguém está esperando por ela.
    pub fn pegar_tarefa(&self, tipos: &[Tipo]) -> Resultado<Option<Tarefa>> {
        let tipos: Vec<_> = tipos.iter().map(|t| format!("'{}'", t.texto())).collect();
        let sql = format!(
            "UPDATE tarefas SET estado = 'rodando' WHERE id = (
                 SELECT id FROM tarefas WHERE estado = 'fila' AND tipo IN ({})
                 ORDER BY tipo = 'render' DESC, id LIMIT 1
             ) RETURNING *",
            tipos.join(",")
        );
        Ok(self.con().query_row(&sql, [], ler_tarefa).optional()?)
    }

    pub fn tem_na_fila(&self, tipo: Tipo) -> Resultado<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM tarefas WHERE estado = 'fila' AND tipo = ?1)";
        Ok(self.con().query_row(sql, [tipo.texto()], |l| l.get(0))?)
    }

    /// Desiste de uma tarefa que ainda não começou. Devolve `false` se ela já
    /// está rodando: aí quem precisa parar é quem a executa.
    pub fn tirar_da_fila(&self, gravacao: i64, tipo: Tipo) -> Resultado<bool> {
        let con = self.con();
        let filtro = params![gravacao, tipo.texto()];
        con.execute(
            "DELETE FROM tarefas WHERE gravacao = ?1 AND tipo = ?2 AND estado <> 'rodando'",
            filtro,
        )?;
        let sql = "SELECT NOT EXISTS (SELECT 1 FROM tarefas WHERE gravacao = ?1 AND tipo = ?2)";
        Ok(con.query_row(sql, filtro, |l| l.get(0))?)
    }

    pub fn devolver_tarefa(&self, id: i64) -> Resultado<()> {
        self.con().execute("UPDATE tarefas SET estado = 'fila' WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn falhar_tarefa(&self, id: i64, erro: &str) -> Resultado<()> {
        let sql = "UPDATE tarefas SET estado = 'falhou', erro = ?2 WHERE id = ?1";
        self.con().execute(sql, params![id, erro])?;
        Ok(())
    }

    pub fn apagar_tarefa(&self, id: i64) -> Resultado<()> {
        self.con().execute("DELETE FROM tarefas WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// Coluna com JSON, guardada como texto.
fn json<T: for<'a> Deserialize<'a>>(linha: &Row, coluna: &str) -> rusqlite::Result<Option<T>> {
    let texto: Option<String> = linha.get(coluna)?;
    Ok(texto.and_then(|t| serde_json::from_str(&t).ok()))
}

fn ler_gravacao(l: &Row) -> rusqlite::Result<Gravacao> {
    fn col<T: FromSql>(l: &Row, nome: &str) -> rusqlite::Result<T> {
        l.get(nome)
    }
    Ok(Gravacao {
        id: col(l, "id")?,
        arquivo: col(l, "arquivo")?,
        gravada_em: col(l, "gravada_em")?,
        duracao: col(l, "duracao")?,
        culto: col(l, "culto")?,
        pregador: col(l, "pregador")?,
        transcrita: col(l, "transcrita")?,
        sugestao: json(l, "sugestao")?,
        aviso_ia: col(l, "aviso_ia")?,
        inicio: col(l, "inicio")?,
        fim: col(l, "fim")?,
        titulo: col(l, "titulo")?,
        opcoes: json(l, "opcoes")?.unwrap_or_default(),
        descricao: col(l, "descricao")?,
        arquivo_final: col(l, "arquivo_final")?,
        publicar_em: col(l, "publicar_em")?,
        envio_url: col(l, "envio_url")?,
        youtube_id: col(l, "youtube_id")?,
        tarefas: Vec::new(),
    })
}

fn ler_tarefa(l: &Row) -> rusqlite::Result<Tarefa> {
    Ok(Tarefa {
        id: l.get("id")?,
        gravacao: l.get("gravacao")?,
        tipo: Tipo::do_texto(&l.get::<_, String>("tipo")?),
        estado: l.get("estado")?,
        erro: l.get("erro")?,
        progresso: 0.0,
    })
}

#[cfg(test)]
impl Banco {
    pub fn de_teste() -> Self {
        Self::preparar(Connection::open_in_memory().unwrap()).unwrap()
    }

    pub fn gravacao_de_teste(&self) -> i64 {
        self.registrar(r"C:\v\2026-09-27 10-38-28.mkv", 10, "2026-09-27T10:38:28", "Matutino")
            .unwrap()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ponto(tempo: f64) -> Option<Ponto> {
        Some(Ponto { tempo, confianca: Confianca::Alta, motivo: String::new() })
    }

    #[test]
    fn ja_vem_com_os_pregadores_da_igreja() {
        let banco = Banco::de_teste();
        let pregadores = banco.pessoas(Cadastro::Pregadores).unwrap();
        assert_eq!(pregadores.len(), 9);
        let pastores: Vec<_> = pregadores.iter().filter(|p| p.titulo == "Pr").collect();
        assert_eq!(pastores[0].nome, "Waldir Ferro");
        assert!(banco.pessoas(Cadastro::Visitantes).unwrap().is_empty());
    }

    #[test]
    fn visitante_nao_entra_no_cadastro_da_igreja() {
        let banco = Banco::de_teste();
        let novo = Pessoa { id: None, titulo: "Pr".into(), nome: "  João   Lima ".into() };
        banco.salvar_pessoa(Cadastro::Visitantes, &novo).unwrap();
        assert_eq!(banco.pessoas(Cadastro::Visitantes).unwrap()[0].nome, "João Lima");
        assert_eq!(banco.pessoas(Cadastro::Pregadores).unwrap().len(), 9);

        let erro = banco.salvar_pessoa(Cadastro::Visitantes, &novo).unwrap_err();
        assert_eq!(erro.to_string(), "João Lima já está cadastrado.");
    }

    #[test]
    fn descricao_padrao_nao_troca_a_que_a_pessoa_escreveu() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        let salvar = |padrao: &str| {
            let config = Config { descricao_padrao: padrao.into(), ..Config::default() };
            banco.salvar_config(&config).unwrap();
            banco.gravacao(id).unwrap().descricao
        };
        assert_eq!(salvar("Igreja Batista Independente"), "Igreja Batista Independente");
        banco.gravar(id, "descricao", "Escrita à mão").unwrap();
        assert_eq!(salvar("Outra"), "Escrita à mão");
    }

    #[test]
    fn sugestao_nao_desfaz_corte_escolhido_a_mao() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        banco.gravar(id, "inicio", 12.5).unwrap();
        let sugestao = Sugestao { inicio: ponto(45.3), fim: ponto(2373.9) };
        banco.guardar_sugestao(id, &sugestao).unwrap();
        let g = banco.gravacao(id).unwrap();
        assert_eq!((g.inicio, g.fim), (Some(12.5), Some(2373.9)));
        assert_eq!(g.sugestao, Some(sugestao));

        // Outra sugestão troca só o corte em que ninguém mexeu.
        banco.guardar_sugestao(id, &Sugestao { inicio: ponto(50.1), fim: ponto(2300.7) }).unwrap();
        let g = banco.gravacao(id).unwrap();
        assert_eq!((g.inicio, g.fim), (Some(12.5), Some(2300.7)));
        banco.guardar_sugestao(id, &Sugestao::default()).unwrap();
        assert_eq!(banco.gravacao(id).unwrap().fim, Some(2300.7));
    }

    #[test]
    fn arquivo_que_cresceu_tem_a_duracao_medida_de_novo() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        banco.gravar(id, "duracao", 60.0).unwrap();
        banco.gravar(id, "pregador", "Ir. Victor Ferro").unwrap();
        assert_eq!(banco.gravacao_de_teste(), id);
        assert_eq!(banco.gravacao(id).unwrap().duracao, Some(60.0));

        let arquivo = r"c:\v\2026-09-27 10-38-28.mkv";
        assert_eq!(banco.registrar(arquivo, 99, "", "").unwrap(), id);
        let g = banco.gravacao(id).unwrap();
        assert_eq!((g.duracao, g.pregador.as_str()), (None, "Ir. Victor Ferro"));
    }

    #[test]
    fn o_arquivo_principal_pode_ser_copiado_sozinho() {
        let pasta = tempfile::tempdir().unwrap();
        let [arquivo, copia] = ["banco.sqlite", "copia.sqlite"].map(|a| pasta.path().join(a));
        let banco = Banco::abrir(&arquivo).unwrap();
        let id = banco.gravacao_de_teste();
        banco.juntar().unwrap();
        std::fs::copy(&arquivo, &copia).unwrap();
        assert_eq!(Banco::abrir(&copia).unwrap().gravacao(id).unwrap().culto, "Matutino");
    }

    #[test]
    fn renderizacao_passa_na_frente_e_tarefa_interrompida_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join("banco.sqlite");
        let banco = Banco::abrir(&arquivo).unwrap();
        let id = banco.gravacao_de_teste();
        let pesadas = [Tipo::Transcricao, Tipo::Render];
        banco.enfileirar(id, Tipo::Transcricao).unwrap();
        banco.enfileirar(id, Tipo::Envio).unwrap();
        banco.enfileirar(id, Tipo::Render).unwrap();
        assert_eq!(banco.pegar_tarefa(&pesadas).unwrap().unwrap().tipo, Tipo::Render);
        assert_eq!(banco.pegar_tarefa(&pesadas).unwrap().unwrap().tipo, Tipo::Transcricao);
        assert!(banco.pegar_tarefa(&pesadas).unwrap().is_none());
        drop(banco);

        let banco = Banco::abrir(&arquivo).unwrap();
        assert_eq!(banco.pegar_tarefa(&pesadas).unwrap().unwrap().tipo, Tipo::Render);
    }

    #[test]
    fn tarefa_que_falhou_pode_ser_repetida_sem_duplicar() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        banco.enfileirar(id, Tipo::Envio).unwrap();
        let tarefa = banco.pegar_tarefa(&[Tipo::Envio]).unwrap().unwrap();
        banco.enfileirar(id, Tipo::Envio).unwrap();
        assert!(!banco.tem_na_fila(Tipo::Envio).unwrap(), "já está rodando");
        assert!(!banco.tirar_da_fila(id, Tipo::Envio).unwrap(), "quem executa é que para");

        banco.falhar_tarefa(tarefa.id, "sem internet").unwrap();
        assert_eq!(banco.gravacao(id).unwrap().tarefas[0].erro.as_deref(), Some("sem internet"));
        banco.enfileirar(id, Tipo::Envio).unwrap();
        let tarefas = banco.gravacao(id).unwrap().tarefas;
        assert_eq!((tarefas.len(), tarefas[0].estado.as_str()), (1, "fila"));
        assert!(banco.tirar_da_fila(id, Tipo::Envio).unwrap());
        assert!(banco.gravacao(id).unwrap().tarefas.is_empty());
    }

    #[test]
    fn partes_seguem_a_ordem_planejada() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        let parte = |ordem, inicio, fim| Parte { ordem, inicio, fim };
        banco.planejar_partes(id, &[parte(0, 0.0, 10.0), parte(2, 10.0, 20.0), parte(1, 20.0, 40.0)]).unwrap();
        assert_eq!(banco.proxima_parte(id).unwrap(), Some(parte(0, 0.0, 10.0)));
        let trecho = Trecho { inicio: 1.0, fim: 2.0, texto: "Amém".into() };
        banco.concluir_parte(id, 0, &[trecho.clone()]).unwrap();
        assert_eq!(banco.proxima_parte(id).unwrap(), Some(parte(1, 20.0, 40.0)));
        assert_eq!(banco.progresso_da_transcricao(id).unwrap(), 0.25);
        assert_eq!(banco.trechos(id).unwrap(), [trecho]);
    }
}
