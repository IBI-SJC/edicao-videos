import { useEffect, useRef } from "react";
import { Download } from "lucide-react";
import { api, type Campo, type DadosDeAjustes, type Gravacao } from "../api";
import { useTentar } from "../avisos";
import { type Conteudo, desenhar, gerar } from "../thumbnail/desenho";

/** O que vai na thumbnail da gravação. */
export function conteudo(g: Gravacao, ajustes: DadosDeAjustes): Conteudo {
  const pessoas = [...ajustes.pregadores, ...ajustes.visitantes];
  const pessoa = pessoas.find((p) => g.pregador.endsWith(`. ${p.nome}`));
  return {
    titulo: g.textoThumb.trim() || g.titulo,
    sequencia: g.sequencia.trim(),
    cores: pessoa?.cores ?? ajustes.config.coresVisitantes,
  };
}

/** A thumbnail como ela é, redesenhada a cada mudança. */
export function Thumbnail({ titulo, sequencia, cores: [esquerda, direita] }: Conteudo) {
  const tentar = useTentar();
  const tela = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    tentar(() => desenhar(tela.current!, { titulo, sequencia, cores: [esquerda, direita] }), true);
  }, [tentar, titulo, sequencia, esquerda, direita]);
  return (
    <canvas ref={tela} className="thumbnail" role="img" aria-label={`Thumbnail: ${titulo}`} />
  );
}

interface Props {
  g: Gravacao;
  ajustes: DadosDeAjustes;
  preencher: (campo: Campo, valor: string) => Promise<boolean>;
}

export function EditarThumbnail({ g, ajustes, preencher }: Props) {
  const tentar = useTentar();
  const salvar = async () => api.salvarThumbnail(g.id, await gerar(conteudo(g, ajustes)));
  return (
    <>
      <label htmlFor="texto-thumb">Thumbnail</label>
      <Thumbnail {...conteudo(g, ajustes)} />
      <textarea
        id="texto-thumb"
        aria-label="Texto da thumbnail"
        rows={1}
        value={g.textoThumb}
        placeholder={g.titulo}
        onChange={(e) => preencher("textoThumb", e.target.value)}
      />
      <div className="linha">
        <span className="dica">Em branco, usa o título. Enter muda de linha.</span>
        <button className="texto" onClick={() => tentar(salvar)}><Download /> Salvar imagem</button>
      </div>
    </>
  );
}
