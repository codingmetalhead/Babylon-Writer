![Babylon](source/babylon-banner.png)

<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>Português</b>
</p>

> **Babylon** *(v1.0.0 Alpha)* — Um ambicioso editor de texto para worldbuilding e narrativas complexas. Organize e visualize seu mundo por meio de uma Torre de Babel construída do zero com folhas de papel escritas por você.

O Babylon foi feito para escrever light novels e projetos longos. Mantenha sua história, personagens, worldbuilding, notas e recursos em um só lugar, escreva em uma página ajustável, desenhe os mapas do seu mundo e exporte texto limpo quando terminar.

**Status:** v1.0.0 Alpha. O desenvolvimento está ativo, então formatos, atalhos e recursos podem mudar.

## Recursos

### Escrita

* **Editor por páginas:** escreva em uma página real com tamanho e margens ajustáveis, fonte, tamanho, espaçamento entre linhas, espaçamento entre letras, recuo, alinhamento, letras capitulares grandes, e cabeçalho/rodapé com marcadores para número de página, total de páginas e título. As estatísticas ao vivo mostram páginas, palavras e caracteres.
* **Marcas de formatação no texto:** digite `**negrito**`, `//itálico//`, `__sublinhado__` e `~~tachado~~` diretamente, adicione quebras de página com `===`, e alinhe parágrafos com `:i:` (esquerda), `:c:` (centro), `:d:` (direita) ou `:j:` (justificado).
* **Imagens em destaque:** coloque uma imagem dos seus recursos como imagem em destaque ou como página inteira.
* **Localizar e substituir** (`Ctrl + H`), desfazer/refazer, e atalhos para travessões, aspas, quebras de página e separadores de cena.
* **Zoom ancorado no cursor ou na seleção:** ao dar zoom, a visualização se mantém no cursor de texto ou na seleção, em vez de pular para o início da página. Cada painel mantém seu próprio zoom.
* **Painéis divididos:** trabalhe com um, dois (lado a lado ou empilhados), três ou quatro painéis. Arraste abas entre os painéis.
* **Modo foco:** oculte distrações com `F11`.
* **Navegação por páginas:** `Ctrl + ↑/↓` salta entre páginas e mantém a câmera fixa na folha em que você está.
* **Limpeza de linhas vazias:** as linhas vazias entre parágrafos são recolhidas ao abrir um documento, para o texto ficar compacto. Fica ativado por padrão e pode ser desativado em **Preferências**. Se você pressionar Enter para abrir um parágrafo novo, ele é respeitado enquanto você escreve e só se fecha quando você sai e ele continua vazio.

### Organização do projeto

* **Árvore do projeto (bancada):** História (prólogo, capítulos, epílogo), Personagens, Mundo, Rascunhos, Esquema, Notas e Recursos, além de uma lixeira. Cada item aberto tem sua própria aba.
* **Modelos de projeto:** Projeto em branco, Light novel (primeiro capítulo, ficha do protagonista e entrada de mundo prontos) ou Bíblia do mundo (fichas de personagens e entradas de mundo).
* **Notas adesivas:** anexe notas a um ponto do seu texto.
* **Recursos:** guarde imagens e arquivos de referência dentro do projeto.
* **Visão de quadro:** veja o projeto inteiro como papéis fixados em um quadro e conectados por fios. Alterne a disposição entre Camadas, Grade e Por tipo, use a rolagem para dar zoom e clique em um papel para ir até ele.
* **Pré-visualização de publicação:** uma visualização parecida com um livro, com capa, folha de rosto, sumário, capítulos e contracapa. O título, autor, frase de capa, sinopse, editora e ano ficam salvos dentro do projeto.
* **Projetos `.novel`:** um único arquivo guarda seus capítulos, personagens, worldbuilding, mapas, abas abertas e configurações de página. O Babylon lembra seus últimos 8 projetos e pergunta antes de fechar com alterações não salvas.
* **Exportar:** `Arquivo → Exportar` (`Ctrl + M`) gera texto limpo, sem marcas de formatação, etiquetas de alinhamento ou quebras de página.

### Assistente de escrita com IA

* **Propostas de reescrita:** selecione uma passagem, um capítulo ou a novela inteira e descreva o que você quer. O assistente responde com propostas que você pode comparar lado a lado com o original.
* **Seleções grandes:** seleções longas são divididas por parágrafos, então cada parte recebe sua própria proposta. Frases repetidas e propostas duplicadas são filtradas.
* **Você tem o controle:** o documento só muda quando você clica em **Aplicar**. **Descartar** rejeita a proposta.
* **Resumos automáticos:** ao abrir um projeto, o Babylon resume todos os documentos em ordem, do primeiro ao último. Os resumos ficam em uma seção oculta dentro do arquivo `.novel` que só o assistente lê, então não precisam ser gerados de novo toda vez que você abre o projeto.
* **Privado e local:** tudo roda no seu computador por meio do [Ollama](https://ollama.com). O assistente pode ser desativado em **Preferências**, e o resto do Babylon funciona sem ele.
* **Agentes externos (MCP):** o Babylon pode expor um servidor MCP local (desativado por padrão e protegido por um token) para que ferramentas como Cursor, Cline ou Claude Code leiam o projeto aberto. Com a escrita habilitada, o agente só pode *propor* mudanças: elas aparecem em uma janela flutuante de mudanças e só são aplicadas quando você clica em **Aplicar**. Ele nunca acessa arquivos do seu PC.

### Cartografia

* **Mapas no estilo vinheta antiga:** costas fractais, contornos a tinta, ondas no mar, vinheta de pergaminho, moldura antiga, rosa dos ventos, linhas de rumo e uma grade náutica opcional.
* **Pincel de terreno:** adicione ou remova terra e modele a costa; ajuste a rugosidade da costa, os ilhéus, as ondas do mar e a intensidade da vinheta.
* **Carimbos com contorno a tinta:** montanhas, cordilheiras, colinas, árvores, florestas, castelos, torres, vilas, navios, coroas, estandartes e caveiras, colocados um a um ou espalhados com um pincel.
* **Rótulos:** estilos para regiões, lugares e mares, com molduras (cartela, faixa e rolo).
* **Rolo do título:** o título do mapa aparece em um elegante rolo de papel acima da folha, então nunca cobre o mapa. Você pode adicionar um subtítulo opcional.
* **Tamanhos de folha:** Vertical, Horizontal, Horizontal grande e Vertical grande. Mudar o tamanho não estica nem encolhe seu mapa.
* **Bancada de mapas:** um painel esquerdo lista todos os mapas do projeto, com renomear, duplicar e excluir. **Novo mapa** oferece modelos (Vazio, Ilha, Continente e Arquipélago) com pré-visualização e um botão de nova semente.
* **Duas visões:** **Normal** para editar e **Vista múltipla**, que mostra cada mapa em um elegante cartão de papel com seu título.
* **Mapas em Mundo:** os mapas aparecem na árvore do projeto, em **Mundo**. Ao clicar em um, abre-se uma pré-visualização somente leitura na aba principal sem sair do editor, e **Editar na Cartografia** leva você ao editor do mapa.

### Personalização

* **Idiomas:** inglês, espanhol e português, alteráveis a qualquer momento em **Preferências**.
* **Temas:** Babylon, Escuro, Meia-noite e Claro, ou defina suas próprias cores.
* **Fontes:** copie arquivos `.ttf` ou `.otf` para a pasta `fonts/` ao lado do Babylon para usá-los no seu manuscrito.
* **Painéis:** mostre, oculte ou faça flutuar os painéis esquerdo e direito.
* **Atualizações:** o Babylon avisa quando uma nova versão está disponível. Você pode desativar isso em Preferências.

## Capturas de tela

<p align="center">
  <img src="docs/screenshots/editor-workspace.png" alt="Editor de escrita com a árvore do projeto e o painel de formato" width="100%"><br>
  <i>Editor de escrita com a árvore do projeto à esquerda e o painel de formato à direita.</i>
</p>

<p align="center">
  <img src="docs/screenshots/split-panes.png" alt="Dois painéis do editor lado a lado" width="100%"><br>
  <i>Painéis divididos: dois documentos lado a lado.</i>
</p>

<p align="center">
  <img src="docs/screenshots/themes-dark.png" alt="Tema escuro" width="100%"><br>
  <i>Tema escuro.</i>
</p>

<p align="center">
  <img src="docs/screenshots/board-view.png" alt="Visão de quadro com papéis conectados por fios" width="100%"><br>
  <i>Visão de quadro: seu projeto como papéis conectados por fios.</i>
</p>

<p align="center">
  <img src="docs/screenshots/publication-preview.png" alt="Pré-visualização de publicação mostrando a capa de um livro" width="100%"><br>
  <i>Pré-visualização de publicação com capa, sumário e capítulos.</i>
</p>

<p align="center">
  <img src="docs/screenshots/ai-assistant.png" alt="Assistente de escrita com IA mostrando uma proposta comparada com o texto original" width="100%"><br>
  <i>Assistente de escrita com IA: uma proposta comparada com o original, aplicada somente quando você clica em Aplicar.</i>
</p>

<p align="center">
  <img src="docs/screenshots/cartography-editor.png" alt="Editor de cartografia com um mapa no estilo vinheta antiga" width="100%"><br>
  <i>Editor de cartografia: mapa no estilo vinheta antiga com o rolo do título acima da folha.</i>
</p>

<p align="center">
  <img src="docs/screenshots/map-workbench-multiple-view.png" alt="Bancada de mapas na vista múltipla" width="100%"><br>
  <i>Bancada de mapas, vista múltipla.</i>
</p>

<p align="center">
  <img src="docs/screenshots/new-map-templates.png" alt="Diálogo de novo mapa com modelos" width="100%"><br>
  <i>Novo mapa com modelos e tamanhos de folha.</i>
</p>

<p align="center">
  <img src="docs/screenshots/world-map-preview.png" alt="Pré-visualização somente leitura de um mapa na aba principal" width="100%"><br>
  <i>Pré-visualização somente leitura de um mapa a partir da categoria Mundo.</i>
</p>

## Requisitos da IA

O assistente de IA e os resumos automáticos rodam localmente com o [Ollama](https://ollama.com). Inicie o Ollama e instale os modelos:

```bash
ollama pull qwen2.5:7b   # chat e propostas de escrita
ollama pull qwen3:8b     # resumos
```

Sem o Ollama, o resto do Babylon funciona normalmente. A qualidade das propostas em seleções grandes depende do tamanho do modelo que você usa.

## Instalação

Execute o instalador, ou descompacte a versão portátil e abra o Babylon. Não são necessários direitos de administrador.

Na tela inicial, abra um projeto recente ou crie um novo. Escolha um modelo (Projeto em branco, Light novel ou Bíblia do mundo) e dê um nome ao seu projeto. O Babylon inicia em inglês; altere quando quiser em **Preferências**.

## Compilar a partir do código-fonte

Instale o conjunto de ferramentas do **Rust** e execute:

```bash
cargo run --release
```

Para compilar sem o assistente de IA: `cargo build --release --no-default-features` (ver `REMOVE_AI.md`).

Para criar o `.zip` portátil e o instalador no Windows (requer o Inno Setup):

```powershell
.\build-release.ps1
```

## Licença

[MIT](LICENSE.md). Criado por Metal.
