// Pede os títulos ao Claude como o Prosa pede (src-tauri/src/ia.rs): com o mesmo
// modelo e o mesmo prompt. Só o texto da transcrição sai do computador.
import { readFileSync } from "node:fs";
import Anthropic from "@anthropic-ai/sdk";
import { betaJSONSchemaOutputFormat } from "@anthropic-ai/sdk/helpers/beta/json-schema";
import { lerSegredo } from "./prosa.mjs";
import { Parada, espacoDoTitulo, limparTitulos } from "./regras.mjs";

const PROMPT = new URL("../../src-tauri/src/prompts/titulo.txt", import.meta.url);
const FORMATO = `\
Você recebe a transcrição automática da mensagem, com erros de reconhecimento. Devolva três \
títulos diferentes entre si, sem passar do limite de caracteres pedido. O primeiro é o que o \
aplicativo adota enquanto ninguém escolhe outro. Não inclua o nome da sequência, o do pregador, a \
data nem o culto: o aplicativo acrescenta a sequência e o pregador depois do título.`;
const RESPOSTA = betaJSONSchemaOutputFormat({
  type: "object",
  properties: { titulos: { type: "array", items: { type: "string" } } },
  required: ["titulos"],
  additionalProperties: false,
});

/** Três títulos que cabem no limite. O primeiro é o mais curto, de duas a cinco palavras. */
export async function sugerirTitulos(video, transcricao, { modeloIa, promptTitulo }) {
  const apiKey = lerSegredo("claude");
  if (!apiKey) throw new Parada("Cadastre antes a chave do Claude nos ajustes do Prosa.");
  // Endereço e chave explícitos: variáveis de ambiente de outros programas não valem aqui.
  const claude = new Anthropic({
    apiKey,
    authToken: null,
    baseURL: "https://api.anthropic.com",
    maxRetries: 5,
  });
  const limite = espacoDoTitulo(video);
  const sequencia = video.sequencia.trim();
  const pergunta = [
    `Cada título pode ter até ${limite} caracteres.`,
    ...(sequencia ? [`A mensagem faz parte da sequência "${sequencia}".`] : []),
    ...(video.opcoes.length ? [`Já sugeridos, não repita: ${video.opcoes.join("; ")}`] : []),
    `\nTranscrição:\n${transcricao}`,
  ].join("\n");
  const sistema = promptTitulo ?? readFileSync(PROMPT, "utf8");

  const resposta = await claude.beta.messages
    .parse({
      model: modeloIa,
      max_tokens: 16_000,
      system: `${sistema.trim()}\n\n${FORMATO}`,
      messages: [{ role: "user", content: pergunta }],
      output_config: { effort: "medium", format: RESPOSTA },
      // Se um filtro de segurança recusar a pergunta por engano, a própria API
      // tenta outro modelo.
      betas: ["server-side-fallback-2026-07-01"],
      fallbacks: "default",
    })
    .catch((erro) => {
      throw explicar(erro);
    });
  const titulos = limparTitulos(resposta.parsed_output?.titulos ?? [], limite);
  if (!titulos.length) throw new Error("o Claude não sugeriu um título que coubesse; rode de novo");
  return titulos;
}

function explicar(erro) {
  if (erro instanceof Anthropic.AuthenticationError) {
    return new Parada("O Claude recusou a chave. Confira nos ajustes do Prosa.");
  }
  if (erro.status === 402 || erro.message.includes("credit balance")) {
    return new Parada("Acabaram os créditos da conta do Claude.");
  }
  if (erro.status === 429 || erro.status === 529) {
    return new Parada(
      "O Claude está ocupado agora. Rode de novo em alguns minutos, para continuar.",
    );
  }
  if (erro instanceof Anthropic.APIConnectionError) {
    return new Parada("O Claude não respondeu. Confira a internet e rode de novo.");
  }
  return new Error(`o Claude respondeu com erro: ${erro.message}`);
}
