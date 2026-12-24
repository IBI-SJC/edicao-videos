import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, type Campo, type DadosDeAjustes, type Gravacao, type Progresso } from "./api";
import { Avisos, useTentar } from "./avisos";
import { Lista } from "./componentes/Lista";
import { TelaAjustes } from "./telas/Ajustes";
import { TelaGravacao } from "./telas/Gravacao";

export const App = () => (
  <Avisos>
    <Janela />
  </Avisos>
);

function Janela() {
  const tentar = useTentar();
  const [gravacoes, setGravacoes] = useState<Gravacao[] | null>(null);
  const [ajustes, setAjustes] = useState<DadosDeAjustes | null>(null);
  const [aberta, setAberta] = useState<number | "ajustes" | null>(null);

  // Uma busca por vez. Se algo mudar no meio, o resultado já nasce velho:
  // é descartado e a lista é buscada de novo.
  const buscando = useRef(false);
  const mudou = useRef(false);
  const recarregar = useCallback(async () => {
    mudou.current = true;
    if (buscando.current) return;
    buscando.current = true;
    await tentar(async () => {
      while (mudou.current) {
        mudou.current = false;
        const lista = await api.listar();
        if (!mudou.current) setGravacoes(lista);
      }
    }, true);
    buscando.current = false;
  }, [tentar]);

  const recarregarAjustes = useCallback(
    () => tentar(async () => setAjustes(await api.ajustes()), true),
    [tentar],
  );

  const trocar = useCallback((id: number, campos: Partial<Gravacao>) => {
    setGravacoes((lista) => lista && lista.map((g) => (g.id === id ? { ...g, ...campos } : g)));
  }, []);

  const preencher = useCallback(
    (id: number, campo: Campo, valor: string) => {
      mudou.current = true;
      trocar(id, { [campo]: valor });
      return tentar(async () => {
        const descricao = await api.preencher(id, campo, valor);
        if (descricao !== null) trocar(id, { descricao });
      });
    },
    [tentar, trocar],
  );

  useEffect(() => {
    recarregar();
    recarregarAjustes();
    const ouvintes = [
      listen("mudou", recarregar),
      listen<Progresso>("progresso", ({ payload: p }) =>
        setGravacoes((lista) =>
          lista && lista.map((g) => {
            if (g.id !== p.gravacao) return g;
            const andar = (t: Gravacao["tarefas"][number]) =>
              t.tipo === p.tipo ? { ...t, progresso: p.valor } : t;
            return { ...g, tarefas: g.tarefas.map(andar) };
          }),
        ),
      ),
    ];
    // Voltar do OBS ou do Explorador pode trazer gravações novas.
    window.addEventListener("focus", recarregar);
    return () => {
      window.removeEventListener("focus", recarregar);
      for (const ouvinte of ouvintes) ouvinte.then((parar) => parar());
    };
  }, [recarregar, recarregarAjustes]);

  // Mede as durações uma a uma, sem segurar a lista.
  const medidas = useRef(new Set<number>());
  useEffect(() => {
    const falta = gravacoes?.find(
      (g) => g.duracao === null && g.bruto && !g.gravando && !medidas.current.has(g.id),
    );
    if (!falta) return;
    medidas.current.add(falta.id);
    api
      .medirDuracao(falta.id)
      .catch(() => null)
      .then((duracao) => trocar(falta.id, { duracao }));
  }, [gravacoes, trocar]);

  const trabalhando = useRef(false);
  trabalhando.current =
    gravacoes?.some((g) => g.tarefas.some((t) => t.estado !== "falhou")) ?? false;
  useEffect(() => {
    const ouvinte = getCurrentWindow().onCloseRequested(async (evento) => {
      if (!trabalhando.current) return;
      const fechar = await ask(
        "Ainda há trabalho em andamento. Se fechar agora, ele continua quando o aplicativo for aberto de novo.",
        { title: "Fechar o aplicativo?", kind: "warning", okLabel: "Fechar", cancelLabel: "Continuar" },
      );
      if (!fechar) evento.preventDefault();
    });
    return () => void ouvinte.then((parar) => parar());
  }, []);

  /** Troca de tela, deixando para trás o aviso da anterior. */
  const abrir = (qual: number | "ajustes") => tentar(async () => setAberta(qual));

  const gravacao = gravacoes?.find((g) => g.id === aberta);
  const outras = gravacoes?.filter((g) => g !== gravacao) ?? [];
  const sequencias = [...new Set(outras.map((g) => g.sequencia.trim()).filter(Boolean))];
  return (
    <div className="janela">
      <Lista gravacoes={gravacoes} aberta={aberta} abrir={abrir} />
      {ajustes && aberta === "ajustes" && (
        <TelaAjustes dados={ajustes} recarregar={recarregarAjustes} />
      )}
      {ajustes && gravacao && (
        <TelaGravacao
          key={gravacao.id}
          g={gravacao}
          ajustes={ajustes}
          sequencias={sequencias}
          recarregarAjustes={recarregarAjustes}
          preencher={(campo, valor) => preencher(gravacao.id, campo, valor)}
          trocar={(campos) => trocar(gravacao.id, campos)}
          abrirAjustes={() => abrir("ajustes")}
        />
      )}
      {!gravacao && aberta !== "ajustes" && (
        <main className="vazio">
          <p>Escolha uma gravação na lista para começar.</p>
        </main>
      )}
    </div>
  );
}
