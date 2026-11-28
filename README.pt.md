# Babylon

<p align="center">
  <img src="source/babylon-banner.png" alt="Banner do Babylon" width="100%">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>Português</b>
</p>

> **Babylon** *(Pré-Alpha)* — Um editor de texto ambicioso para fazer *worldbuilding* e criar histórias complexas. Organize e visualize seu mundo por meio de uma Torre de Babel construída desde os alicerces com folhas de papel que você mesmo escreve.

O Babylon foi feito para escrever light novels e projetos de longo fôlego. Reúna em um só lugar sua história, seus personagens, seu *worldbuilding* e seus recursos, escreva em uma página ajustável e exporte texto limpo quando terminar.

## Primeiros passos

### 1. Instale

Execute o instalador, ou descompacte a versão portátil e abra o Babylon. Não são necessárias permissões de administrador.

1. **Escolha o idioma do instalador:** inglês, espanhol ou português.
2. **Leia o acordo de licença.** O botão Next fica desabilitado até você aceitar.
3. **Selecione "I accept the agreement"** e clique em **Next** para continuar.

<p align="center">
  <img src="source/examples/installation/en/installation_1.png" alt="Seleção do idioma do instalador" width="32%">
  <img src="source/examples/installation/en/installation_2.png" alt="Acordo de licença, não aceito" width="32%">
  <img src="source/examples/installation/en/installation_3.png" alt="Acordo de licença, aceito" width="32%">
</p>

### 2. Escolha um projeto

Na tela inicial, abra um projeto recente ou crie um novo.

<p align="center">
  <img src="source/examples/usage/pt/example_1.png" alt="Tela inicial Project Studio" width="80%">
</p>

### 3. Escolha um modelo

Projeto em branco, Light novel (primeiro capítulo, ficha do protagonista e entrada de mundo prontos) ou Bíblia do mundo (fichas de personagens e entradas de mundo). Depois dê um nome ao seu projeto.

<p align="center">
  <img src="source/examples/usage/pt/example_2.png" alt="Seleção de modelo" width="80%">
</p>

### 4. Escolha seu idioma e escreva

O Babylon inicia em inglês. Mude quando quiser em **Preferências**. Depois escolha uma seção à esquerda, crie itens com `+` e comece a digitar. Salve com `Ctrl + S`.

## Como usar o Babylon

### Organize seu projeto

Seu projeto tem quatro seções: **Story**, **Characters**, **Worldbuilding** e **Resources**. Clique em `+` ao lado de uma seção para adicionar um item. Cada item aberto aparece como uma aba, assim você pode alternar entre um capítulo, uma ficha de personagem e uma nota do mundo sem perder o lugar.

### Escreva e formate

Escreva diretamente na página. Use o painel de formato à direita para ajustar tamanho da página e margens, fonte, tamanho, espaçamento entre linhas, espaçamento entre letras, recuo, alinhamento, cabeçalho e rodapé, e para ver suas estatísticas (páginas, palavras, caracteres).

<p align="center">
  <img src="source/examples/usage/pt/example_3.png" alt="Editor com página e painel de formato" width="100%">
</p>

Abra ou oculte os painéis laterais com os dois botões no canto superior direito da barra de menu:

* **Clique esquerdo** para mostrar ou ocultar um painel.
* **Clique direito** para torná-lo flutuante ou acoplá-lo de volta. Um pequeno ponto indica um painel flutuante.

Use o menu **Inserir** ou os atalhos abaixo para adicionar aspas, travessões, quebras de página e separadores de cena.

### Marcas de formatação

Digite-as diretamente no texto:

| O que você quer | Como digitar |
| ----- | ----- |
| Negrito | `**negrito**` |
| Itálico | `//itálico//` |
| Sublinhado | `__sublinhado__` |
| Tachado | `~~tachado~~` |
| Quebra de página | `===` em uma linha própria |
| Alinhamento de parágrafo | Comece o parágrafo com `:i:` (esquerda), `:c:` (centro), `:d:` (direita) ou `:j:` (justificado) |

### Cabeçalho e rodapé

No painel de formato você pode adicionar cabeçalho, subtítulo e rodapé. Estes curingas são substituídos automaticamente: `{pagina}` (número da página), `{total}` (total de páginas) e `{titulo}` (título).

### Trabalhe com várias abas ao mesmo tempo

Mude a opção **Distribuição** na barra inferior para dividir o editor em dois painéis (lado a lado ou empilhados). Arraste abas entre os painéis, ou use o menu ⋮ de um painel para escolher qual aba ele mostra. Cada painel mantém seu próprio zoom; o zoom afeta o painel que está sob o cursor.

<p align="center">
  <img src="source/examples/usage/pt/example_4.png" alt="Dois painéis lado a lado" width="100%">
</p>

### Alterne entre as visualizações

Use a barra vertical à esquerda:

* **Workspace:** Escreva na página.
* **Board:** Veja seu projeto como um quadro de papéis ligados por fios. Use a roda do mouse para aproximar e afastar, e clique em um papel para ir até ele.

<p align="center">
  <img src="source/examples/usage/pt/example_5.png" alt="Visão geral do modo Board" width="100%">
</p>

Ao selecionar um papel, aparece um cartão na parte inferior com seu título e sua seção. Clique em **Open in editor** para editá-lo, ou em **Overview** (ou pressione `Esc`) para voltar ao quadro completo.

<p align="center">
  <img src="source/examples/usage/pt/example_6.png" alt="Modo Board com zoom em um papel" width="100%">
</p>

### Exporte

Escolha **Arquivo → Exportar** (`Ctrl + M`) para obter texto limpo, sem marcas de formatação, etiquetas de alinhamento nem quebras de página, pronto para publicar ou colar em outro lugar.

### Personalize

* **Temas:** Em **Preferências**, escolha Escuro, Meia-noite ou Claro, ou defina suas próprias cores.
* **Fontes:** Copie arquivos `.ttf` ou `.otf` para a pasta `fonts/` ao lado do Babylon para usá-los no seu manuscrito.
* **Atualizações:** O Babylon avisa quando há uma nova versão. Você pode desativar isso em Preferências.
* **Modo de concentração:** Pressione `F11` para ocultar distrações e `Esc` para voltar.

### Seus arquivos

* Os projetos são salvos como arquivos `.novel`, que mantêm juntos seus capítulos, personagens, *worldbuilding*, abas abertas e configurações de página.
* Projetos de texto antigos ainda abrem, e suas configurações salvas são recuperadas automaticamente.
* O Babylon lembra dos seus últimos 8 projetos e remove os que não existem mais.
* Se você tentar fechar com alterações não salvas, o Babylon pergunta antes.

## Atalhos de teclado

### Arquivos e exportação

| Atalho | Ação |
| ----- | ----- |
| `Ctrl + N` / `Ctrl + O` / `Ctrl + S` | Novo / Abrir / Salvar |
| `Ctrl + Shift + S` | Salvar como |
| `Ctrl + M` | Exportar texto limpo |

### Formatação, pontuação e estrutura

| Atalho | Ação |
| ----- | ----- |
| `Ctrl + L` / `Ctrl + E` / `Ctrl + R` / `Ctrl + J` | Alinhar à esquerda / centro / direita / justificado |
| `Tab` | Recuo manual |
| `Ctrl + G` | Inserir travessão (`—`) |
| `Ctrl + 1` .. `Ctrl + 4` | Inserir `「」`, `『』`, `«»`, `…` |
| `Ctrl + Enter` | Inserir quebra de página (`===`) |
| `Ctrl + Shift + Enter` | Inserir separador de cena |

### Visualização e foco

| Atalho | Ação |
| ----- | ----- |
| `Ctrl + +/-` ou `Ctrl + roda` | Ajustar o zoom da página |
| `F11` / `Esc` | Entrar / sair do modo de concentração |

## Compilar a partir do código-fonte

Instale o *toolchain* do **Rust** e execute:

```bash
cargo run --release
```

Para criar o `.zip` portátil e o instalador no Windows (requer Inno Setup):

```powershell
.\build-release.ps1
```

## Status do projeto

* **Fase:** Pré-Alpha. O desenvolvimento está ativo, então formatos, atalhos e recursos podem mudar.
* **Criador:** Metal
* **Licença:** MIT