# ChiliChippers, Fatia 1: plano de slices e veredito de escopo

Refinamento de 2026-12-12. PRD em [fatia-1-prd.md](fatia-1-prd.md), TRD em [fatia-1-trd.md](fatia-1-trd.md).

Stack fechada: Rust, Windows 10/11 x64, executável único, licença MIT. Nada commitado no GitHub até a primeira versão.

## §3 Plano de slices

Greenfield: nenhuma slice tem embasamento em código (`?` em todas). O TRD é proposta de desenho.

| # | Slice | Entrega sozinha | Bloqueada por | Modo |
|---|---|---|---|---|
| 0 | Spike de sensores sem admin | Relatório: `IOCTL_DISK_PERFORMANCE` em handle de volume, `CallNtPowerInformation` (`CurrentMhz`), `NtQuerySystemInformation` por núcleo, todos com usuário padrão. Decide API direta ou plano B (PDH) por sensor. | nada | AFK |
| 1 | Esqueleto na bandeja | Workspace (`cc-logfmt`, `cc-core`, `cc-platform`, `chilichippers`), exe único com ícone na bandeja, menu "Sair", instância única, ícone reaparece após reinício do Explorer, perfil de release. | nada | AFK |
| 2 | Formato do log (`cc-logfmt`) | Biblioteca com header, catálogo append-only, registro de 16 B, ring em arquivo pré-alocado, recuperação da cabeça por `seq` + CRC, testes de rotação e de registro rasgado. | nada | AFK |
| 3 | Coleta mínima ponta a ponta | Agendador de um timer, sumarizador (média, mínimo, máximo), sensores CPU total, RAM e commit gravando no log, config TOML lida do disco com padrões (5 s / 1 min / média), eventos de início, parada e suspensão. | 1, 2 | AFK |
| 4 | Demais sensores | CPU por núcleo, frequência, espaço por volume, leitura/escrita de disco, rede upload/download; topologia mutável (volume, interface e núcleo surgindo ou sumindo) refletida no catálogo. | 0, 3 | AFK |
| 5 | Janela de configuração | Sensores (ativar, intervalos, método), padrão global, tamanho do log, local de dados (`%APPDATA%`, pasta, portátil), "iniciar com o Windows" visível na primeira tela, idioma en/pt-BR, validação de intervalos, aplicação sem reiniciar o app. | 3 | HITL (layout sem referência visual; validar com o usuário) |

Grafo: `#3 ⟵ #1, #2` (precisa do processo e do formato); `#4 ⟵ #0, #3` (o spike decide a API; reutiliza agendador); `#5 ⟵ #3` (edita a config que a coleta já lê). `#0`, `#1` e `#2` podem andar em paralelo.

## Estado em 2026-12-14: as seis slices implementadas

| # | Slice | Evidência |
|---|---|---|
| 0 | Spike | `spikes/slice-0/RESULTADO.md`: as três APIs funcionam sem admin |
| 1 | Bandeja | exe único, instância única, ícone gerado do SVG |
| 2 | `cc-logfmt` | 13 testes (rotação, registro rasgado, redimensionamento) |
| 3 | Coleta | 15 testes do motor e da config; exe gravando a cada intervalo exato |
| 4 | Demais sensores | 9 testes; 39 canais nesta máquina (24 núcleos, 3 volumes) |
| 5 | Configuração | janela dirigida no exe real: primeira execução, validação, ajuste, idioma, encolher log, mover pasta, segunda instância |

Medido no exe de release (Xeon E5-2690 v3, Windows 10), contra as metas de DA-01:

| Meta | Padrões (4 tipos, 5 s) | Tudo ligado (10 tipos, 5 s) |
|---|---|---|
| CPU abaixo de 0,1% de um núcleo | 0,012% (7 ms por minuto) | 0,085% (51 ms por minuto) |
| RAM até 10 MB | 8,8 MB working set, 1,7 MB privados | 8,8 MB, 1,7 MB |
| Exe até 2 MB | 450 KB | idem |

Desvios do TRD, com motivo:

- Memória por `GlobalMemoryStatusEx`, não `GetPerformanceInfo`: esta custa ~8 ms por chamada (medido), aquela ~2 µs. O commit lido só difere do valor do sistema dentro de um job com limite de memória.
- A thread de amostragem espera em `recv_timeout` do canal, não em waitable timer Win32: mesmo comportamento (bloqueia sem girar), código portável. Sem `TolerableDelay`.
- "Aplicar" para e reinicia a thread de amostragem em vez de recarregar a config a quente: mais simples, e é o que libera o log para mover ou redimensionar.
- Frequência da CPU: um canal com a média dos núcleos, rotulado "sem turbo".

Não exercitado (o código existe): suspensão e hibernação, salto de relógio, desligamento do Windows, disco cheio, pasta sem permissão no início, "iniciar com o Windows" (grava em `HKCU\...\Run`; não foi ligado nos testes para não alterar o registro da máquina), Windows 11, CPU AMD, escala de tela acima de 100%.

## Estado em 2026-12-14: fatias 2 a 5

Implementadas na sequência, sem refinamento próprio (decisão do usuário: seguir até o produto final).

| Fatia | Entregue | Fora |
|---|---|---|
| 2, sensores de hardware | Temperatura, uso e memória de GPU pelo kernel gráfico do Windows (D3DKMT: vale para NVIDIA, AMD e Intel, sem admin); bateria | Temperatura de CPU e ventoinhas: exigem driver de kernel assinado e elevação |
| 3, alertas | Regras com gatilho, dispensa, direção e sustentação; som único; aviso perto da bandeja sem tomar o teclado; registro no log | Mais de 8 regras pela tela (só pelo arquivo) |
| 4, espiadinha | Atalho global, canto, monitor, fonte, botão Testar, marcação por sensor | |
| 5, entrega | Estimativa de dias, exportação CSV e binária (tela, menu, linha de comando), `LOG_FORMAT.md` com prompt para IA, README, licença, ícone e versão no exe, `releases/` | Assinatura digital |

Verificação: 49 testes automatizados; exe real dirigido por script (validação de histerese, disparo de dois alertas, aviso sem roubar foco, espiadinha por botão e por atalho, atalho efetivamente registrado, exportação CSV com amostras, alertas e eventos). Leitura de GPU conferida contra o `nvidia-smi` (mesma temperatura e mesma memória).

Consumo final do exe (568 KB): padrões 0,027% de um núcleo e 9,1 MB; os 14 sensores ligados 0,105% e 9,2 MB (meta de 0,1% estourada por pouco nesse caso extremo; uso de GPU e rede são os mais caros).

Decisões tomadas sem consulta, a revisar se incomodarem: sensor pode ser lido sem gravar no histórico (basta ter alerta ou estar na espiadinha); temperatura de GPU ligada por padrão; alerta vale para todas as instâncias do sensor (cada núcleo, cada unidade); o som é o "Exclamação" do próprio Windows.

Não exercitado além do que a fatia 1 já listava: clique real do mouse nos painéis (foi por mensagem), diálogo "Salvar como" da exportação (a exportação em si foi testada pela linha de comando), mais de um monitor, máquina com bateria, placa AMD ou Intel.

## Divergências reconciliadas entre PRD e TRD

- Idioma: PRD manda (inglês padrão, pt-BR por escolha). A detecção automática proposta no TRD foi removida.
- O TRD responde, como proposta, a estas decisões em aberto do PRD: DA-02 (Win32 puro via `windows-sys`), DA-07 (arquivo único, catálogo + registro de 16 B), DA-08 (`NaN` e registro de evento), DA-09 (UTC), DA-10 (CRC por registro, ignora o inválido), DA-16 (segunda instância abre a config da primeira e sai), DA-17 (HKCU Run, corrige caminho ao iniciar), DA-18 (marcador ao lado do exe ou `location.toml` em `%APPDATA%`), DA-22 (TOML com `schema_version`).

## Decisões de produto fechadas

Aceitas pelo usuário em 2026-12-13, todas como sugeridas. Prevalecem sobre a seção "Decisões em aberto" do PRD.

| # | Decisão | Decidido |
|---|---|---|
| DA-01 | Meta de consumo | RAM residente até 10 MB, CPU média abaixo de 0,1% nos intervalos padrão, exe até 2 MB. Medir na slice 3. |
| DA-03/04/05 | Granularidade de ativação | Por tipo de sensor na v1 (um interruptor para "CPU por núcleo", um para "rede"), não por instância. Rede: soma das interfaces físicas ativas. Volumes: só fixos. |
| DA-05 | Ativos por padrão | CPU total, RAM, commit, espaço por volume. Demais desligados. |
| DA-21 | Padrões do log | 100 MB padrão, mínimo 1 MB, máximo 16 GB; método padrão média. |
| DA-11 | Reduzir tamanho ou trocar local do log | Pedir confirmação; reduzir descarta os mais antigos; trocar local move os arquivos. |
| DA-12 | Pasta sem permissão de escrita | Avisar e cair em `%APPDATA%` até o usuário escolher outra. |
| DA-13 | Aviso de erro na fatia 1 | Tooltip do ícone + linha de estado na janela de configuração. |
| DA-14 | Validação de intervalos | Log precisa ser múltiplo da inspeção; subir o global acima do log de um sensor ajusta o sensor e avisa. |
| DA-15 | Intervalo parcial ao encerrar | Gravar com as leituras disponíveis. Flush a cada 5 min. |
| DA-19/20 | Primeira execução e aplicação | Primeira execução abre a própria janela de configuração; mudanças valem ao clicar "Aplicar". |
| DA-23 | Unidades | CPU %, frequência MHz, RAM e commit em MiB, espaço em %, disco em MiB/s, rede em bytes/s. Commit é um sensor; uso real do pagefile fica fora (fonte não apurada). |
| DA-24 | Clique no ícone | Duplo clique abre configurações. Tooltip: nome + estado. |

## §4 Veredito de escopo

🟡 cabe raso (T1: 1 repo novo · 6 slices · 1 entregável · embasamento vazio · sem migração · sem contrato público).

O que ficou raso, por nome:

- TRD sem âncora `arquivo:linha`: não existe código. Todo ponto técnico é proposta.
- APIs e crates marcados "a verificar" e a lista "Não apurado" do TRD: não confirmados em fonte primária nem medidos. A slice 0 cobre as três de maior risco.
- Nenhuma medição de RAM, CPU ou tamanho de exe.
- Sem desenho visual da janela de configuração (slice 5 é HITL por isso).
- Sem board de vault: este refinamento vive só nestes três arquivos.
