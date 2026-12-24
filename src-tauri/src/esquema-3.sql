-- Versão 3: sequências de mensagens e thumbnails.
ALTER TABLE gravacoes ADD COLUMN sequencia TEXT NOT NULL DEFAULT '';
ALTER TABLE gravacoes ADD COLUMN texto_thumb TEXT NOT NULL DEFAULT '';   -- vazio = o próprio título
ALTER TABLE gravacoes ADD COLUMN thumb_enviada INTEGER NOT NULL DEFAULT 0;

-- JSON com as duas cores do degradê; vazio = as dos visitantes, nos ajustes.
ALTER TABLE pregadores ADD COLUMN cores TEXT;
ALTER TABLE visitantes ADD COLUMN cores TEXT;

UPDATE pregadores SET cores = CASE nome
    WHEN 'Amarildo Freire' THEN '["#71b5fa","#72c1e8"]'
    WHEN 'Bruno Freire' THEN '["#e0566b","#b03a63"]'
    WHEN 'Daniel Moura' THEN '["#757575","#acacac"]'
    WHEN 'Gabriel Augusto' THEN '["#ab88ff","#c92aff"]'
    WHEN 'Guilherme Santos' THEN '["#268c33","#397551"]'
    WHEN 'José Bezerra' THEN '["#96d97f","#688449"]'
    WHEN 'Victor Ferro' THEN '["#7284fb","#7e73d6"]'
    WHEN 'Victor Freire' THEN '["#dd9a2b","#b5701e"]'
    WHEN 'Waldir Ferro' THEN '["#2de2c8","#ccc12e"]'
END;
