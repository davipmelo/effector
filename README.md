# EFFECTOR

Organizador e editor de fotos em camadas, para **Windows** e **macOS**. Você importa o job inteiro para um **álbum**, escolhe as fotos na **Galeria** e revela no **Laboratório**, empilhando efeitos analógicos, digitais, de lente e de impressão. A interface segue o Lightroom Classic e os atalhos também, e o app foi feito para continuar rápido com milhares de RAWs.

**Baixar:** [última versão em Releases](https://github.com/davipmelo/effector/releases/latest) (instalador para Windows, `.dmg` para Mac). O app avisa sozinho quando sai uma versão nova.

## Funções

### Álbuns e Galeria
- **Álbuns** como os catálogos do Lightroom: um arquivo `.album` (SQLite) por job que aponta para as fotos, que ficam onde estão. Ele guarda edições, histórico de desfazer, bandeiras, estrelas, rótulos, cópias virtuais e coleções, e **salva sozinho** a cada mudança.
- Caminhos **relativos** ao álbum: a pasta do job inteira (brutas + álbum + editadas) pode ir para outro disco sem relinkar. Backup diário do álbum (6 últimos) e prévias numa pasta ao lado.
- **Importação** de pastas (com subpastas) ou arquivos: as fotos aparecem na hora e as **prévias leves** (JPEG embutido no RAW, lido em paralelo) e o EXIF chegam em segundo plano, primeiro o que está na tela.
- **Galeria**: grade com **zoom das miniaturas** (virtualizada para milhares de fotos), **lupa** com zoom de 100% em tamanho real para conferir foco, ordenar por data de captura, nome, importação, estrelas, bandeira, cor, câmera, lente, tipo ou edição.
- **Bandeira** (P), **rejeitar** (X), **estrelas** (0–5), **rótulos de cor** (6–9) e **avanço automático** com o Caps Lock ligado.
- **Filtro da Biblioteca**: texto, atributos (bandeira, estrelas ≤ < = > ≥, cor, editadas, cópias virtuais) e **colunas de metadados** (data em ano › mês › dia, câmera, lente, orientação, distância focal, ISO, abertura, velocidade, tipo, rótulo) em cascata. O filtro vale também para a filmstrip do Laboratório.
- **Pastas** (árvore com a pasta comum no topo), **coleções** e **conjuntos de coleções** (arrastar fotos para uma coleção), **cópias virtuais** (⌘') e painel de **informações** (arquivo, câmera, lente, exposição).
- **Relinkar**: fotos fora do lugar aparecem com **?** e **Localizar Pasta… / Localizar Foto…** reencontram a pasta inteira.

### Laboratório
- O editor: abre a foto **na hora** com a prévia enquanto o original é revelado em segundo plano e já carrega as fotos vizinhas.

### Edição em camadas
- Pilha de **layers** com grupos (com **cor** e linha-guia), opacidade e 18 modos de mesclagem no topo da lista (como no Photoshop), máscara em cada layer, mostrar / ocultar, duplicar, reordenar arrastando e seleção múltipla.
- **Looks** prontos em todo efeito, **paletas** de cores combinadas, degradês e paletas salvos, **LUTs** `.cube` e **presets do Lightroom** (`.xmp` / `.lrtemplate`), que podem virar layers editáveis.
- Prévia ao vivo ao passar o mouse sobre efeitos e presets; **paleta de comandos** (⌘K / Ctrl+K); desfazer ilimitado por imagem.

### Efeitos (49)
- **Ajuste & Cor:** Ajustes Básicos, Curvas, HSL (abas Matiz / Saturação / Luminância), Matiz / Saturação, Preto & Branco, Color Grading (rodas de cor e Split Tone), Mapa de Degradê, LUT & Presets (LUTs `.cube` e presets do Lightroom), Calibração (primárias R/G/B e tom das sombras, como no Lightroom), Detalhe (textura, claridade, remover névoa e nitidez), Inverter, Posterizar, Threshold.
- **Impressão & Pixel:** Dither, Halftone, ASCII, Desgaste de Impressão.
- **Filme & Luz:** Emulação de Filme, Grão, Glow, Bloom, Halation, Vazamento de Luz.
- **Filtros de Lente:** Emulação de Lentes, Filtro de Difusão (Black Pro-Mist, Pro-Mist, Cinebloom, Glimmerglass, Pearlescent, Hollywood Black Magic, Black Satin, Soft Focus, Fog), Filtro Fantasma, Flare Anamórfico, Filtro Estrela, Prisma & Caleidoscópio, Aberração Cromática, Vinheta.
- **Desfoque:** Desfoque, Desfoque de Fundo (bokeh atrás do assunto), Desfoque de Lente & Tilt-Shift, Desfoque de Movimento, Desfoque Radial.
- **Distorção:** Olho de Peixe, Distorção de Borda, Vidro Canelado, Espelho & Repetição, Pixel Stretch.
- **Glitch & Retrô:** Camcorder (VHS, Digicam, NightShot, carimbo de data), Tela CRT, Display de LED, Trail & Rastro.
- **Sobreposições:** Blob Tracker, Poeira & Arranhões, **Sobreposição de Imagem** (291 texturas do app em Poeira, Grunge, Vidro, Papel e Plástico, num menu com miniaturas, ou uma imagem sua, com encaixe, posição, rotação, distorção e tom; a imagem vai junto nos presets e álbuns), **Molduras & Bordas** (letterbox, Polaroid, borda, cópia arredondada e **papel rasgado** com rasgo gerado por seed, lados e recuos independentes).

### Presets
- **100 presets** do app em 10 categorias (DM's Specials, Cinema, Filme, Retrato & Luz, Y2K & Digital, Vídeo Retrô, Impressão & Gráfico, Pixel & Código, Filtros de Lente, Rastreio & HUD), em grade ou lista compacta. Presets com moldura vêm com ela desligada.
- Presets próprios: salvar a pilha, renomear, importar e exportar (`.effectorpreset`).

### Ferramentas (fileira de ícones da direita)
- **Editar:** os controles do layer selecionado.
- **Recorte** com proporções prontas ou personalizadas ("2,39x1").
- **Canvas & Bordas:** encaixa a foto em outra proporção (Instagram, impressão…) com borda de cor, degradê ou foto desfocada, cantos arredondados e sombra.
- **Máscaras** (atalhos do Lightroom Classic): **Pincel** (K), **Gradiente Linear** (M), **Gradiente Radial** (⇧M), **Selecionar Assunto** (⇧S), **Selecionar Fundo** (⇧G) e **Faixa de Luminância** (as altas luzes, as sombras ou uma faixa de luz da foto original), desenhadas e ajustadas na imagem, com partes que somam, subtraem ou se cruzam e sobreposição vermelha (O). Uma máscara pode limitar vários efeitos.

### Assunto por IA
- O app encontra o assunto principal da foto no próprio computador (IS-Net): máscaras de **Assunto** e **Fundo** (para limitar qualquer efeito), bokeh atrás do assunto.

### Visualização
- **Zoom com lupa** no estilo do Photoshop (arrastar para aproximar / afastar, clique, Alt+clique), **Espaço** + arrastar para mover, **Z** alterna Ajustar / 100%.
- **Monitoramento**: histograma com avisos de recorte (**J**) e **vectorscope** com linha de tom de pele, antes / depois (**]**) e dividido (**Y**), tela cheia, zoom, fundo da área central escolhido com o botão direito.

### Várias fotos
- **Filmstrip** com as fotos do álbum (na ordem e com os filtros da Galeria), cada uma com os próprios layers; **sincronizar**, copiar e colar ajustes entre fotos, também a partir da Galeria.
- Formatos: JPG, PNG, HEIC, TIFF, RAW (CR3, ARW, NEF, DNG…), com revelação própria parecida com o JPEG da câmera (igual no Windows e no Mac). **Ctrl+V / ⌘V** importa arquivos copiados ou cola uma imagem no álbum.

### Exportar
- **JPG** (qualidade e limite de tamanho do arquivo) ou **PNG** (com transparência).
- Pasta específica, mesma pasta do original ou escolhida na hora, subpasta, o que fazer com arquivos que já existem.
- Exporta muitas fotos em sequência, lendo e revelando a próxima enquanto a atual é renderizada.
- **Nome dos arquivos** montado com blocos (nome, texto, sequência, datas, dimensões), com modelos prontos.
- **Redimensionar** por largura e altura, lado maior, lado menor, megapixels ou porcentagem, em pixels, polegadas ou centímetros.
- Botões **Reset** (escolha o que redefinir: efeitos, máscaras, recorte, canvas) e **Exportar** fixos embaixo da sidebar da direita.
- Mostrar no Explorer / Finder ao terminar; **presets de exportação**.
- Copiar o resultado para a área de transferência.

### App
- Reabre o último álbum ao abrir. As imagens abertas na 0.9 viram o álbum "Sessão Anterior" na primeira abertura da 1.0.
- Português e inglês, tema escuro e claro, todos os atalhos personalizáveis.
- Atualizações dentro do app (verifica a cada abertura e instala sozinho).

## Desenvolvimento

Rust + wgpu + egui. `cargo run --release` compila e abre o app. Notas técnicas em [`docs/DESENVOLVIMENTO.md`](docs/DESENVOLVIMENTO.md), guia de uso em [`docs/GUIA.md`](docs/GUIA.md) e notas de cada versão em [`docs/releases`](docs/releases).
