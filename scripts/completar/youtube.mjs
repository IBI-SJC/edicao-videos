// Login e chamadas à API do YouTube. O login não é o mesmo do aplicativo: baixar
// legendas e trocar título pedem uma permissão maior que a de enviar vídeos.
import { createHash, randomBytes } from "node:crypto";
import { once } from "node:events";
import { createServer } from "node:http";
import { setTimeout as esperar } from "node:timers/promises";
import { guardarSegredo, lerSegredo } from "./prosa.mjs";
import { Parada } from "./regras.mjs";

/** A menor permissão que serve. Ela também deixaria apagar vídeos, o que o script não faz. */
const ESCOPO = "https://www.googleapis.com/auth/youtube.force-ssl";
const SEGREDO = "youtube-edicao";

const PARADAS = {
  quotaExceeded:
    "A cota de hoje da API do YouTube acabou. Rode de novo amanhã, depois das 5 h, para continuar.",
  rateLimitExceeded:
    "O YouTube pediu para esperar. Rode de novo em alguns minutos, para continuar.",
  uploadRateLimitExceeded:
    "O YouTube não aceita mais thumbnails por enquanto. Rode de novo em algumas horas, para continuar.",
  accessNotConfigured: 'Ative a "YouTube Data API v3" no projeto do Google Cloud e rode de novo.',
  authError: "O login do YouTube venceu. Rode de novo para entrar outra vez.",
};

/** Entra com a permissão guardada. Na primeira vez, ou se ela venceu, abre o navegador. */
export async function conectar({ canal, abrir }) {
  const credencial = lerSegredo("google");
  if (!credencial) throw new Parada("Importe antes a credencial do Google nos ajustes do Prosa.");
  const youtube = new Youtube(JSON.parse(credencial));
  const permissao = lerSegredo(SEGREDO);
  if (!permissao || !(await youtube.renovar(permissao))) await youtube.entrar(canal, abrir);
  return youtube;
}

class Youtube {
  #credencial;
  #permissao;
  #acesso;

  constructor(credencial) {
    this.#credencial = credencial;
  }

  /** O acesso vale uma hora; a permissão serve para pedir outro. Devolve se ela ainda vale. */
  async renovar(permissao = this.#permissao) {
    const campos = { grant_type: "refresh_token", refresh_token: permissao };
    const login = await this.#pedirAcesso(campos);
    if (login.error === "invalid_grant") return false;
    if (login.error) throw new Parada(`O Google recusou o login (${login.error}).`);
    this.#permissao = permissao;
    this.#acesso = login.access_token;
    return true;
  }

  async entrar(canal, abrir) {
    const servidor = createServer().listen(0, "127.0.0.1");
    await once(servidor, "listening");
    const redirect_uri = `http://127.0.0.1:${servidor.address().port}`;
    const [code_verifier, state] = [1, 2].map(() => randomBytes(32).toString("base64url"));
    const campos = new URLSearchParams({
      client_id: this.#credencial.client_id,
      redirect_uri,
      response_type: "code",
      scope: ESCOPO,
      code_challenge: createHash("sha256").update(code_verifier).digest("base64url"),
      code_challenge_method: "S256",
      state,
      // Sem isto o Google só manda a permissão duradoura no primeiro login.
      access_type: "offline",
      prompt: "consent select_account",
    });
    const endereco = `https://accounts.google.com/o/oauth2/v2/auth?${campos}`;
    console.log("Entre com a conta do canal no navegador. Se ele não abrir, use este endereço:");
    console.log(`${endereco}\n`);
    abrir(endereco);
    const code = await esperarCodigo(servidor, state);

    const volta = { code, code_verifier, redirect_uri };
    const login = await this.#pedirAcesso({ grant_type: "authorization_code", ...volta });
    if (login.error) throw new Parada(`O Google recusou o login (${login.error}).`);
    if (!login.scope?.includes(ESCOPO) || !login.refresh_token) {
      throw new Parada(
        "O Google não liberou a edição dos vídeos. Rode de novo e aceite a permissão.",
      );
    }
    this.#permissao = login.refresh_token;
    this.#acesso = login.access_token;
    const { items } = await this.#ler("channels", { part: "snippet", mine: true });
    const nome = items?.[0]?.snippet.title;
    if (!nome || (canal && nome !== canal)) {
      const entrou = nome ?? "uma conta sem canal";
      throw new Parada(`Você entrou em ${entrou}, e o canal do Prosa é ${canal}. Rode de novo.`);
    }
    guardarSegredo(SEGREDO, login.refresh_token);
  }

  async #pedirAcesso(campos) {
    const { client_id, client_secret } = this.#credencial;
    const body = new URLSearchParams({ client_id, client_secret, ...campos });
    const resposta = await buscar("https://oauth2.googleapis.com/token", { method: "POST", body });
    return resposta.json().catch(() => ({ error: `status ${resposta.status}` }));
  }

  async #pedir(caminho, parametros, opcoes = {}) {
    const endereco = `https://www.googleapis.com/${caminho}?${new URLSearchParams(parametros)}`;
    const tentar = () => {
      const headers = { ...opcoes.headers, Authorization: `Bearer ${this.#acesso}` };
      return buscar(endereco, { ...opcoes, headers });
    };
    let resposta = await tentar();
    if (resposta.status === 401 && (await this.renovar())) resposta = await tentar();
    if (resposta.ok) return resposta;
    const { error } = await resposta.json().catch(() => ({}));
    const motivo = error?.errors?.[0]?.reason;
    const parada = PARADAS[motivo] ?? (resposta.status === 429 && PARADAS.rateLimitExceeded);
    if (parada) throw new Parada(parada);
    const detalhe = error?.message?.replace(/<[^>]*>/g, "") ?? "sem detalhes";
    throw new Error(`o YouTube recusou (${resposta.status} ${motivo ?? ""}): ${detalhe}`);
  }

  async #ler(recurso, parametros) {
    return (await this.#pedir(`youtube/v3/${recurso}`, parametros)).json();
  }

  /** Todos os vídeos do canal, inclusive os privados. Os `conhecidos` são conferidos sempre. */
  async videos(conhecidos) {
    const { items } = await this.#ler("channels", { part: "contentDetails", mine: true });
    const playlistId = items[0].contentDetails.relatedPlaylists.uploads;
    const ids = new Set();
    let total = Infinity;
    // A lista de envios repete alguns vídeos e esconde outros tantos. Quais são eles
    // depende do tamanho da página: muda o tamanho até aparecerem todos.
    for (let maxResults = 50; ids.size < total && maxResults > 40; maxResults--) {
      let pagina = {};
      do {
        const seguinte = pagina.nextPageToken && { pageToken: pagina.nextPageToken };
        const parametros = { part: "contentDetails", playlistId, maxResults, ...seguinte };
        pagina = await this.#ler("playlistItems", parametros);
        total = pagina.pageInfo.totalResults;
        for (const item of pagina.items) ids.add(item.contentDetails.videoId);
      } while (pagina.nextPageToken);
    }
    if (ids.size < total) {
      console.log(`Atenção: o YouTube só mostrou ${ids.size} dos ${total} vídeos do canal.`);
    }

    const videos = [];
    const faltam = [...new Set([...conhecidos, ...ids])];
    while (faltam.length) videos.push(...(await this.#detalhes(faltam.splice(0, 50))));
    return videos;
  }

  /** Como o vídeo está agora no canal. */
  async video(id) {
    return (await this.#detalhes([id]))[0];
  }

  async #detalhes(ids) {
    const parametros = { part: "snippet,status,contentDetails", id: ids.join(",") };
    return (await this.#ler("videos", parametros)).items;
  }

  /** A legenda em português, em SRT: a que alguém enviou ou, sem ela, a automática. */
  async legenda(id) {
    const { items } = await this.#ler("captions", { part: "snippet", videoId: id });
    const servem = items.filter(
      ({ snippet }) => snippet.language.startsWith("pt") && snippet.status === "serving",
    );
    const automatica = ({ snippet }) => snippet.trackKind.toLowerCase() === "asr";
    const legenda = servem.find((l) => !automatica(l)) ?? servem[0];
    if (!legenda) {
      const outras = items.map(({ snippet }) => snippet.language).join(", ") || "nenhuma";
      throw new Error(`falta a legenda em português no YouTube (as que existem: ${outras})`);
    }
    const caminho = `youtube/v3/captions/${encodeURIComponent(legenda.id)}`;
    return (await this.#pedir(caminho, { tfmt: "srt" })).text();
  }

  async porThumbnail(id, png) {
    await this.#pedir(
      "upload/youtube/v3/thumbnails/set",
      { uploadType: "media", videoId: id },
      {
        method: "POST",
        headers: { "Content-Type": "image/png" },
        body: png,
      },
    );
  }

  /** Troca o título e a descrição. O YouTube apaga o que não vai junto: repete o resto. */
  async atualizar({ id, snippet: { categoryId, tags } }, title, description) {
    const idioma = { defaultLanguage: "pt-BR", defaultAudioLanguage: "pt-BR" };
    await this.#pedir(
      "youtube/v3/videos",
      { part: "snippet" },
      {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id, snippet: { title, description, categoryId, tags, ...idioma } }),
      },
    );
  }
}

/** Espera o navegador voltar do Google com o código do login. */
function esperarCodigo(servidor, state) {
  const { promise, resolve, reject } = Promise.withResolvers();
  servidor.on("request", (pedido, resposta) => {
    const volta = new URL(pedido.url, "http://127.0.0.1").searchParams;
    // O navegador também pede o favicon.
    if (volta.get("state") !== state) return resposta.writeHead(404).end();
    const codigo = volta.get("code");
    const texto = codigo ? "Tudo certo! Pode voltar ao terminal." : "O acesso não foi liberado.";
    resposta.setHeader("Content-Type", "text/html; charset=utf-8");
    const estilo = "font:20px system-ui;text-align:center;margin-top:20vh";
    resposta.end(`<!doctype html><title>Prosa</title><p style="${estilo}">${texto}`, () =>
      codigo ? resolve(codigo) : reject(new Parada("O acesso ao YouTube não foi liberado.")),
    );
  });
  const demorou = new Parada("O login não foi concluído em 10 minutos. Rode de novo.");
  setTimeout(reject, 600_000, demorou).unref();
  return promise.finally(() => {
    servidor.close();
    servidor.closeAllConnections();
  });
}

/** Tenta de novo quando a rede falha ou o Google está com problemas. */
async function buscar(endereco, opcoes) {
  for (let tentativa = 0; ; tentativa++) {
    const signal = AbortSignal.timeout(120_000);
    const resposta = await fetch(endereco, { ...opcoes, signal }).catch(() => null);
    const ultima = tentativa === 4;
    if (resposta && (resposta.status < 500 || ultima)) return resposta;
    if (ultima) throw new Parada("O YouTube não respondeu. Confira a internet e rode de novo.");
    await esperar(1000 * 2 ** tentativa);
  }
}
