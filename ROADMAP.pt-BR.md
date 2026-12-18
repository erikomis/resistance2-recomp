# Roadmap

🌐 [English](ROADMAP.md) · **Português (BR)**

Estado do port nativo do Resistance 2 (`BCUS98120`) para macOS/arm64 e o que
vem a seguir. Mesma organização do roadmap do Resistance: Fall of Man.
`[x]` = feito e verificado; `[ ]` = a fazer; "(em andamento)" = sendo feito.

## Resumo (17/12/2026)

- **A campanha é jogável:** boot → menus → as fases, com controle ou teclado
  e mouse; as dez fases carregam e rodam (conferido com um save 100%). A
  primeira fase fica cravada em 30 fps com o Mac livre; as fases mais
  pesadas (Twin Falls, Chicago) e as lutas grandes ainda caem.
- **O online funciona** pelo PS Rewired com a atualização 01.60, pelo
  launcher (login, lobby e uma partida, 12/11/2026).
- **Opcionais:** 60 fps na campanha, campo de visão maior, geração de
  quadros MetalFX, supersampling, gatilhos, barra de luz e giroscópio do
  DualSense.
- **Android (experimental, em andamento):** a mesma tradução compila para
  Android arm64 com renderização Vulkan e controles na tela (`android/`).
  Num tablet com Adreno 825 chega à gameplay a uns 28 fps.

## Feito

- [x] O toolkit: o ps3recomp v0.17.0 do upstream mais o patch de toolkit do
  Resistance: Fall of Man, num patch só com as mudanças do Resistance 2
  (`patches/ps3recomp-a6d76c8-resistance2.patch`).
- [x] EBOOT descriptografado, analisado e traduzido (umas 41.500 funções, 24
  unidades de tradução); compila e linka no macOS/arm64 com Metal.
- [x] Os ELFs de SPU embutidos traduzidos pelo build; o carregador do raw SPU
  (`igInitRawSpu`) recortado do EBOOT e traduzido junto.
- [x] O módulo de política SPU Wws_Job (bytes crus em `0x00CF9680` do EBOOT)
  traduzido e registrado pela assinatura; o layout canônico do r4 do SPURS
  (o travamento "WaitTillReady").
- [x] Controle no aviso de auto-save: o hook do port 0 do front end
  (`tools/apply_r2_frontend_patch.py`, `RES_FRONTEND_PORT0`).
- [x] `cellHttpClientPollConnections` responde "indisponível" em vez de um
  sucesso falso, e a thread HTTP do jogo espera em vez de girar à toa.
- [x] Os três programas de raw SPU traduzidos (`tools/prepare_r2_rawspu.py`):
  o decodificador Bink (vídeos a 30 fps) e os dois programas das fases.
- [x] Travamento do "New Game": `ESRCH` para uma thread que já acabou.
- [x] Despertar perdido na LFQueue no `WAIT_SIGNAL` (travamento intermitente
  ao carregar a fase).
- [x] IDs de workload do SPURS por instância (duas instâncias; o 17º
  workload, "triangulate", ficava sem ID).
- [x] Os 29 módulos de job WWS traduzidos (`tools/regen_r2_jobmods.sh`).
- [x] Overlays velhos de módulos de job aposentados quando o cabeçalho no LS
  é sobrescrito (geometria corrompida no jogo).
- [x] Notificações reais de `sys_lwcond` por padrão (a pausa depois do vídeo
  de ~5 s para ~1 s).
- [x] Entrada na primeira fase (`iceland`): cinemática, HUD, o jogador anda
  (teste roteirizado de 420 segundos).
- [x] A corrida no FIFO do RSX: o relógio de quadros / do RSX a 50 µs (era
  1 ms) e o `put` relido no meio da leitura ("FIFO JUMP to unmapped IO", o
  "GPU sit and spin timeout" de 5 segundos, geometria corrompida); nenhum
  salto inválido em 440 s.
- [x] A metade esquerda dividida / duplicada: amostragem de recorte do alvo
  AA 2560×704; a borda clara jogando sumiu.
- [x] O motor de cópia de memória NV0039 no subcanal 1.
- [x] PUTs do SPU escrevem os primeiros 128 bytes por último (upstream #632,
  portado).
- [x] A primeira fase jogada inteira à mão, com combate e diálogos, até a
  segunda fase (`bay area`); sessões de 70 minutos sem travar.
- [x] Superfícies neon e geometria sumindo minutos dentro da fase: a tabela
  de 4096 pipelines enchia e os desenhos de pipelines novos eram
  descartados; agora 65536.
- [x] Gameplay normal de ~15 para 28–30 fps: mapas de sombra e reduções de
  profundidade na GPU, leitura de vértices por atributo (upstream #458), um
  cache de vértices que guarda e confere por amostragem, decodificação
  swizzled mais rápida (upstream #578).
- [x] Engasgos de shader: traduções em cache entre sessões e builds, quatro
  compilações em segundo plano, as em cache compiladas na hora (sem flash ao
  mirar).
- [x] Saves: `cellSaveDataUserListAutoSave` / `UserListSave` /
  `UserListLoad` implementadas (antes nada era gravado).
- [x] Instalação no HDD: o jogo copia seus caches e o diálogo em streaming no
  primeiro boot (`cellGameDataCheckCreate2` responde instalação nova).
- [x] Logs das sessões: linhas com tempo, as 10 últimas guardadas, uma linha
  de telemetria por segundo, relatório de travada de 3 s e detalhe das
  passadas longas.
- [x] Fundo do menu de pausa: cópias NV3089 feitas pela CPU em alvos da GPU
  agora chegam à GPU (`PS3RECOMP_ENG_GUEST_WRITE`); redução de profundidade
  na GPU religada.
- [x] Reaproveitamento de vértices no mesmo quadro para a geometria dos SPUs
  desenhada duas vezes (`PS3RECOMP_ENG_VCACHE_FRAMEREUSE`).
- [x] Corrigidos: o piscar da mira (uma cópia da cena pela CPU sobre a
  memória de um mapa de sombra); as travadas de 3 segundos ao entrar em áreas
  novas (compilações do Metal na thread do RSX); a memória subindo (um
  autorelease pool na thread do relógio de quadros); tabela de 65536 funções
  de shader; saída estéreo com limitador (sem estouro); cópias da cena na GPU;
  um laço mais rápido no interpretador de SPU; encerramento limpo ao fechar a
  janela e com SIGTERM; caminhos de HDD no cellFs e nos troféus; nenhum
  desenho descartado além de 8192 registros.
- [x] Medidos e descartados: um fluxo de vértices por atributo
  (`PS3RECOMP_ENG_PLANAR`), um pool reaproveitado de alvos de sombra.
- [x] Gatilhos adaptáveis do DualSense, vindos do port do Resistance 1
  (11/11/2026): o R2 tem o clique de um gatilho de arma e atira no clique
  (mais ou menos na metade), vibra enquanto está apertado e o jogo vibra; o
  L2 tem uma resistência leve. Os outros controles continuam com gatilhos
  livres. `PS3_PAD_ADAPTIVE=0` desliga, `PS3_PAD_FIRE_AT` muda o ponto do
  aperto; um botão no launcher, e um botão Atirar com R2 (estilo PS5) na
  página Controles que troca L1/R1 com L2/R2. Sentido no DualSense de um
  jogador, por USB, em 13/11/2026 (com o Steam fechado; veja abaixo).
- [x] Geração de quadros MetalFX, vinda do port do inFAMOUS 2 (12/11/2026,
  `PS3_FRAMEGEN=1`, um botão no launcher, desligada por padrão, macOS 26+):
  um quadro gerado entre cada dois que o jogo desenha, com o HUD recolocado
  intacto. A câmera é a view-projection do mundo nas constantes de vértice
  c[8..11] (a mais comum entre os desenhos 3D do quadro, o que deixa de fora
  as cascatas de sombra e a projeção própria da arma em primeira pessoa); a
  profundidade é copiada onde a cena é composta; a arma (profundidade abaixo
  de 0,2) anda junto com a câmera. Autoteste sem janela andando e virando:
  34–41 dB contra 24–28 de uma mistura 50/50, escala de movimento 1 a melhor,
  câmera parada com movimento exatamente zero, ~2 ms de GPU por quadro
  gerado. Ligada também pelo host de janela (o Jogar do launcher). Ainda
  não testada numa janela por um jogador.

- [x] Mais do DualSense (13/11/2026): a barra de luz no laranja do jogo (ou
  outra cor, ou desligada) ficando vermelha com tiros e explosões, as luzes
  de jogador e a mira por giroscópio opcional (girar e inclinar o controle
  enquanto mira, o L1 onde os controles o colocarem, ou sempre). Os gatilhos adaptáveis não faziam
  nada no DualSense do jogador porque o Steam (Steam Input) segurava o
  controle e reescrevia a saída dele; com o Steam fechado eles funcionam. O
  port agora limpa os bits de economia de energia do controle ao abri-lo e
  avisa no log quando o Steam está aberto. Mira por giroscópio ainda não
  testada por um jogador. Do port do Resistance 1 (14/11/2026): o botão de
  mudo liga e desliga o som do jogo (a luz dele mostra), um clique no
  touchpad é o SELECT (o botão Create) e a bateria fraca é avisada no log;
  o README tem uma seção sobre o DualSense.

- [x] Dos outros ports de Resistance (13/11/2026): os ganhos da thread do
  RSX do port do Resistance 3, como o port do Resistance 1 os trouxe
  (texturas achadas por índice hash, só as constantes de vértice que mudaram
  copiadas, filtro de endereços antes das buscas de superfície, sem a sombra
  de estado antiga, 2048 visões de textura com descarte LRU, caminho direto
  para palavras simples da FIFO), e o "dormir" de uma thread que só lê o
  relógio. A/B sem janela na primeira fase, dois pares em ordem invertida,
  o jogo nos 30 fps dele: thread do RSX 450 -> 399 ms ocupada por segundo
  (-11%), processo inteiro 276% -> 217% de CPU (Mac mais frio, mais folga
  antes de esquentar). A imagem não muda. Cada parte tem um desligador
  (README, Ambiente). Também as correções do port para PC do Resistance de
  Psyykosis (MIT) que o port do Resistance 1 trouxe: o
  `cellSpursReadyCountStore` sem trava (8% da thread principal em cenas
  pesadas lá), o "acordar" do canal das SPUs sob a trava e uma espera curta
  antes de uma SPU raw dormir, um `stwcx.` com o mesmo valor mantendo as
  reservas das SPUs, saltos indiretos das SPUs alinhados, o registrador de
  destino do ARL do vertex program e o teste de alfa sobre o alfa de 8 bits
  guardado. Gameplay conferido sem janela: mesma imagem, nenhum timeout de
  SPU. O BLIT_NEST do port do Resistance 1 não fez falta: o Resistance 2 não
  recusa nenhuma dessas cópias.

- [x] Supersampling (13/11/2026, vindo do port do Resistance 1): uma
  resolução interna acima da janela agora é reduzida para a janela com um
  filtro Lanczos, contando todos os pixels, em vez de a camada amostrar, e
  assim tira o serrilhado e a cintilação; opção 5K (4×) no launcher.
  `PS3_DOWNSCALE=0` desliga. Conferido pelo teste do próprio host de janela
  (um xadrez de 1 pixel sai cinza uniforme; uma imagem branca fica branca
  até a borda); ainda não visto numa janela aqui. A nitidez (CAS) agora é
  aplicada depois da redução, na janela, em vez de antes, onde a redução a
  apagava (`PS3_CAS_AFTER=0` volta); o quadro real da geração de quadros
  também a leva. Da revisão do caminho de apresentação da janela feita no
  port do Resistance 1: um quadro cuja redução ou MetalFX falha é desenhado
  com uma cópia filtrada em vez de descartado, falhas da GPU são contadas e
  desligam o caminho que falha, a redução escreve direto na tela quando não
  há nitidez (uma cópia a menos), uma captura do que está na tela
  (Cmd+Shift+S) e uma redução em luz linear experimental.

- [x] Pipelines que eram a mesma pipeline (02/12/2026): a chave da pipeline
  deixou de fora o estado de testes desligados (blend, profundidade,
  stencil, culling) e texturas 3D ou cubo em unidades que o shader nem
  amostra. Em 25 minutos da primeira fase, 967 pipelines eram 176
  diferentes; desenhos pulados esperando pipeline 27 mil -> 1, imagem igual.
- [x] Sem vazamento de memória (02/12/2026): 25 minutos sem janela na
  primeira fase, memória estável em 1,58-1,63 GB.
- [x] Contas de ponto flutuante do SPU pela metade do custo (03/12/2026):
  cada operação de precisão simples do SPU consultava uma chave que custava
  tanto quanto a conta; agora ela é escolhida na compilação, com resultados
  idênticos. Mac livre: 30 fps cravados, CPU do jogo 218% -> 208%; com outras
  oito threads ocupadas, 22,4 -> 25,8 fps.
- [x] Mais um terço a menos (04/12/2026): flush-to-zero do ARM junto com o
  arredondamento para zero, então cada conta de float confere só o
  resultado (1,12 -> 0,74 ns por fma), e `csflt`/`cuflt` em quatro pistas
  de uma vez; idêntico bit a bit nos testes. Primeira fase, Mac livre:
  travado em 30 fps com CPU 211% -> 176%, destravado 38,9 -> 53,3 fps.
- [x] Resolução interna que acompanha a tela (06/12/2026, vindo do port do
  PES 2013): `PS3_RES_SCALE=auto`, "Automática" no launcher, escolhe o maior
  passo de um quarto (1 a 4) cuja imagem ainda cabe nos pixels onde o jogo
  aparece: a tela em tela cheia ou sem bordas, senão a janela. Uma tela
  múltipla de 720p recebe a imagem 1:1 (1080p 1,5, 1440p 2, 4K 3, 5K 4);
  qualquer outra é ampliada um pouco em vez de reduzida, porque uma redução
  por uma fração como 1,25 fica mais borrada que as duas. O host da janela
  faz a conta antes de abrir o jogo e passa o número. Conferido com o host
  neste Mac (janela 2560x1440 -> 2, tela cheia 3024x1964 -> 2,25) e nos
  testes.

## Próximos passos

- [ ] (em andamento) **Port de Android (experimental).** Feito até agora:
  o app (`android/`: activity do SDL, APK sem Gradle, `push_data.sh` para o
  disco, o EBOOT e os saves do dono), o backend Vulkan da RSX, dicas de
  desempenho ADPF, turbo da Adreno, telemetria de temperatura e controles
  na tela como um controle virtual do SDL, que sai de cena quando um
  controle físico conecta. Um tablet (Adreno 825): média de 15,6 → 27,7 fps
  na gameplay entre duas sessões em 16/12/2026. O que melhorar, do mais
  importante para o menos:
  - [x] **Controles na tela: andar para frente virava a imagem de cabeça
    para baixo e a mostrava duplicada; correr também virava** (corrigido
    em 17/12/2026, confirmado jogando no tablet). Eram dois defeitos: os
    gatilhos da tela ficavam em 0 em repouso, que o SDL lê como meio
    apertado, então o L2 (correr) e o R2 ficavam apertados o tempo todo e
    todo passo era uma corrida; e a cópia de superfície do backend Vulkan
    (`copy_rect`), que o borrão da corrida usa para reduzir a imagem,
    montava o retângulo no espaço de recorte do Vulkan enquanto o shader
    de vértice inverte o Y para o D3D, então a cópia saía espelhada e era
    misturada por cima do quadro. Agora os gatilhos ficam em -32768, a
    cópia usa o espaço do D3D, e um botão tocado rápido não fica mais
    preso (o mínimo de 250 ms comparava dois relógios).
  - [x] **Controles na tela feitos para tablet** (17/12/2026, testado no
    tablet). Mirar arrastando na metade direita (a velocidade do dedo vira
    o analógico direito, e o dedo parado para o giro) no lugar de um
    analógico pequeno no canto. Zoom e correr são toques que ligam e
    desligam. Um editor de layout (segure o olho) move e redimensiona cada
    controle e ajusta a opacidade e a velocidade da mira. Fica salvo no
    aparelho.
  - [ ] Conferir as texturas fase a fase (quebradas, pretas ou verdes).
  - [ ] A RSX trava de vez em quando ("GPU sit and spin timeout", 27 numa
    sessão): o relógio de quadros tinha subido para 100 µs em todas as
    plataformas; voltou ao padrão de 50 µs, e uma sessão de 10 minutos
    ainda teve 4.
  - [x] **Antisserrilhado 2x desligado por padrão, com neblina e cor
    certas** (17/12/2026). Sem o AA 2x1 a cena tem 1280 de largura em vez
    de 2560, então desenha metade dos pixels e escapa dos contornos da
    Adreno para alvos largos: 12 → 17,5 fps parado no Moonpool no tablet
    de teste. Antes, esse modo perdia a neblina, a fumaça e a gradação de
    cor (imagem azulada e lavada). O passe que lê a cena enquanto desenha
    nela pede a grade de amostras de 2560, e o motor recusava por tamanho
    diferente. Agora ele lê o alvo de 1280 como a superfície inteira.
    Conferido no Mac (20 s de vídeo andando, 0 piscadas em 597 quadros) e
    no tablet (58 s de vídeo, 17,5-19,6 fps, sem piscadas na tela inteira).
  - [ ] Taxa de quadros nas cenas pesadas e calor em sessões longas.

- [ ] (em andamento) Combate pesado abaixo de 30 fps: a geometria dos SPUs
  em endereços novos a cada quadro erra o cache de vértices.
- [ ] (em andamento) Confirmar jogando: os efeitos da Moonpool (quadrados
  pretos no lugar de vapor/água, faíscas estranhas, distorção como água
  acompanhando a câmera) depois de `PS3RECOMP_FP_UNNORM_VOL` e
  `PS3RECOMP_ENG_GUEST_WRITE`; neblina um pouco mais escura que no PS3.
- [x] Saves entre sessões: os checkpoints são gravados, e o Continue Game
  carrega o último (`cellSaveDataUserListAutoLoad`).
- [x] Tradução relocável de SPU ligada por padrão
  (`tools/lift_r2_relocmods.py`).
- [x] Explosão de shaders na bay area: a escala de texel vai no buffer de
  constantes (`PS3RECOMP_FP_UNNORM_UNIFORM`).
- [ ] Medir a tradução relocável com a máquina quente (aquecimento).
- [ ] Validar o que foi trazido do ps3recomp v0.19 (#670, #693, #635, #666,
  #659) e atualizar o patch do toolkit para a v0.19.
- [x] Todas as fases da campanha carregam e rodam (14/11/2026): um save 100%
  (o da versão europeia, descriptografado com a própria chave de arquivo
  seguro do jogo, toda `FF`, que o `PS3_SAVEDATA_LOG_SFID=1` mostra) numa
  cópia descartável do HDD libera o Load Level, e uma varredura sem janela
  entrou no primeiro checkpoint de cada uma das dez fases no Normal, passou o
  vídeo de abertura e chegou à gameplay: Islândia, San Francisco, Orick
  (scotia), Scotia Ship, Twin Falls, Badlands, Chicago, Islândia 2, Bayou e
  Chicxulub. Nenhum timeout de GPU ou SPU, todas as imagens certas. Mac
  quente, sem janela: 28-30 fps na maioria, Twin Falls 18 e Chicago 21 (as
  mais pesadas); o vídeo de abertura de Orick rodou a 6-12 fps. Falta: jogar
  cada fase até o fim.
- [x] `RES_LEVEL=<n>`: confirmar se o EBOOT aceita `-level` (14/11/2026):
  não aceita; com `-level` (ou `-checkpoint`) no `PS3_ARGV` o jogo vai para a
  tela título do mesmo jeito. A tabela de opções fica em `0xD53400` e a fase
  atual em `0x121160C`. As fases se abrem pelo Load Level com um save.
- [x] Descobrir por que o front end deixa o port 0 desabilitado
  (04/12/2026): não deixa mais. A BackgroundThread do jogo liga o port 0
  (func_002E7F58, antes de preparar os troféus; depois de uma primeira
  instalação a tabela é zerada e func_0026CAE0 liga de novo), visto com
  `PPU_WWATCH`. Alguma correção anterior do runtime tornou o hook
  desnecessário (não foram a do lwcond nem a do poll HTTP: desfazendo cada
  uma, continua funcionando). Com o hook desligado, testes sem janela passam
  pelo aviso de save, por uma primeira instalação, pelo menu da 01.60 e pelo
  Continue até a fase; por isso ele vem desligado (`RES_FRONTEND_PORT0=1`
  traz de volta). Ele também anulava os momentos em que o jogo desliga o
  port 0 de propósito.
- [ ] 30 fps constantes no jogo todo, sem travamentos. Em 30/10/2026 a
  gameplay normal fica em 28–30 fps (eram 14,5) e os quadros de 100 ms ou
  mais caíram de 27 para uns 3 por minuto; falta o combate pesado. Medido de
  novo em 06/12/2026, Mac livre, sem janela, no primeiro checkpoint de cada
  fase no Normal (o save 100%, andando um pouco para frente), depois das
  contas de float do SPU mais baratas: todas as fases ficam em 30 fps
  (29,5-30,0 de média). Twin Falls (18 em 14/11, com o Mac ocupado) e
  Chicago (21) agora também ficam em 30. A única queda de verdade foi em
  Orick, uns 10 s a 16-25 fps, com a thread do RSX ocupada e, em volta,
  código do SPU rodando no interpretador a até 100 milhões de instruções/s.
  Esse código já tinha lift, mas nunca rodava traduzido: o tradutor tinha
  grudado 19 módulos de job no anterior, e um módulo carregado valia pelo
  tamanho inteiro da tradução, então os dados do job, que vêm logo atrás,
  o tiravam de cena. Corrigido no mesmo dia: pico de SPU interpretada em
  Orick 130-167 → 22-34 M/s, avisos de rajada 17-19 → 0-1 por teste, 30,00
  fps contra 29,86 lado a lado; Islândia, Scotia Ship, Chicago e Bayou sem
  mudança (29,8-30,0). Falta: combate pesado, alguém jogando.
- [ ] (em andamento) Depois, 60 fps. Feito (14/11/2026): o "Unlock FPS" da
  comunidade para a 01.00 (patch.yml do RPCS3, Whatcookie) como
  `RES_UNLOCK_FPS=1` e um botão no launcher: os tempos mínimos escritos no
  `port/patches.cpp`, os dois desvios do limitador de quadros postos atrás de
  uma chave no código traduzido pelo `tools/apply_r2_unlock_fps_patch.py`.
  Sem janela na primeira fase, com outro jogo rodando no Mac: 34,6 fps de
  média, 48 no máximo. O que segura abaixo de 60 agora é a thread principal
  esperando as tarefas das SPUs; no caminho se viu que o "dormir" na leitura
  do relógio vindo do port do Resistance 3 atrasava essas esperas (destravado
  22 -> 33 fps quando ele espera 20000 leituras antes de dormir, e a 30 fps
  26,5 -> 28,8 fps com menos CPU). O patch de campo de visão também entrou
  (`RES_FOV`, uma escolha no launcher; conferido numa captura em 0,7).
  Medido de novo em 04/12/2026 com o Mac livre, sem janela na primeira fase:
  39,5 fps de média destravado (36 no pior momento). O relógio de vblank a
  120 Hz já existe (`PS3_VBLANK_HZ=120`), mas ainda não muda nada (39,6 fps),
  porque só faz diferença acima de 60 fps; por isso o launcher não o liga. O
  limite era uma thread de SPU a uns 95% de um núcleo, rodando uma lista de
  tarefas (o jogo dá cada lista a um SPU só) cujo código é conta de float;
  com essas contas um terço mais baratas (veja acima), a mesma rodada dá
  53,3 fps. Falta: o resto do caminho até 60, uma rodada de um jogador.
- [x] O launcher de desktop (`launcher/`, adaptado do port do Resistance: Fall
  of Man), com instalação em um clique e descriptografia sem o RPCS3.
- [x] Um build de release do launcher (a partir da v0.2.2, 14/11/2026):
  assinado ad hoc, um zip para o RecompLauncher e um dmg em cada release do
  GitHub.
- [ ] Testar a instalação em um clique do começo ao fim num Mac limpo.
- [ ] RecompLauncher: o perfil (`recomplauncher.json`), o `--prepare` sem
  janela do launcher e o `scripts/package-recomplauncher.sh` já estão aqui, e
  toda release desde a v0.2.2 traz esse zip; falta um prepare completo num
  Mac limpo e a listagem no recomplauncher.com (README do launcher, "RecompLauncher").
  Online pelo RecompLauncher (12/11/2026): a instalação compila a versão
  01.60 depois da campanha (sem nunca fazê-la falhar), um bloco Online roda
  o `--play-online` sem janela nos 30 fps do próprio jogo, o online ID é
  definido na janela do launcher (o perfil não tem configuração de texto),
  códigos de saída 47 a 51; testado só com entradas falsas, falta uma
  instalação de verdade e um início online pelo RecompLauncher.
- [ ] Mandar as correções genéricas do toolkit para o upstream (tabelas de
  workloads por instância, a correção do despertar perdido, a aposentadoria
  de overlays, `ESRCH`, NV0039, a releitura do `put` no FIFO, a amostragem
  de recorte).

## Mais adiante

- [x] Multiplayer online pelo PS Rewired (12/11/2026: login, lobby e uma
  partida no mapa de Chicago, jogada pelo Jogar online do launcher; o
  histórico abaixo). Falta: sessões mais longas e todos os modos, e os
  momentos pesados (56 segundos abaixo de 25 fps naquela partida, a thread
  do RSX saturada). Competitivo e o cooperativo de 8 jogadores. A Sony
  fechou os servidores do Resistance em abril de 2014. Projetos da comunidade
  estão trazendo-os de volta para consoles reais e para o RPCS3: há relatos
  de que o PS Rewired roda o cooperativo e as partidas ranqueadas do
  Resistance 2 (acessado trocando o DNS do console), e o VGFury mostrou um
  primeiro alpha de outra restauração em setembro de 2026. O port do
  Resistance: Fall of Man já tem a base no patch do toolkit dele (11/11/2026):
  sockets de verdade (`PS3_NET_ONLINE=1`), consultas por um DNS escolhido
  (`PS3_NET_DNS`), login e ticket da PSN feitos localmente
  (`PS3_NP_SIGNIN=1`), e com isso aquele jogo entra no PS Rewired. Neste
  port essas mudanças estão no patch do toolkit desde 11/11/2026, todas
  desligadas por padrão (o jogo offline não muda; os testes unitários delas
  passam aqui). O guia do PS Rewired para o RPCS3 lista o Resistance 2 com o
  DNS `67.222.156.250` ou com a troca de host
  `resistance2.ps3.online.scea.com=67.222.156.250`; esse é o nome de servidor
  que está no executável deste jogo, e `PS3_NET_DNS` / `PS3_NET_HOSTS` cobrem
  os dois jeitos. Primeira tentativa (11/11/2026): com essas chaves a versão
  do disco (01.00) abre, se considera online, recebe o ticket e chega ao menu
  Cooperative, mas a lógica de login do próprio jogo responde "You've been
  signed out of the PlayStation®Network" e não chega a falar com o servidor.
  Um erro do port achado no caminho foi corrigido (o jogo reserva a porta UDP
  1900 para procurar um roteador UPnP; com outro programa nessa porta a
  reserva falhava). A lista de jogo online do RPCS3 diz que este jogo
  funciona no PS Rewired com a atualização 01.60, e o servidor do Resistance:
  Fall of Man só aceitou a última atualização daquele jogo. Então o online
  agora roda a partir de um segundo build, o da atualização 01.60, mantendo
  a 01.00 para a campanha (12/11/2026): o `tools/build_online.sh` baixa os
  dois pacotes oficiais da atualização, confere e extrai os dois e compila o
  executável da 01.60 (decifrado pelo `tools/decrypt_self.py` sem o RPCS3
  desde 12/11/2026: licença NPDRM gratuita; o resultado tem o SHA-256
  conhecido), e o **Jogar online** do launcher o roda numa pasta
  própria (pastas de HDD próprias: um `dev_hdd1` vazio, já que o cache da
  instalação da 01.00 o deixa em laço no boot, e os patches de dados da
  atualização, que ele só monta quando ouve que a instalação no HD existe)
  nos 30 fps do próprio jogo, como as regras do servidor exigem. Em
  12/11/2026 o build 01.60 roda, faz login e chega ao contrato de uso do PS
  Rewired; no mesmo dia um jogador passou pelo lobby e jogou uma partida
  (uns cinco minutos, 27,7 fps de média).
