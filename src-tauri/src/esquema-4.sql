-- Versão 4: vídeos que já cumpriram o seu papel e ainda estão no computador. A
-- linha sai quando o arquivo some; a da gravação, com a transcrição, fica.
CREATE TABLE sobras (
    arquivo TEXT PRIMARY KEY COLLATE NOCASE,
    gravacao INTEGER NOT NULL REFERENCES gravacoes ON DELETE CASCADE
) WITHOUT ROWID;
