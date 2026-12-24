//! Tudo o que o app guarda: configurações, pregadores, gravações e tarefas.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use chrono::NaiveDateTime;
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params, types::FromSql};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    erro::{Erro, Resultado},
    nomes,
};

pub struct Banco(Mutex<Connection>);

/// As duas cores do degradê da thumbnail, da esquerda para a direita: `#rrggbb`.
pub type Cores = [String; 2];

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
    /// Fundo da thumbnail de quem não tem cores próprias.
    pub cores_visitantes: Cores,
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
            cores_visitantes: ["#f7ab9a", "#fba073"].map(String::from),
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
    /// `None` usa as cores dos visitantes.
    pub cores: Option<Cores>,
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
    /// Nome da sequência de mensagens; vazio quando ela é avulsa.
    pub sequencia: String,
    /// Vazio usa o próprio título.
    pub texto_thumb: String,
    pub descricao: String,
    pub arquivo_final: Option<String>,
    pub publicar_em: Option<String>,
    #[serde(skip)]
    pub envio_url: Option<String>,
    pub youtube_id: Option<String>,
    /// O vídeo que está no YouTube já recebeu uma thumbnail deste aplicativo.
    pub thumb_enviada: bool,
    pub tarefas: Vec<Tarefa>,
}

impl Gravacao {
    /// Está na fila ou rodando; a que falhou não conta.
    pub fn fazendo(&self, tipo: Tipo) -> bool {
        self.tarefas.iter().any(|t| t.tipo == tipo && t.estado != "falhou")
    }

    /// Os cortes já viraram vídeo.
    pub fn renderizada(&self) -> bool {
        self.arquivo_final.is_some() || self.youtube_id.is_some()
    }
}

/// Um vídeo que já cumpriu o seu papel e ainda está no computador.
pub struct Sobra {
    pub arquivo: String,
    pub gravacao: i64,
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
        if versao < 2 {
            // A descrição passou a vir pronta, com o culto e a data.
            refazer_descricoes(&con, |_| "")?;
            con.pragma_update(None, "user_version", 2)?;
        }
        if versao < 3 {
            // A descrição pronta ganhou o ponto final.
            refazer_descricoes(&con, |nova| nova.trim_end_matches('.'))?;
            let esquema = include_str!("esquema-3.sql");
            con.execute_batch(&format!("BEGIN; {esquema} PRAGMA user_version = 3; COMMIT;"))?;
        }
        if versao < 4 {
            let esquema = include_str!("esquema-4.sql");
            con.execute_batch(&format!("BEGIN; {esquema} PRAGMA user_version = 4; COMMIT;"))?;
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
        self.con().execute(
            "INSERT INTO config (id, json) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET json = excluded.json",
            [serde_json::to_string(config)?],
        )?;
        Ok(())
    }

    // ---- pregadores e visitantes ----

    pub fn pessoas(&self, cadastro: Cadastro) -> Resultado<Vec<Pessoa>> {
        let sql = format!("SELECT * FROM {}", cadastro.tabela());
        let con = self.con();
        let mut consulta = con.prepare(&sql)?;
        let pessoas = consulta.query_map([], |l| {
            Ok(Pessoa {
                id: l.get("id")?,
                titulo: l.get("titulo")?,
                nome: l.get("nome")?,
                cores: json(l, "cores")?,
            })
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
            Some(_) => format!("UPDATE {tabela} SET titulo = ?2, nome = ?3, cores = ?4 WHERE id = ?1"),
            None => format!("INSERT INTO {tabela} (id, titulo, nome, cores) VALUES (?1, ?2, ?3, ?4)"),
        };
        let cores = pessoa.cores.as_ref().map(serde_json::to_string).transpose()?;
        match self.con().execute(&sql, params![pessoa.id, pessoa.titulo, nome, cores]) {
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
        let data = quando.parse::<NaiveDateTime>();
        let descricao = data.map(|data| nomes::descricao(data, culto)).unwrap_or_default();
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

    /// Todas as gravações que o aplicativo já viu, da mais nova para a mais
    /// antiga, com ou sem os vídeos no computador.
    pub fn gravacoes(&self) -> Resultado<Vec<i64>> {
        let con = self.con();
        let mut consulta = con.prepare_cached("SELECT id FROM gravacoes ORDER BY gravada_em DESC, id DESC")?;
        let ids = consulta.query_map([], |l| l.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// Troca o culto. A descrição acompanha enquanto ninguém escrever outra, e a
    /// nova volta para a tela.
    pub fn mudar_culto(&self, id: i64, culto: &str) -> Resultado<Option<String>> {
        let g = self.gravacao(id)?;
        let data = g.gravada_em.parse::<NaiveDateTime>().ok();
        let descricao = data
            .filter(|data| g.descricao == nomes::descricao(*data, &g.culto))
            .map(|data| nomes::descricao(data, culto));
        self.gravar(id, "culto", culto)?;
        if let Some(descricao) = &descricao {
            self.gravar(id, "descricao", descricao)?;
        }
        Ok(descricao)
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

    // ---- vídeos que saem do computador ----

    /// O vídeo final ficou pronto: a gravação bruta vira sobra, junto com a
    /// versão anterior dele, se ficou em outro arquivo. Acontece tudo de uma
    /// vez, com o fim da tarefa: nada vira sobra sem o vídeo pronto registrado.
    pub fn concluir_render(&self, id: i64, arquivo_final: &str, anterior: Option<&str>) -> Resultado<()> {
        let mut con = self.con();
        let t = con.transaction()?;
        dispensar(&t, id, "arquivo")?;
        if let Some(anterior) = anterior {
            let sql = "INSERT OR IGNORE INTO sobras (arquivo, gravacao) VALUES (?1, ?2)";
            t.execute(sql, params![anterior, id])?;
        }
        // Vídeo novo, envio novo: o que já subiu era outra versão.
        t.execute(
            "UPDATE gravacoes SET arquivo_final = ?2, youtube_id = NULL, envio_url = NULL WHERE id = ?1",
            params![id, arquivo_final],
        )?;
        t.execute("DELETE FROM tarefas WHERE gravacao = ?1 AND tipo IN ('render', 'envio')", [id])?;
        // Toda pregação publicada fica com a transcrição, mesmo cortada à mão.
        t.execute(
            "INSERT INTO tarefas (gravacao, tipo)
             SELECT id, 'transcricao' FROM gravacoes WHERE id = ?1 AND NOT transcrita
             ON CONFLICT (gravacao, tipo) DO UPDATE SET estado = 'fila', erro = NULL",
            [id],
        )?;
        Ok(t.commit()?)
    }

    /// O YouTube recebeu o vídeo inteiro: o final vira sobra.
    pub fn concluir_video(&self, id: i64, youtube_id: &str) -> Resultado<()> {
        let mut con = self.con();
        let t = con.transaction()?;
        dispensar(&t, id, "arquivo_final")?;
        t.execute(
            "UPDATE gravacoes SET youtube_id = ?2, thumb_enviada = 0, envio_url = NULL, arquivo_final = NULL
             WHERE id = ?1",
            params![id, youtube_id],
        )?;
        Ok(t.commit()?)
    }

    /// Dispensa os dois vídeos de uma gravação que já está no YouTube.
    pub fn dispensar_videos(&self, id: i64) -> Resultado<()> {
        let mut con = self.con();
        let t = con.transaction()?;
        dispensar(&t, id, "arquivo")?;
        dispensar(&t, id, "arquivo_final")?;
        t.execute("UPDATE gravacoes SET arquivo_final = NULL WHERE id = ?1", [id])?;
        Ok(t.commit()?)
    }

    pub fn sobras(&self) -> Resultado<Vec<Sobra>> {
        let con = self.con();
        let mut consulta = con.prepare_cached("SELECT arquivo, gravacao FROM sobras")?;
        let sobras = consulta.query_map([], |l| Ok(Sobra { arquivo: l.get(0)?, gravacao: l.get(1)? }))?;
        Ok(sobras.collect::<Result<_, _>>()?)
    }

    pub fn esquecer_sobra(&self, arquivo: &str) -> Resultado<()> {
        self.con().execute("DELETE FROM sobras WHERE arquivo = ?1", [arquivo])?;
        Ok(())
    }

    /// Este caminho já é o do vídeo final de outra gravação, ou o de um vídeo
    /// que vai ser apagado? Um vídeo novo ali sairia junto com o antigo.
    pub fn ocupado(&self, arquivo: &str, id: i64) -> Resultado<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM sobras WHERE arquivo = ?1) OR EXISTS (
                       SELECT 1 FROM gravacoes WHERE arquivo_final = ?1 COLLATE NOCASE AND id <> ?2)";
        Ok(self.con().query_row(sql, params![arquivo, id], |l| l.get(0))?)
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

    /// O fim do trabalho pode já ter tirado a tarefa, e aí o número dela pode
    /// ser o de outra, criada em seguida.
    pub fn apagar_tarefa(&self, t: &Tarefa) -> Resultado<()> {
        self.con().execute(
            "DELETE FROM tarefas WHERE id = ?1 AND gravacao = ?2 AND tipo = ?3",
            params![t.id, t.gravacao, t.tipo.texto()],
        )?;
        Ok(())
    }
}

/// Põe a descrição pronta de hoje nas gravações, ainda não enviadas, em que
/// está a de uma versão antiga do aplicativo.
fn refazer_descricoes(con: &Connection, antiga: fn(&str) -> &str) -> Resultado<()> {
    let mut consulta = con
        .prepare("SELECT id, gravada_em, culto, descricao FROM gravacoes WHERE youtube_id IS NULL")?;
    let gravacoes: Vec<(i64, String, String, String)> = consulta
        .query_map([], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (id, quando, culto, descricao) in gravacoes {
        let Ok(data) = quando.parse::<NaiveDateTime>() else { continue };
        let nova = nomes::descricao(data, &culto);
        if descricao == antiga(&nova) {
            con.execute("UPDATE gravacoes SET descricao = ?2 WHERE id = ?1", params![id, nova])?;
        }
    }
    Ok(())
}

/// Marca para sair do computador o vídeo que está nesta coluna.
fn dispensar(con: &Connection, id: i64, coluna: &'static str) -> Resultado<()> {
    let sql = format!(
        "INSERT OR IGNORE INTO sobras (arquivo, gravacao)
         SELECT {coluna}, id FROM gravacoes WHERE id = ?1 AND {coluna} IS NOT NULL"
    );
    con.execute(&sql, [id])?;
    Ok(())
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
        sequencia: col(l, "sequencia")?,
        texto_thumb: col(l, "texto_thumb")?,
        descricao: col(l, "descricao")?,
        arquivo_final: col(l, "arquivo_final")?,
        publicar_em: col(l, "publicar_em")?,
        envio_url: col(l, "envio_url")?,
        youtube_id: col(l, "youtube_id")?,
        thumb_enviada: col(l, "thumb_enviada")?,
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
        // Cada um com o seu par de cores na thumbnail.
        let cores: std::collections::HashSet<_> = pregadores.iter().map(|p| p.cores.clone().unwrap()).collect();
        assert_eq!(cores.len(), 9);
    }

    #[test]
    fn visitante_nao_entra_no_cadastro_da_igreja() {
        let banco = Banco::de_teste();
        let novo = Pessoa { id: None, titulo: "Pr".into(), nome: "  João   Lima ".into(), cores: None };
        banco.salvar_pessoa(Cadastro::Visitantes, &novo).unwrap();
        let salvo = banco.pessoas(Cadastro::Visitantes).unwrap().remove(0);
        assert_eq!((salvo.nome.as_str(), &salvo.cores), ("João Lima", &None));
        assert_eq!(banco.pessoas(Cadastro::Pregadores).unwrap().len(), 9);

        let erro = banco.salvar_pessoa(Cadastro::Visitantes, &novo).unwrap_err();
        assert_eq!(erro.to_string(), "João Lima já está cadastrado.");

        let cores = Some(["#102030", "#405060"].map(String::from));
        banco.salvar_pessoa(Cadastro::Visitantes, &Pessoa { cores: cores.clone(), ..salvo }).unwrap();
        assert_eq!(banco.pessoas(Cadastro::Visitantes).unwrap()[0].cores, cores);
    }

    #[test]
    fn descricao_acompanha_o_culto_ate_alguem_escrever_outra() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        assert_eq!(banco.gravacao(id).unwrap().descricao, "Culto matutino. 27 de setembro de 2026.");
        let nova = banco.mudar_culto(id, "Santa Ceia").unwrap();
        assert_eq!(nova.as_deref(), Some("Culto Santa Ceia. 27 de setembro de 2026."));

        banco.gravar(id, "descricao", "Escrita à mão").unwrap();
        assert_eq!(banco.mudar_culto(id, "Matutino").unwrap(), None);
        let g = banco.gravacao(id).unwrap();
        assert_eq!((g.culto.as_str(), g.descricao.as_str()), ("Matutino", "Escrita à mão"));
    }

    /// Um banco como o de uma versão antiga do aplicativo.
    fn banco_na_versao(versao: i64, gravacoes: &[(&str, &str, Option<&str>)]) -> Banco {
        let con = Connection::open_in_memory().unwrap();
        con.execute_batch(include_str!("esquema.sql")).unwrap();
        con.pragma_update(None, "user_version", versao).unwrap();
        for (quando, descricao, youtube) in gravacoes {
            con.execute(
                "INSERT INTO gravacoes (arquivo, tamanho, gravada_em, culto, descricao, youtube_id)
                 VALUES (?1, 1, ?1, 'Matutino', ?2, ?3)",
                params![quando, descricao, youtube],
            )
            .unwrap();
        }
        Banco::preparar(con).unwrap()
    }

    #[test]
    fn banco_antigo_ganha_a_descricao_nas_gravacoes_sem_nenhuma() {
        let quando = "2026-09-27T10:38:28";
        let banco = banco_na_versao(1, &[(quando, "", None), ("2026-09-20T09:30:00", "", Some("abc123"))]);
        assert_eq!(banco.gravacao(1).unwrap().descricao, "Culto matutino. 27 de setembro de 2026.");
        assert_eq!(banco.gravacao(2).unwrap().descricao, "");
    }

    #[test]
    fn descricao_pronta_ganha_o_ponto_final_e_a_escrita_a_mao_nao_muda() {
        let quando = "2026-09-27T10:38:28";
        let sem_ponto = "Culto matutino. 27 de setembro de 2026";
        let casos = [(quando, sem_ponto, None), ("2026-09-20T09:30:00", "", None), ("2026-09-13T09:30:00", "Minha", None)];
        let banco = banco_na_versao(2, &casos);
        let descricoes = [1, 2, 3].map(|id| banco.gravacao(id).unwrap().descricao);
        assert_eq!(descricoes, ["Culto matutino. 27 de setembro de 2026.", "", "Minha"]);
        // Volta a acompanhar o culto, e as cores entram no cadastro que já existia.
        assert!(banco.mudar_culto(1, "Oração").unwrap().is_some());
        assert!(banco.pessoas(Cadastro::Pregadores).unwrap().iter().all(|p| p.cores.is_some()));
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
    fn video_pronto_dispensa_os_antigos_e_garante_a_transcricao() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        let bruto = banco.gravacao(id).unwrap().arquivo;
        banco.gravar(id, "youtube_id", "da versão antiga").unwrap();
        for tipo in [Tipo::Render, Tipo::Transcricao] {
            banco.enfileirar(id, tipo).unwrap();
        }
        let tarefa = banco.pegar_tarefa(&[Tipo::Transcricao]).unwrap().unwrap();
        banco.falhar_tarefa(tarefa.id, "sem memória").unwrap();
        banco.concluir_render(id, r"C:\p\novo.mp4", Some(r"C:\p\antigo.mp4")).unwrap();

        let g = banco.gravacao(id).unwrap();
        assert_eq!((g.arquivo_final.as_deref(), g.youtube_id), (Some(r"C:\p\novo.mp4"), None));
        let tarefas: Vec<_> = g.tarefas.iter().map(|t| (t.tipo, t.estado.as_str())).collect();
        assert_eq!(tarefas, [(Tipo::Transcricao, "fila")]);
        let mut sobras: Vec<_> = banco.sobras().unwrap().into_iter().map(|s| s.arquivo).collect();
        sobras.sort();
        assert_eq!(sobras, [r"C:\p\antigo.mp4", bruto.as_str()]);

        // Com o texto inteiro no banco, não há o que transcrever.
        banco.tirar_da_fila(id, Tipo::Transcricao).unwrap();
        banco.gravar(id, "transcrita", true).unwrap();
        banco.concluir_render(id, r"C:\p\novo.mp4", None).unwrap();
        assert!(banco.gravacao(id).unwrap().tarefas.is_empty());
    }

    #[test]
    fn nome_de_outra_gravacao_ou_marcado_para_apagar_esta_ocupado() {
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        let outra = banco.registrar(r"C:\v\b.mkv", 1, "2026-09-27T09:21:19", "").unwrap();
        banco.gravar(id, "arquivo_final", r"C:\p\A.mp4").unwrap();
        assert!(!banco.ocupado(r"C:\p\A.mp4", id).unwrap(), "é o desta gravação");
        assert!(banco.ocupado(r"c:\P\a.mp4", outra).unwrap());
        banco.concluir_video(id, "abc123").unwrap();
        assert!(banco.ocupado(r"c:\P\a.mp4", id).unwrap(), "vai ser apagado");
        assert!(!banco.ocupado(r"C:\p\B.mp4", id).unwrap());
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
