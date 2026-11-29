# EFFECTOR: Guia Rápido

## Álbuns (1.0)
- Você sempre trabalha **dentro de um álbum** (como um catálogo do Lightroom), um por job. O álbum é um arquivo `.album` que **aponta** para as fotos: elas ficam onde estão. Ele guarda as edições, o histórico de desfazer, bandeiras, estrelas, rótulos, cópias virtuais e coleções.
- **Novo Álbum** (⇧⌘N) e **Abrir Álbum** (⌘O) ficam no botão com o nome do álbum, no canto de cima à esquerda, com os **recentes**. Ao abrir o app, o último álbum volta sozinho.
- **Sugestão de organização:** `JOB/00 - BRUTAS`, `JOB/01 - CATALOGO/JOB.album`, `JOB/02 - EDITADAS`. As fotos dentro (ou ao lado) da pasta do álbum são guardadas com **caminho relativo**: copie a pasta do job inteira para um SSD e abra o álbum de lá, sem relinkar nada.
- Ao lado do álbum ficam `NOME Previews` (prévias leves; dá para apagar, elas são refeitas) e `NOME Backups` (uma cópia do álbum por dia de uso, as 6 últimas).
- **Não existe mais "Salvar":** cada mudança vai para o álbum em menos de um segundo.

## Importar
- **⇧⌘I** (ou o botão amarelo **Importar Fotos**, embaixo da barra da esquerda da Galeria) escolhe uma ou mais **pastas**, com as subpastas. **Arquivo › Importar Arquivos…** escolhe arquivos soltos. Arrastar pastas / fotos para a janela e **⌘V** também importam.
- As fotos aparecem na grade **na hora**. As prévias e os dados da câmera (EXIF) chegam em segundo plano:
  - Em RAW, o app usa o **JPEG embutido** pela câmera, que é rápido.
  - Quando a foto é aberta no Laboratório, a prévia passa a ser a revelação do próprio EFFECTOR.
  - Dá para continuar trabalhando enquanto importa. O contador fica na barra da Galeria, e o que está na tela é importado primeiro.
- Arquivos `._*` do Mac, `.DS_Store` e `Thumbs.db` são ignorados. Fotos que já estão no álbum não entram de novo.

## Galeria
- **G** abre a **grade**, **E** a **lupa** (uma foto grande) e **D** o **Laboratório**, como Biblioteca / Revelação no Lightroom Classic. As abas **Galeria | Laboratório** ficam no centro da barra de cima.
- **Grade:**
  - O tamanho das miniaturas muda no controle à direita, com **= / -** ou com **⌘ + rolagem**.
  - Clique seleciona, **⌘-clique** / **⇧-clique** selecionam várias, duplo clique (ou **Enter**) abre a lupa.
  - As setas andam pela grade (**⇧** + setas aumenta a seleção).
  - O botão **ⓘ** mostra o nome e os ajustes da câmera embaixo das fotos.
- **Lupa:**
  - **← / →** passam as fotos (as vizinhas já ficam carregadas).
  - **Clique**, **Z** ou **Espaço** dão zoom de **100%** no ponto clicado, com a imagem em tamanho real (do JPEG embutido no RAW) para conferir o foco. Arraste para mover.
  - **⎋** volta para a grade.
- **Ordenar** (barra da Galeria): data de captura (padrão), nome do arquivo, ordem de importação, estrelas, bandeira, rótulo de cor, câmera, lente, tipo de arquivo ou edição. A seta ao lado inverte a ordem.
- **Marcar** (vale para a foto ou para todas as selecionadas):
  - **P** bandeira, **X** rejeitar, **U** tira.
  - **1–5** estrelas, **0** tira.
  - **6 / 7 / 8 / 9** rótulos vermelho / amarelo / verde / azul. Apertar de novo tira. O roxo fica no menu.
  - **Com o Caps Lock ligado, a próxima foto vem sozinha** depois de cada marcação (avanço automático, como no Lightroom). O aviso "Avanço automático" aparece na barra.
- **Barra de filtros** (**\\** mostra / esconde):
  - Busca por texto (nome, câmera, lente, pasta).
  - **Com bandeira / sem bandeira / rejeitadas**, estrelas com **≤ < = > ≥**, rótulos de cor, só editadas, só cópias virtuais.
  - **Metadados**: quatro colunas, como no filtro da Biblioteca do Lightroom. Os campos são Data (ano › mês › dia), Câmera, Lente, Orientação (horizontal / vertical), Distância focal, ISO, Abertura, Velocidade, Tipo de arquivo e Rótulo. O título de cada coluna troca o campo.
  - Clique num valor para filtrar, **⌘-clique** soma valores. Cada coluna conta as fotos que as colunas da esquerda deixaram passar.
- **O filtro vale também no Laboratório**: a filmstrip e **← / →** só passam pelas fotos filtradas. Exemplo: marque as escolhidas com **P** na Galeria, ligue o filtro de bandeira e vá para o Laboratório com **D**.
- **Painel da esquerda**: o álbum, **Todas as Fotos**, **Pastas** (com a pasta comum no topo) e **Coleções**.
- **Painel da direita**: a foto, os botões de bandeira / estrelas / rótulo, o arquivo (pasta, tamanho, dimensões), a câmera (data, câmera, lente, exposição, distância focal) e os números do álbum.
- **Clique direito numa foto**: abrir no Laboratório, bandeira, estrelas, rótulo, cópia virtual, adicionar à coleção, colar / redefinir ajustes, mostrar no Explorer / Finder e **Remover do Álbum** (os arquivos continuam no disco). **⌫** também remove as selecionadas, perguntando antes.

## Coleções
- **+** ao lado de **Coleções** cria uma **coleção** ou um **conjunto de coleções** (uma pasta de coleções). **⌘N** cria uma coleção já com as fotos selecionadas.
- **Arraste fotos** da grade para uma coleção.
- Clique direito numa coleção: adicionar as selecionadas, renomear, mover para um conjunto, excluir (as fotos ficam no álbum). Arraste uma coleção para cima de um conjunto para guardá-la lá.
- Com uma coleção aberta, o clique direito numa foto tem **Tirar Desta Coleção**.

## Cópias virtuais
- **⌘'** cria uma **cópia virtual** da foto (ou das selecionadas): a mesma foto, com uma edição própria, sem duplicar o arquivo. Ela aparece ao lado da original, com o ícone de duas folhas. Exemplo: uma versão colorida e uma em preto e branco.
- Clique direito › **Renomear Cópia Virtual**.

## Fotos fora do lugar
- Se as fotos mudarem de lugar, elas aparecem com **?**, e a pasta fica vermelha em **Pastas** com o botão **Localizar Pasta…**. Aponte a pasta nova e todas as fotos dela voltam: primeiro pelo mesmo caminho, depois pelo nome em qualquer subpasta.
- Numa foto, **Localizar Foto…** faz o mesmo a partir de um arquivo.

## Laboratório
- A **filmstrip acompanha** a foto ativa: a cada ← / → ela desliza e deixa a foto no centro, como no Lightroom.
- É o editor de sempre (layers, efeitos, presets, máscaras, recorte, canvas, export).
- A foto abre **na hora** com a prévia (já com as edições) enquanto o original carrega em segundo plano. As fotos vizinhas também ficam carregadas, então **← / →** são rápidas.
- **⇧⌘S**, **⇧⌘C / ⇧⌘V** e **⇧⌘R** sincronizam, copiam / colam e redefinem ajustes nas fotos selecionadas. Colar e redefinir também funcionam na Galeria, pelo clique direito.
- **F6** mostra ou esconde a filmstrip, que segue a ordem e os filtros da Galeria.

## Layers
- **Efeitos** (ou **⇧⌘A**) abre o navegador de efeitos na **metade de baixo da sidebar**, no lugar dos presets (que voltam quando você fecha os efeitos), com miniaturas feitas a partir da sua imagem. Ele **fica aberto** depois de adicionar, como o de Presets: adicione quantos quiser e feche no **✕**, no **⎋** ou no botão.
- **Prévia ao vivo:** passe o mouse sobre um efeito ou preset (ou use ↑ ↓ ← →) para vê-lo aplicado na imagem antes de adicionar. **↩** adiciona, **⎋** fecha. Dá para desligar em Configurações.
- **Seleção múltipla:** **⇧-clique** seleciona um intervalo, **⌘-clique** adiciona ou remove um layer, **⌥⌘A** seleciona todos. Com vários selecionados aparecem ações em massa (agrupar, duplicar, ocultar, excluir), e a barra de mesclagem e opacidade muda todos de uma vez. Arrastar qualquer layer selecionado move todos.
- **⌘K** abre a paleta de comandos: digite o nome de qualquer efeito, preset ou comando.
- O botão no topo do navegador alterna entre **grade** e **lista** (a lista é compacta: só miniatura pequena e nome; a descrição aparece ao passar o mouse). Um título discreto no topo mostra se o painel aberto é **Efeitos** ou **Presets**.
- O layer **de cima** é aplicado **por último**, sobre tudo o que está abaixo.
- Arraste para reordenar. Soltar no meio de um grupo coloca o layer **dentro** dele.
- **⌘G** agrupa e **⇧⌘G** desagrupa. **⌘J** duplica (como no Photoshop) e **⌫** exclui. Cada grupo tem a própria opacidade e o próprio modo de mesclagem.
- Olho = mostrar/ocultar (**H**). Lixeira (ao lado do olho) = excluir.
- **Mesclagem e opacidade** ficam no topo da lista de layers, como no Photoshop, e valem para o layer selecionado (ou todos os selecionados). Na opacidade: clique ou arraste para ajustar, role o mouse para ajuste fino e dê duplo clique para 100%.
- **Ícone de máscara** em cada layer, sempre visível ao lado da lixeira e do olho (fica amarelo quando o layer tem máscara): clique para escolher uma máscara da imagem, inverter, criar uma nova ou editar.
- O botão de salvar (no topo dos layers) guarda **a pilha inteira como preset**: ordem, grupos, parâmetros, opacidade e mesclagem.
- Duplo clique no nome renomeia. Clique direito abre mais opções, como "Salvar como Preset".

## Controles
- Arraste o slider; segure **⌥** para ajuste fino.
- **Duplo clique** no slider volta ao valor padrão.
- Clique no número para digitar um valor exato.
- O botão ↺ no topo do inspector redefine todos os parâmetros do layer. O **dado** (ou **⇧R**) sorteia novos valores para explorar.
- **Interruptores nas seções:** cada parte de um efeito (grão, halation, rótulos do blob tracker, borda preta do CRT, ruído, data…) tem um liga/desliga no título da seção.
- **Copiar / colar layers:** ⌥⌘C e ⌥⌘V (funciona entre imagens diferentes).
- **Duplo clique** em qualquer slider (ou no nome dele) volta ao valor padrão.
- **Menus suspensos** (filmes, degradês, paletas, mesclagem, formatos, LUTs, Looks): clique e use **↑ ↓** ou **W / S** para ir passando com prévia ao vivo. **↩** mantém, **⎋** volta ao que estava antes. Com o menu fechado mas selecionado, ↑ ↓ também trocam a opção. A estrela ★ favorita: os favoritos aparecem no topo.
- **Look**: todos os efeitos têm um seletor de Look no topo com pontos de partida prontos (de 3 a 20 por efeito).
- **Paleta**: efeitos com cores escolhíveis (Light Leak, Threshold, Dither, Halftone, LED, Trail…) têm um seletor de **Paleta** que troca todas as cores de uma vez, com combinações prontas para cada efeito.
- **LUT & Presets**: arraste LUTs `.cube` ou **presets do Lightroom** (`.xmp` / `.lrtemplate`) para o campo do efeito, ou direto para a imagem, que cria um layer. Tudo o que você carrega fica salvo na biblioteca e aparece no menu, separado em Presets do Lightroom e LUTs. Com um preset, **Converter em Layers** troca o layer por um grupo editável (Calibração, Básico, Curva de Tons, HSL, Color Grading, Vinheta, Grão…). Perfis, máscaras, correção de lente e nitidez do preset não são aplicados.
- **Reset** e **Exportar** ficam fixos embaixo da sidebar da direita. **Reset** abre um menu para escolher o que redefinir (Efeitos, Máscaras, Recorte, Canvas) e **Aplicar**; ⌘Z desfaz.

## Presets
- Botão **Presets** (ou **⇧P**): abre os presets na **metade de baixo da sidebar**, dividindo o espaço com os layers (arraste a divisória para mudar a proporção; duplo clique volta para a metade). O painel fica aberto depois de aplicar e só fecha no **✕** ou no **⇧P**; o app lembra se estava aberto. As setas navegam nos presets enquanto o mouse está sobre o painel ou a busca está ativa. Clique num preset para adicioná-lo **por cima como grupo**. São 100 presets do app, separados em DM's Specials, Cinema, Filme, Retrato & Luz, Y2K & Digital, Vídeo Retrô, Impressão & Gráfico, Pixel & Código, Filtros de Lente e Rastreio & HUD. Cada um combina de 3 a 8 efeitos (alguns organizados em grupos, como "Grade" e "Lens"), com grão fino e discreto.
- O botão **+** salva a pilha atual como preset.
- Menu ⋯: salvar a pilha atual, importar e exportar (`.effectorpreset`), mostrar ou ocultar os presets do app.

## Janela
- No topo fica o nome do app e a versão. Na **barra fina embaixo da imagem** ficam o nome do arquivo, o tamanho, a proporção, os megapixels, o tipo, o número de layers, se há alterações não salvas e o **controle de zoom** (− % +, ajustar e tela cheia).
- **F** abre a imagem em **tela cheia**, sem painéis. **F** ou **⎋** volta.
- **Y** liga a comparação **Antes / Depois dividida** (como no Lightroom): arraste a divisória para comparar.
- **Tab** esconde as barras laterais; **⇧Tab** esconde todos os painéis.
- **Clique direito fora da imagem** escolhe a cor de fundo da área central: branco, quatro cinzas ou preto (a linha inteira de cada opção é clicável).
- As duas barras laterais são **redimensionáveis**: arraste a divisória. Duplo clique na divisória volta à largura padrão.
- As seções retráteis das barras laterais ficam em **cartões com contorno**, para ver o que pertence a cada seção. O nome do app e a versão ficam fixos embaixo da barra da esquerda.
- **Passe o mouse sobre qualquer botão para ver o nome e o atalho.
- O app **reabre o último álbum** ao ser aberto de novo (dá para desligar em Configurações). Configurações, atalhos, favoritos, presets, paletas, degradês e LUTs são sempre salvos.

## Visualização
- **]** ou o botão na barra alterna **Antes / Depois**.
- **Monitoramento** no topo da sidebar da direita, com duas abas. **Histograma**: RGB, Luminância, R, G, B ou Tudo. **Vectorscope**: as cores da imagem por matiz e saturação, cada ponto na sua cor, com alvos de R, Mg, B, Ci, G e Am e a **linha de tom de pele** (zoom 1× / 2×). Clique no título (ou ⇧⌘H) para recolher.
- **J** mostra o **recorte** na imagem: altas luzes estouradas em vermelho, sombras esmagadas em azul. Os triângulos do histograma também ligam e desligam.
- Pinça ou **⌘ + rolagem** para zoom. Arraste ou role para mover a imagem: isso só funciona quando a imagem é maior que a área de visualização (no eixo em que ela passa da tela). Ajustada à janela, ela não sai do lugar.
- Duplo clique na imagem ajusta à janela.
- **Z** alterna entre ajustar à janela e 100% (como no Lightroom); **⌘0** ajusta e **⌘1** mostra em 100%.

## Ferramentas (fileira de ícones da direita)
- Embaixo do histograma há uma fileira de ícones, como no Lightroom Classic: **Editar** (**E**: os controles do layer selecionado), **Recorte** (**R**), **Canvas & Bordas** (**⇧B**) e **Máscaras** (**⇧W**). Apertar o atalho de novo volta para Editar. Um pontinho amarelo marca as ferramentas que estão mudando a imagem (recorte aplicado, canvas ligado, máscaras criadas).

## Canvas & Bordas (Instagram)
- Ícone **Canvas & Bordas** na fileira de ferramentas (ou **⇧B**): encaixa a imagem numa proporção — 4:5, 1:1, 9:16, 3:4, 1.91:1, 16:9, impressão, A4 ou personalizada — com borda mínima, fundo de **cor**, **degradê** ou a **própria foto desfocada**, posição, cantos arredondados e sombra. O export sai no tamanho do canvas.

## Recorte
- **R** (como no Lightroom) ou o ícone de recorte na fileira de ferramentas. Escolha a proporção (Livre, 1:1, 4:5, 16:9… ou **Personalizada**, digitando por exemplo "2,39x1", "4:5" ou "16/9"; as últimas ficam em Recentes) no painel da direita e clique em **Concluir** (ou **↩**). **⎋** cancela. Trocar de ferramenta também aplica o recorte, como no Lightroom.

## Máscaras
- As máscaras são da **imagem**, não de cada efeito: crie uma vez e use em quantos efeitos quiser. Ícone **Máscaras** (ou **⇧W**) → **Criar Nova Máscara**, ou direto pelos atalhos do Lightroom Classic:
  - **Selecionar Assunto** (**⇧S**) e **Selecionar Fundo** (**⇧G**): a IA encontra o assunto principal da foto no próprio computador (cerca de 2 s na primeira vez em cada foto). Ajustes: **Suavidade da Borda** e **Expandir / Contrair**.
  - **Pincel** (**K**): pinte na imagem. **[ ]** mudam o tamanho, **⇧[ ⇧]** a suavidade; ou segure **⌘** (Mac) / **Alt** (Windows) e arraste com o **botão direito**: para os lados muda o tamanho, para cima/baixo a suavidade. Segure **⌥** (Alt) para apagar, ou ligue **Apagar**. **Fluxo** controla quanto cada pincelada acumula. **⎋** ou **Concluído** para de pintar.
  - **Gradiente Linear** (**M**): arraste na imagem de onde o efeito é total até onde ele some.
  - **Gradiente Radial** (**⇧M**): arraste do centro para fora; segure **⇧** para um círculo. Ajustes: tamanho, arredondamento, suavidade e ângulo.
- Gradientes mostram **alfinete e alças** na imagem: arraste o alfinete (ou a linha pontilhada do meio do linear) para mover. No **anel em volta do alfinete** o cursor vira uma seta de girar: arraste para **rotacionar**. No linear, puxar uma das **linhas sólidas** mexe só aquele lado (a suavidade). No radial, as bolinhas mudam o tamanho e a **elipse pontilhada** muda a suavidade.
- **⇧ em qualquer arraste:** gradiente linear reto (em passos de 45°), radial em círculo perfeito, mover só na horizontal ou na vertical, girar em passos de 15°.
- Cada máscara tem partes: a primeira é a **principal** (borda amarela); as outras aparecem recuadas embaixo dela, ligadas por uma linha; **Adicionar** (verde, **+**) e **Subtrair** (vermelho, **−**) acrescentam outras partes de qualquer tipo. Cada parte mostra a cor e o sinal do modo (verde soma, vermelho tira, azul **∩** fica só com o que as duas têm em comum). A sobreposição vermelha mostra só o resultado final (o que foi subtraído fica vazado). Cada parte tem inverter (**'**, como no Lightroom), olho e remover (**⌫** remove a parte selecionada).
- **Efeitos que Usam Esta Máscara**: marque os efeitos que a máscara limita, ou use o ícone de máscara de cada layer.
- **Mostrar Sobreposição** (**O**) pinta de vermelho a área da máscara selecionada.
- **↩ ou ⎋** voltam para Editar (com o pincel ou um gradiente armado, o primeiro ⎋ só para de desenhar). O mesmo vale para Canvas & Bordas; no Recorte, ↩ aplica e ⎋ cancela.
- Projetos e presets antigos com máscaras de profundidade abrem com máscaras de Assunto ou Fundo no lugar. Presets e layers copiados levam as máscaras junto para outras imagens.

## Exportar
- As edições ficam salvas no álbum sozinhas, a cada mudança.
- **⇧⌘E** abre o **Export**, no estilo do Lightroom:
  - **Local**: pasta específica, mesma pasta do original ou escolher na hora; **subpasta** opcional; o que fazer com **arquivos que já existem** (perguntar, nome novo, sobrescrever ou pular).
  - **Nome dos arquivos**: modelos prontos no menu ou um modelo montado com **blocos** (nome do arquivo, texto livre, sequência, data da exportação, data da foto, dimensões, separadores e texto). Clique num bloco para trocar o formato, mover ou remover. O **Exemplo** mostra o nome final.
  - **Arquivo**: JPG (qualidade e **limitar tamanho do arquivo**) ou PNG (mantém a transparência).
  - **Tamanho**: redimensionar para caber em largura e altura, dimensões, lado maior, lado menor, megapixels ou porcentagem, em pixels, polegadas ou centímetros, com **Não Ampliar**.
  - **Depois de exportar**: não fazer nada ou mostrar no Explorer / Finder.
  - **Presets de Exportação** na lista da esquerda: **+** salva as configurações atuais; clique direito atualiza, renomeia ou apaga. A lista começa vazia.
- **⌥⇧⌘C** copia o resultado para colar em outro app.

## Configurações (⌘, ou a engrenagem na barra)
- Idioma (English / Português / Sistema), tema (Escuro / Claro / Sistema) e atalhos personalizáveis. As configurações do export ficam na própria janela de export.
- **Atualizações**: **Verificar Atualizações** procura uma versão nova no GitHub, baixa e instala (o app fecha, atualiza e abre de novo). O app também verifica **toda vez que abre** e, se houver versão nova, mostra um aviso com as novidades e os botões **Baixar e Instalar**, **Depois** e **Pular Esta Versão** (dá para desligar a verificação automática).

## Todos os atalhos (padrão, personalizáveis)
Baseados no **Lightroom Classic** quando a função existe lá, e no **Photoshop** para layers. No Windows, ⌘ = Ctrl e ⌥ = Alt.

| Ação | Atalho |
|---|---|
| Novo álbum / Abrir álbum | ⇧⌘N / ⌘O |
| Importar fotos | ⇧⌘I |
| Grade / Lupa / Laboratório | G / E / D |
| Rejeitar | X |
| Rótulos vermelho / amarelo / verde / azul | 6 / 7 / 8 / 9 |
| Cópia virtual | ⌘' |
| Nova coleção | ⌘N |
| Barra de filtros | \ |
| Miniaturas maiores / menores | = / - |
| Mostrar no Explorer / Finder | ⌘R |
| Exportar | ⇧⌘E |
| Copiar resultado | ⌥⇧⌘C |
| Colar imagem | ⌘V |
| Desfazer / Refazer | ⌘Z / ⇧⌘Z |
| Paleta de comandos | ⌘K |
| Efeitos | ⇧⌘A |
| Antes / Depois | ] |
| Antes / Depois dividido | Y |
| Ferramentas: Editar / Recortar / Canvas & Bordas / Máscaras | D (no Laboratório) / R / ⇧B / ⇧W |
| Sobreposição da máscara | O |
| Máscara: Pincel / Gradiente Linear / Gradiente Radial | K / M / ⇧M |
| Máscara: Selecionar Assunto / Selecionar Fundo | ⇧S / ⇧G |
| Pincel: tamanho / suavidade | [ ] / ⇧[ ⇧] |
| Inverter / remover a parte da máscara | ' / ⌫ |
| Mostrar recorte | J |
| Mostrar / ocultar histograma | ⇧⌘H |
| Agrupar / Desagrupar | ⌘G / ⇧⌘G |
| Duplicar layer | ⌘J |
| Excluir layers (ou remover fotos do álbum na Galeria / filmstrip) | ⌫ |
| Mostrar / ocultar layer | H |
| Mover layer para cima / baixo | ⌘] / ⌘[ |
| Selecionar tudo / Desmarcar | ⌘A / ⌘D |
| Selecionar todos os layers | ⌥⌘A |
| Copiar / colar / redefinir ajustes | ⇧⌘C / ⇧⌘V / ⇧⌘R |
| Sincronizar ajustes | ⇧⌘S |
| Copiar / colar layers | ⌥⌘C / ⌥⌘V |
| Zoom + / − | ⌘= / ⌘- |
| Ajustar ↔ 100% / 100% | Z / ⌘1 |
| Filmstrip | F6 |
| Esconder barras laterais / todos os painéis | Tab / ⇧Tab |
| Fechar painéis / Presets | L / ⇧P |
| Bandeira / tirar bandeira | P / U |
| Avanço automático | Caps Lock ligado |
| Estrelas | 1 – 5 (0 tira) |
| Tela cheia | F |
| Aleatorizar layer | ⇧R |

## Glow × Bloom × Halation
- **Glow**: difusão suave da imagem inteira acima de um limiar baixo. Dá aquela névoa sonhadora (filtro de difusão).
- **Bloom**: só as **luzes mais fortes** vazam, em vários tamanhos ao mesmo tempo, como a luz estourando numa lente. As sombras e os meios-tons ficam intactos.
- **Halation**: imita a luz rebatendo na base do filme e reexpondo a camada vermelha. O centro das luzes continua branco e a franja vai do **laranja** (perto da luz) ao **vermelho** (mais longe). *Espalhamento* equilibra franja justa × halo largo, *Origem* escolhe entre a camada vermelha (fiel ao filme: luzes azuis não fazem halo) e todas as luzes fortes, e *Bloom* soma um brilho neutro. Desde a 0.7 o Film Emulation não tem mais halation embutido: use uma camada de Halation embaixo dele.

## Novos na 0.7
- **Split Tone**: uma cor nas sombras e outra nas altas luzes (ex.: sombras azuladas, luzes quentes).
- **Vidro Canelado**: a imagem atrás de um vidro com frisos verticais (largura, refração, curvatura, dispersão, "derretido").
- **Painel de LED**: a imagem refeita com LEDs (tamanho, altura do ponto — pontos altos viram barras —, limiar, níveis, brilho).
- **Desgaste de Impressão**: toner desbotado, riscos do cilindro, faixas, linhas mortas do cabeçote, sujeira e sombra nas bordas, sobre qualquer imagem.
- **Fotocópia** e **Cupom Térmico** viraram presets (em *Print & Graphic*), montados com Threshold/Dither + Desgaste de Impressão. Projetos antigos que usam os efeitos continuam abrindo.
- Categoria de presets **DM'S SPECIALS** (17 looks) no topo da lista.

## Filtros de lente
- **Prisma & Caleidoscópio**: três tipos — Prisma (fantasmas com arco-íris), Caleidoscópio (segmentos, espelho, rotação, zoom, torção, anéis, origem) e Cristal (facetas). Veja os Looks: Mandala, Vórtice, Viagem Psicodélica, Cacos de Vidro…
- **Flare Anamórfico**: riscos horizontais nas luzes (azul clássico, âmbar, espectral).
- **Filtro Estrela**: estrelas de 4, 6 ou 8 pontas.
- **Prisma**: reflexos com arco-íris de um lado, nas bordas ou no quadro todo.
- **Halo**: anéis de luz em volta das luzes.
- **Desfoque de Lente & Tilt-Shift**: faixa ou centro nítido com bokeh.

## Distorção
- **Olho de Peixe** (barril ou olho de peixe real até 340°), **Redemoinho**, **Pinçar & Inflar**, **Ondas & Ondulações**, **Mini Planeta & Túnel**, **Líquido & Vidro**, **Espelho & Mosaico** e **Esticar Pixels**. As bordas são preenchidas espelhando, sem buracos pretos.

## Molduras
- **Molduras & Bordas**: **faixas pretas (letterbox)** em proporções de cinema (1.33 a 3.00:1), com **Reenquadrar** e legenda opcional; Polaroid, borda simples e foto arredondada.
- **Papel Rasgado** (estilo das Molduras & Bordas): **Foto Rasgada** (a foto vira um pedaço de papel rasgado sobre um fundo) ou **Moldura de Papel** (um papel rasgado em volta da foto). **Fora do Rasgo**: cor, uma textura de papel da biblioteca ou transparente (exporte em PNG). Ligue cada lado (Topo, Base, Esquerda, Direita) e ajuste o **recuo** de cada um. **Largura do Rasgo**, **Irregularidade**, **Escala do Rasgo**, **Fibras Brancas** e **Sombra** mudam o rasgo, e o dado do **Seed** gera outro rasgo, diferente a cada clique.

## Sobreposição de Imagem
- Coloca uma textura ou uma imagem sua por cima da foto. Começa em **Tela (Screen)**; troque o modo de mesclagem e a opacidade na lista de layers.
- Escolha o **grupo** (Poeira, Grunge, Vidro, Papel, Plástico) e depois a **textura** no segundo menu, com miniaturas. Passar o mouse numa textura mostra ela na foto; ↑ ↓ ou W / S trocam a textura. Na primeira vez que o efeito é usado, a biblioteca é baixada (cerca de 235 MB, uma vez só).
- **Usar Imagem Própria…** ou arrastar uma imagem para o quadro usa uma imagem sua. Ela é reduzida para no máximo 3072 px e fica **salva dentro dos presets e projetos**, então quem abrir o preset exportado vê a mesma imagem.
- O **dado** (Embaralhar) troca por outra textura da mesma categoria, espelhada ou girada.
- **Posicionamento**: Preencher, Caber, Esticar ou Repetir, Escala, Posição X/Y, Rotação e Espelhar. **Distorção**: Perspectiva, Inclinação, Abaular / Comprimir e Onda. **Tom**: Inverter, Ponto Preto, Ponto Branco, Meios-tons, Saturação, Cor do Tom e Desfoque.
- O controle **Só Luzes Pequenas** (Anamórfico e Estrela) evita que áreas claras grandes estourem.

## Desfoque
- **Desfoque** (gaussiano ou "superfície", que preserva bordas), **Desfoque Radial** (zoom/giro com centro nítido, como no Resolve), **Desfoque de Movimento** e **Desfoque de Lente & Tilt-Shift**. Desfoque e Movimento podem atuar em tudo, só nas bordas ou só no centro. Olho de Peixe e Vinheta também têm desfoque de borda.
- **Distorção de Borda**: mantém o centro intacto e distorce só as bordas (curvar, esticar, redemoinho, ondulação, líquido, comprimir).

## Novos na 0.8
- **Mapa de profundidade (IA no próprio computador)**: o app estima o que está perto e longe em cada foto (cerca de 1 s, só quando algum layer precisa). **D** mostra o mapa.
- **Máscara de Profundidade** em qualquer layer: limite o efeito a uma faixa de distância (Fundo, Meio, Assunto ou personalizado), com suavidade e inverter.
- **Onde (Profundidade)**: Glow, Bloom, Halation, Light Leak, Grão, Estrela, Anamórfico, Prisma, Trail, Camcorder e Color Grading podem ficar mais fortes no fundo ou no primeiro plano.
- **Desfoque de Profundidade**: bokeh de verdade (redondo, de lâminas, oval anamórfico, espiral, olho de gato). O **conta-gotas** "Escolher na imagem" define o foco clicando na foto.
- **Emulação de Lentes**: lentes inteiras (Cinema Prime, Anamórfica 2x, Helios 44, Petzval, Zoom anos 70, Black Pro-Mist, câmera de brinquedo…).
- **Neblina e Névoa** (engrossa com a distância) e **Paralaxe e Relevo** (experimental).
- **Camcorder** substitui VHS e Digicam: lente de filmadora, cor de CCD, contornos brancos, NightShot, fita, TV filmada, compressão e **carimbo de data** que vem da data da foto (editável).
- **Color Grading** (substitui o Split Tone): rodas de cor para sombras, meios-tons, altas luzes e global, com Mescla e Equilíbrio.
- **Prisma**: novos tipos Prisma Linear (degraus/ecos) e Meio Prisma (dioptria dividida); o **Cristal** virou um filtro de facetas de verdade.
- **Trail**: trajetos em arco, onda, tremido de mão e espiral, cópias em arco-íris ou degradê e rastro só das luzes.
- **Estrela** e **Anamórfico**: controles para afetar só as luzes mais fortes, densidade e intensidade bem sutil; novo filtro de riscos.
- **Vidro Canelado** refeito com base em vidro real; **Poeira** bem mais fina e densa; **Halo** removido.
- Sliders revisados: números limpos, passo fino perto do zero (o Min Size do Blob Tracker não pula mais), curvas melhores.

## Novos na 0.8.1
- **Color Grading** ganhou o modo **Split Tone** (o antigo efeito Split Tone, que saiu do menu). Projetos antigos são convertidos sozinhos.
- **Fonte** em todo efeito com texto (Blob Tracker, VHS, Camcorder, Digicam, Moldura, ASCII), com 10 fontes novas no estilo web dos anos 2000: VT323, Silkscreen, Press Start 2P, DotGothic16, Share Tech Mono, Space Mono, IBM Plex Mono, Major Mono Display, Courier Prime e Cutive Mono.
- O Blob Tracker exporta exatamente as caixas do preview.

## Novos na 0.8.2
- **Fileira de ferramentas** na direita (Editar, Recorte, Canvas & Bordas, Máscaras) e **máscaras como objetos da imagem**, usadas por vários efeitos.
- **Detalhe** (antigo Nitidez): seção **Presença** com **Textura**, **Claridade** e **Remover Névoa**, além da nitidez.
- **Ajustes Básicos** na ordem do Lightroom: Balanço de Branco (temperatura, matiz), Tom (exposição, contraste, altas luzes, sombras, brancos, pretos) e Cor (vibração, saturação).
- **HSL**: botão **Por Cor / Por Ajuste**; Por Ajuste mostra uma seção de Matiz, uma de Saturação e uma de Luminância com todas as cores.
- **Export** novo, com presets de exportação.
- Aviso de **atualização** ao abrir o app.
- Dithering, halftone e ASCII **sem padrões falsos** quando o zoom está abaixo de 100%.
- Presets com **Moldura** vêm com ela **desligada** (olho fechado): ligue o layer para usar a borda.

## Novos na 0.9.0
- **Máscaras de verdade**: Pincel (**K**), Gradiente Linear (**M**), Gradiente Radial (**⇧M**), Selecionar Assunto (**⇧S**) e Selecionar Fundo (**⇧G**), desenhadas e ajustadas direto na imagem.
- **Detecção de assunto por IA** no lugar do mapa de profundidade: Desfoque de Fundo (antigo Desfoque de Profundidade), Emulação de Lentes e Neblina usam o assunto, e a seção **Onde** dos efeitos virou **Aplicar Em: Em tudo / Fundo / Assunto**. Paralaxe & Relevo saiu.
- **Mesclagem, opacidade e máscara** na lista de layers, como no Photoshop (o botão Solo saiu).
- **Monitoramento** com Histograma e **Vectorscope** (linha de tom de pele).
- **Proporção de recorte personalizada** ("2,39x1", "4:5"…).
- **Filtros de Lente** (categoria nova de presets, no lugar de Sonho & Surreal) com dois efeitos novos: **Filtro de Difusão** (Black Pro-Mist, Pro-Mist, Cinebloom, Glimmerglass, Pearlescent, Hollywood Black Magic, Black Satin, Soft Focus e Fog, em graduações 1/8 a 2) e **Filtro Fantasma** (cópias deslocadas e rastros de obturador lento, de um lado, dos dois, nos cantos ou em volta do centro).

## Novos na 0.9.1
- **Sobreposição de Imagem** (efeito novo em Sobreposições) com 291 texturas do app ou imagens suas, que viajam dentro dos presets.
- **Papel Rasgado** nas **Molduras & Bordas** (antiga Moldura & Letterbox).
- **HSL** em abas: **Matiz**, **Saturação** e **Luminância**, cada uma com as 8 cores num bloco só, sem rolar.
- **Neblina & Névoa** saiu. Projetos e presets que usavam o efeito abrem sem ele, com um aviso.
- **Curvas**: um clique na linha cria um ponto só; clicar fora da linha não cria nada.
- **⌘V / Ctrl+V** volta a colar imagens na filmstrip.
- A prévia ao passar o mouse sobre efeitos e presets não para mais de funcionar.

## Novos na 0.9.2
- **Presets do Lightroom** (`.xmp` / `.lrtemplate`) no efeito **LUT & Presets**, com **Converter em Layers**.
- **Calibração** (efeito novo): primárias vermelha, verde e azul e tom das sombras, como no Lightroom.
- **Reset** (com escolha do que redefinir) e **Exportar** fixos embaixo da sidebar da direita.
- **Efeitos** (antigo Adicionar Efeito) fica aberto depois de adicionar; os painéis Efeitos e Presets não usam mais setas nem W / S.
- **Zoom com lupa**: arraste para a direita / cima para aproximar, esquerda / baixo para afastar; clique aproxima, Alt+clique afasta; **Espaço** + arrastar move a imagem; **Z** alterna Ajustar / 100%.
- **Grupos**: linha-guia ao lado dos layers do grupo, **cor do grupo** e painel com a lista dos layers e ações.
- **Molduras & Bordas** começa em Borda Simples.
- **Sobreposição de Imagem**: menu de texturas com miniaturas, prévia e botão separado para a sua imagem.
- A seção **Onde** saiu dos efeitos: use máscaras. Projetos antigos ganham uma máscara de Assunto / Fundo no lugar.
- **Fibras Brancas** do Papel Rasgado vai até 300%.
- **RAW** com revelação nova, parecida com o JPEG da câmera, sem tons lavados nem altas luzes coloridas.
- **⌘V / Ctrl+V** cola imagens (prints, "Copiar imagem", arquivos copiados) na filmstrip e seleciona a nova.

## Novos na 0.9.3
- **Bandeiras** (P / U) e **estrelas** (1–5, 0 tira) nas fotos, com **barra de filtros** sobre a filmstrip.
- **Máscara de Faixa de Luminância**: escolha a faixa de luz (altas luzes, sombras…) na barra de preto a branco, com **Suavidade**. Medida na foto original.
- **Presets** passou para **⇧P**.
- Cursores de lupa e mão menores; no Mac, os do sistema.

## Novos na 1.0
- **Álbuns** (como os catálogos do Lightroom), **Galeria** (grade com zoom, lupa, ordenar, filtro por metadados, pastas, coleções e conjuntos, cópias virtuais, rótulos de cor, rejeitar, avanço automático com Caps Lock, relinkar fotos) e o editor virou o **Laboratório**.
- Importação de milhares de RAWs com prévias leves em segundo plano. O Laboratório abre na hora e carrega as vizinhas.
- Atalhos do Lightroom Classic: **G / E / D**, **X**, **6–9**, **⌘'**, **⌘N**, **\**, **= / -**, **⇧⌘I**, **⌘R**. **E** deixou de ser a ferramenta Editar (no Laboratório, **D** volta para Editar). **⌘S** e os projetos `.effector` saíram.
