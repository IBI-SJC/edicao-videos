# Prosa

Aplicativo para Windows que leva uma pregação gravada no OBS até o YouTube:

1. lista as gravações da pasta de vídeos;
2. transcreve a gravação no próprio computador;
3. sugere onde começa e onde termina a mensagem, e o título;
4. junta as vinhetas com crossfade e renderiza;
5. desenha a thumbnail, com o título e as cores de quem pregou;
6. envia ao YouTube como privado, com data para ficar público se você quiser.

Nada é renderizado nem enviado sem você confirmar. Para não encher o disco, a gravação bruta é
apagada quando o vídeo fica pronto, e o vídeo pronto, quando chega ao YouTube. As transcrições ficam
guardadas.

## Instalar

Baixe o instalador na página de [releases](https://github.com/IBI-SJC/edicao-videos/releases) e abra.
O FFmpeg, o Whisper e o modelo de voz já vão dentro dele: não é preciso instalar mais nada.

- Windows 10 ou 11, de 64 bits.
- Uns 2 GB livres para instalar, mais o espaço dos vídeos.
- O instalador não tem assinatura digital. Se o Windows disser que protegeu o computador, clique em
  "Mais informações" e depois em "Executar assim mesmo".
- Se a versão antiga, o "Editor de Pregações", estiver instalada, desinstale-a sem marcar **Remover
  dados do programa**: o Prosa usa a mesma pasta de dados.

## Configurar

Tudo fica em **Irmãos, visitantes e prompts**, no rodapé da lista de gravações. Sem o Claude, os
cortes e o título são manuais; sem o YouTube, o vídeo pronto fica só na pasta.

### Claude

A chave é da API do Claude, que é cobrada à parte, por uso: alguns centavos de dólar por pregação.

1. Abra a [página de chaves](https://platform.claude.com/keys/api-keys) e entre, ou crie a conta.
2. Clique em **Create key**. Em **Linked account**, escolha o seu nome; em **Scope**, um workspace, e
   não **Organization**.
3. Copie a chave, que só aparece uma vez, e cole no aplicativo.
4. Coloque créditos em [Billing](https://platform.claude.com/spending/billing). Quem assina o Claude
   Max, Ultra ou Team pode usar os
   [créditos mensais do plano](https://platform.claude.com/docs/en/about-claude/api-credits-for-subscribers).

Só o texto da transcrição vai para o Claude, nunca o áudio nem o vídeo.

### YouTube

O envio usa um projeto seu no Google Cloud, sem custo. Entre com a conta Google do canal.

1. Abra o [modo pessoal do Google Cloud](https://console.cloud.google.com/auth/overview/personal),
   crie o projeto, escolha **Desktop app** (app para computador), aceite os termos e clique em
   **Continue**.
2. Em **OAuth client created**, clique em **Download JSON**. Essa janela não aparece de novo.
3. No mesmo projeto, ative a
   [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
4. No aplicativo, importe o arquivo baixado e clique em **Conectar canal**.

No modo pessoal, só a conta que criou o projeto consegue conectar. Se o canal for de uma conta de
marca e o Google responder `client_user_mismatch`, crie outro projeto no modo externo:

1. Na [Google Auth Platform](https://console.cloud.google.com/auth/overview), clique em
   **Get started**, dê um nome e escolha o público **External**.
2. Em **Audience**, clique em **Publish app**. Em modo de teste, o Google desconecta o canal a cada
   7 dias.
3. Em **Clients**, crie um cliente do tipo **Desktop app** e baixe o JSON. Ative a YouTube Data API v3
   e conecte como acima. O Google vai avisar que não verificou o aplicativo: como ele é seu, siga
   pelas opções avançadas do aviso.

### Prompts

Os textos que orientam a IA nos cortes e no título são editáveis, e **Restaurar padrão** traz o
original de volta. Para ver o efeito de uma mudança, abra uma gravação já transcrita e clique em
**Sugerir de novo**, nos cortes, ou em **Sugerir outros**, no título. Os cortes em que você já mexeu
não mudam.

### Cores das thumbnails

Cada irmão ou pastor tem as suas duas cores de fundo, e os visitantes dividem um par. Para mudar,
clique no lápis ao lado do nome, em **Irmãos e pastores**, ou use as cores que ficam embaixo da lista
de **Visitantes**.

### Vinhetas e pastas

O aplicativo procura as gravações em `Vídeos` e as vinhetas em `Vídeos\Edição`, com os nomes
`VINHETA ABERTURA` e `VINHETA FECHAMENTO`. Se estiverem em outro lugar, escolha em
**Pastas e vinhetas**.

## Usar

1. Escolha a gravação e clique em **Transcrever e sugerir cortes**. O começo e o fim são transcritos
   primeiro, em uns 3 minutos: dá para escolher os cortes sem esperar o resto, que leva uns 12
   minutos numa pregação de 40.
2. Confira o início e o fim. Para mudar, clique em uma frase da transcrição, arraste o marcador na
   onda ou use os botões de um segundo. **Ouvir corte** toca só aquele ponto.
3. Escolha o culto e o pregador, no alto da tela, e clique em **Aprovar cortes**. O vídeo com as
   vinhetas fica em `Vídeos\Youtube`, com nome como `2026-09-27 - Matutino - Ir. Victor Ferro.mp4`.
   Quando ele fica pronto, a gravação bruta é apagada, sem passar pela lixeira, e os cortes não
   mudam mais. Se ela ainda não foi transcrita, o som fica guardado e a transcrição começa sozinha.
4. Assista ao resultado e ajuste o título. O nome do pregador entra sozinho no fim. Se a mensagem for
   parte de uma sequência, escreva o nome dela: o título vira
   `O objetivo da fé - Distorções da Fé - Ir. Gabriel Augusto`, e a thumbnail passa a ser a das
   sequências.
5. Confira a thumbnail, que acompanha o título. Se ele for longo demais para ela, escreva um texto
   mais curto logo abaixo.
6. Confira a descrição, que já vem como `Culto matutino. 27 de setembro de 2026.` e acompanha o culto
   escolhido até você escrever outra.
7. Escolha entre manter privado e agendar, e clique em **Enviar vídeo**. A thumbnail vai junto, e
   depois ainda dá para trocá-la na mesma tela. Terminado o envio, o vídeo é apagado do computador.

O início é o instante em que a vinheta de abertura termina de sumir, e o fim, aquele em que a de
fechamento começa a aparecer.

Dá para fechar o aplicativo no meio: ao abrir de novo, ele continua de onde parou.

A gravação continua na lista depois que os vídeos saem do computador. Para ler a transcrição, abra a
gravação e clique em **Transcrição**.

## Completar vídeos que já estão no canal

Os vídeos editados à mão, que foram enviados sem título nem thumbnail, são completados por um script.
Ele procura no canal os privados que ainda têm o nome do arquivo no lugar do título, como
`2026-08-02 - Matutino - Ir. Daniel Moura`, e usa a legenda automática do YouTube como transcrição.
Roda na pasta do código, depois de um `npm install`, no computador onde o Prosa já está configurado.

1. Rode `npm run completar`. Na primeira vez, entre no navegador com a conta do canal: ler legendas e
   trocar títulos pedem uma permissão maior que a do aplicativo. O script sugere os títulos com o
   Claude, desenha as thumbnails e abre uma prévia. Nada muda no canal.
2. Confira a prévia. Para mudar algo, edite `completar\videos.json` e rode o mesmo comando de novo:
   - `titulo`: escreva outro, ou deixe vazio para receber sugestões novas. Sem legenda no YouTube não há
     sugestão, e ele precisa ser escrito à mão;
   - `sequencia`: o nome dela, se a mensagem for parte de uma;
   - `pular`: o motivo de o vídeo ficar de fora, como uma data que não bate com o culto. Corrija o que
     for preciso e apague o texto para incluir o vídeo, ou escreva algo para deixar outro de fora.
3. Rode `npm run completar aplicar`. Cada vídeo recebe a thumbnail, o título e a descrição, e continua
   privado. Quem tiver sido publicado ou renomeado depois da prévia não muda.

A cota diária da API do YouTube dá para uns 25 vídeos. Se ela acabar, rode de novo no dia seguinte: o
script continua de onde parou.

O login do script fica no Gerenciador de Credenciais do Windows, em
`youtube-edicao.Editor de Pregações`. Para desfazê-lo, apague só essa linha: remover o acesso pela
conta Google desconecta também o Prosa.

## Levar para outro computador

1. Instale o aplicativo.
2. Copie as duas vinhetas para `Vídeos\Edição`.
3. Cadastre a chave do Claude, importe o mesmo arquivo JSON do Google e conecte o canal. Esses acessos
   ficam no Gerenciador de Credenciais de cada computador.

Irmãos, visitantes, prompts, cortes e transcrições ficam em
`%LOCALAPPDATA%\br.ibisjc.editorpregacoes\banco.sqlite`. Para levá-los também, feche o aplicativo
nos dois computadores e copie esse arquivo para a mesma pasta do outro. Depois, abra o aplicativo e
escolha de novo as pastas e as vinhetas em **Pastas e vinhetas**. Sem os vídeos, esse arquivo é o
único lugar onde as transcrições existem: vale guardar uma cópia dele.

Antes de se chamar Prosa, o aplicativo era o "Editor de Pregações". Essa pasta e os acessos no
Gerenciador de Credenciais continuam com o nome antigo, para a troca não perder nada.

## Desenvolver

Precisa de [Node.js](https://nodejs.org) 22 ou mais novo e do [Rust](https://rustup.rs) com as
ferramentas de C++ do Visual Studio.

```powershell
npm install
npm run dependencias   # baixa o FFmpeg e o modelo de voz (uns 700 MB)
npm run tauri dev
```

| Comando | O que faz |
| --- | --- |
| `npm test` | testes da tela e do script que completa os vídeos |
| `cargo test --lib`, em `src-tauri` | testes do resto, com FFmpeg de verdade |
| `npm run instalador` | gera o instalador em `src-tauri\target\release\bundle\nsis` |

A variável `PROSA_DADOS` aponta para outra pasta de dados, para testar sem mexer nos
verdadeiros.

### Publicar uma versão

O GitHub gera o instalador quando recebe uma tag `v*`. As etapas estão em
[release.yml](.github/workflows/release.yml).

1. Suba a versão em `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` e `package.json`, e envie o
   commit. Os arquivos de lock não precisam ser editados à mão.
2. No GitHub, em **Releases**, crie um release com a tag da mesma versão, como `v0.2.0`, e escreva o
   que mudou.
3. Acompanhe em **Actions**. No fim, o instalador aparece nos arquivos desse release.

A tag precisa ser igual à versão do `tauri.conf.json`: é por ela que o instalador acha o release. Se a
tag chegar sem um release, ele é criado como rascunho, já com o instalador, e só aparece para os
outros quando você publicar.

## Licenças

O código é [MIT](LICENSE). O instalador leva também o FFmpeg (GPL v3), o Whisper (MIT) e a fonte
Oswald (OFL): veja [src-tauri/licencas/terceiros.txt](src-tauri/licencas/terceiros.txt).
