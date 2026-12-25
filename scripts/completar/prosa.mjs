// O que o script aproveita do Prosa deste computador: os ajustes e os pregadores
// do banco, que só é lido, e as chaves guardadas no Windows.
import { existsSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { Entry } from "@napi-rs/keyring";
import { Parada } from "./regras.mjs";

/** O mesmo nome que está em src-tauri/src/segredos.rs. */
const SERVICO = "Editor de Pregações";

export const lerSegredo = (nome) => new Entry(SERVICO, nome).getPassword();
export const guardarSegredo = (nome, valor) => new Entry(SERVICO, nome).setPassword(valor);

export function lerAjustes() {
  const pasta =
    process.env.PROSA_DADOS ?? join(process.env.LOCALAPPDATA, "br.ibisjc.editorpregacoes");
  const arquivo = join(pasta, "banco.sqlite");
  if (!existsSync(arquivo)) throw new Parada(`Não achei os dados do Prosa em ${arquivo}.`);
  const banco = new DatabaseSync(arquivo, { readOnly: true });
  try {
    const { json } = banco.prepare("SELECT json FROM config").get();
    const pessoas = banco
      .prepare("SELECT nome, cores FROM pregadores UNION ALL SELECT nome, cores FROM visitantes")
      .all()
      .map(({ nome, cores }) => ({ nome, cores: cores && JSON.parse(cores) }));
    return { ...JSON.parse(json), pessoas };
  } finally {
    banco.close();
  }
}
