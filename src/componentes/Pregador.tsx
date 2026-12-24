import { type FormEvent, useRef, useState } from "react";
import { api, type DadosDeAjustes, type Pessoa } from "../api";
import { useTentar } from "../avisos";

interface Props {
  valor: string;
  ajustes: DadosDeAjustes;
  recarregarAjustes: () => Promise<unknown>;
  escolher: (nome: string) => Promise<boolean>;
}

const NOVO = "novo";
export const VAZIA: Pessoa = { id: null, titulo: "Ir", nome: "", cores: null };
export const comTitulo = (p: Pessoa) => `${p.titulo}. ${p.nome}`;
export const emOrdem = (pessoas: Pessoa[]) =>
  pessoas.toSorted((a, b) => comTitulo(a).localeCompare(comTitulo(b), "pt-BR"));

export function Pregador({ valor, ajustes, recarregarAjustes, escolher }: Props) {
  const tentar = useTentar();
  const janela = useRef<HTMLDialogElement>(null);
  const [novo, setNovo] = useState(VAZIA);
  const grupos: [string, string[]][] = [
    ["Irmãos e pastores", emOrdem(ajustes.pregadores).map(comTitulo)],
    ["Visitantes", emOrdem(ajustes.visitantes).map(comTitulo)],
  ];
  // Quem saiu do cadastro continua valendo nas gravações antigas.
  const conhecido = !valor || grupos.some(([, nomes]) => nomes.includes(valor));

  async function cadastrar(evento: FormEvent) {
    evento.preventDefault();
    if (!(await tentar(() => api.salvarPessoa("visitantes", novo)))) return;
    await recarregarAjustes();
    await escolher(comTitulo({ ...novo, nome: novo.nome.trim().replace(/\s+/g, " ") }));
    janela.current?.close();
  }

  return (
    <>
      <label>
        Pregador
        <select
          value={valor}
          onChange={(e) => {
            if (e.target.value !== NOVO) return void escolher(e.target.value);
            setNovo(VAZIA);
            janela.current?.showModal();
          }}
        >
          <option value="" disabled>Escolha…</option>
          {!conhecido && <option>{valor}</option>}
          {grupos.map(([grupo, nomes]) => nomes.length > 0 && (
            <optgroup key={grupo} label={grupo}>
              {nomes.map((nome) => <option key={nome}>{nome}</option>)}
            </optgroup>
          ))}
          <option value={NOVO}>Novo visitante…</option>
        </select>
      </label>
      <dialog ref={janela}>
        <form onSubmit={cadastrar}>
          <h3>Novo visitante</h3>
          <div className="linha">
            <select
              aria-label="Tratamento"
              value={novo.titulo}
              onChange={(e) => setNovo({ ...novo, titulo: e.target.value as Pessoa["titulo"] })}
            >
              <option value="Ir">Ir.</option>
              <option value="Pr">Pr.</option>
            </select>
            <input
              aria-label="Nome"
              placeholder="Nome e sobrenome"
              required
              autoFocus
              value={novo.nome}
              onChange={(e) => setNovo({ ...novo, nome: e.target.value })}
            />
          </div>
          <div className="linha fim">
            <button type="button" onClick={() => janela.current?.close()}>Cancelar</button>
            <button className="principal">Cadastrar</button>
          </div>
        </form>
      </dialog>
    </>
  );
}
