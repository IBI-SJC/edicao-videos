CREATE TABLE config (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL
);

CREATE TABLE pregadores (
    id INTEGER PRIMARY KEY,
    titulo TEXT NOT NULL CHECK (titulo IN ('Ir', 'Pr')),
    nome TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE visitantes (
    id INTEGER PRIMARY KEY,
    titulo TEXT NOT NULL CHECK (titulo IN ('Ir', 'Pr')),
    nome TEXT NOT NULL UNIQUE COLLATE NOCASE
);

INSERT INTO pregadores (titulo, nome) VALUES
    ('Ir', 'Amarildo Freire'),
    ('Ir', 'Bruno Freire'),
    ('Ir', 'Daniel Moura'),
    ('Ir', 'Gabriel Augusto'),
    ('Ir', 'Guilherme Santos'),
    ('Ir', 'José Bezerra'),
    ('Ir', 'Victor Ferro'),
    ('Ir', 'Victor Freire'),
    ('Pr', 'Waldir Ferro');

-- Tempos em segundos, contados a partir do começo da gravação bruta.
CREATE TABLE gravacoes (
    id INTEGER PRIMARY KEY,
    arquivo TEXT NOT NULL UNIQUE COLLATE NOCASE,
    tamanho INTEGER NOT NULL,
    gravada_em TEXT NOT NULL,
    duracao REAL,
    culto TEXT NOT NULL,
    pregador TEXT NOT NULL DEFAULT '',   -- como vai no título: "Ir. Victor Ferro"
    transcrita INTEGER NOT NULL DEFAULT 0,
    sugestao TEXT,                       -- JSON: cortes apontados pela IA
    aviso_ia TEXT,                       -- por que a última sugestão falhou
    inicio REAL,
    fim REAL,
    titulo TEXT NOT NULL DEFAULT '',     -- só a parte editável, sem o pregador
    opcoes TEXT NOT NULL DEFAULT '[]',   -- JSON: títulos sugeridos
    descricao TEXT NOT NULL DEFAULT '',
    arquivo_final TEXT,
    publicar_em TEXT,                    -- UTC; vazio = manter privado
    envio_url TEXT,                      -- sessão do YouTube, para retomar o envio
    youtube_id TEXT
);

CREATE TABLE partes (
    gravacao INTEGER NOT NULL REFERENCES gravacoes ON DELETE CASCADE,
    ordem INTEGER NOT NULL,
    inicio REAL NOT NULL,
    fim REAL NOT NULL,
    feita INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (gravacao, ordem)
) WITHOUT ROWID;

CREATE TABLE trechos (
    id INTEGER PRIMARY KEY,
    gravacao INTEGER NOT NULL REFERENCES gravacoes ON DELETE CASCADE,
    inicio REAL NOT NULL,
    fim REAL NOT NULL,
    texto TEXT NOT NULL
);
CREATE INDEX trechos_por_tempo ON trechos (gravacao, inicio);

-- Tarefa concluída sai da tabela: o resultado fica na gravação.
CREATE TABLE tarefas (
    id INTEGER PRIMARY KEY,
    gravacao INTEGER NOT NULL REFERENCES gravacoes ON DELETE CASCADE,
    tipo TEXT NOT NULL CHECK (tipo IN ('transcricao', 'render', 'envio')),
    estado TEXT NOT NULL DEFAULT 'fila' CHECK (estado IN ('fila', 'rodando', 'falhou')),
    erro TEXT,
    UNIQUE (gravacao, tipo)
);
