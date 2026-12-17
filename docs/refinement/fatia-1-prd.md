# PRD-fast: ChiliChippers, Fatia 1 (monitor na bandeja com histórico)

Slogan: "Chill your chips". Open source (MIT), Windows 10/11 x64, Rust, executável único. Greenfield.

## 1. Problema

Quem quer saber como o hardware se comportou ao longo do tempo (não só agora) hoje depende de ferramentas pesadas, que exigem administrador ou driver, ou que não guardam histórico. Falta um utilitário leve, auditável, que fique na bandeja, colete as grandezas básicas sem privilégio elevado e grave um histórico de tamanho limitado e previsível.

A fatia 1 entrega sozinha esse núcleo: coleta e gravação. Alertas, espiadinha e exportação vêm depois e dependem dele.

## 2. Usuário e user story

**Usuário:** pessoa técnica (entusiasta de hardware, dev, suporte) em Windows 10/11 x64, que quer monitoramento contínuo com custo mínimo de CPU e RAM e sem conceder privilégio de administrador.

**User story:** como usuário de Windows, quero um executável único que fique na bandeja coletando os sensores que eu escolher e gravando um histórico rotativo de tamanho que eu defino, para ter o registro do comportamento da máquina sem pagar em desempenho nem instalar driver.

## 3. Regras de negócio

### Processo e bandeja
- **RN01.** O produto é um único executável para Windows 10/11 x64. Roda sem privilégio de administrador e sem instalar driver.
- **RN02.** Ao iniciar, o app cria um ícone na bandeja do sistema e não exibe janela principal permanente.
- **RN03.** O menu de contexto do ícone tem exatamente dois itens: "Abrir configurações" e "Sair".
- **RN04.** Instância única: uma segunda execução não cria segundo ícone nem segundo coletor, e não grava no log.
- **RN05.** "Sair" encerra a coleta, remove o ícone e termina o processo, deixando config e log íntegros.

### Sensores
- **RN06.** Sensores da fatia 1: uso de CPU total; uso de CPU por núcleo; frequência da CPU; RAM em uso; commit/pagefile; espaço ocupado em disco por volume; leitura de disco em MB/s por volume; escrita de disco em MB/s por volume; rede upload; rede download.
- **RN07.** Cada sensor é independente: pode ser ativado ou desativado isoladamente e tem seus próprios intervalos e método.
- **RN08.** Sensor desativado não é lido nem gravado.
- **RN09.** Nenhum sensor da fatia 1 pode exigir elevação (UAC) ou driver.

### Amostragem e sumarização
- **RN10.** Existe um padrão global com dois intervalos: inspeção (padrão 5 s) e log (padrão 1 min).
- **RN11.** Cada sensor herda os intervalos globais, salvo quando tiver valor próprio configurado.
- **RN12.** Intervalo de inspeção: mínimo 1 s.
- **RN13.** Intervalo de log: mínimo igual ao intervalo de inspeção efetivo do mesmo sensor. Configuração que viole RN12 ou RN13 não é aceita.
- **RN14.** Cada sensor tem um método de sumarização: média aritmética, mínimo ou máximo.
- **RN15.** A cada intervalo de log, o app grava 1 registro por sensor ativo com o resultado do método aplicado às leituras feitas naquele intervalo. Exemplo de referência: inspeção 5 s, log 1 min, média = 12 leituras, 1 registro com a média das 12.

### Log
- **RN16.** O histórico é persistido em formato binário com registros de tamanho fixo.
- **RN17.** O log tem tamanho máximo configurável em MB e nunca ocupa mais que esse valor em disco.
- **RN18.** Ao atingir o tamanho máximo, novos registros sobrescrevem os mais antigos (rotativo).
- **RN19.** O histórico sobrevive a encerramento e reinício do app: ao reabrir, os registros anteriores continuam lá e a gravação prossegue.

### Configuração
- **RN20.** A janela de configuração contém: lista de sensores com ativar/desativar, intervalo de inspeção, intervalo de log e método por sensor; padrão global de intervalos; tamanho máximo do log; local de config e log; "iniciar com o Windows"; idioma.
- **RN21.** Local de config e log, três opções: `%APPDATA%` (padrão), pasta escolhida pelo usuário, ou modo portátil (ao lado do executável).
- **RN22.** "Iniciar com o Windows" vem desligado por padrão. Na primeira execução, a opção aparece já na primeira tela, sem navegação adicional.
- **RN23.** Idiomas da interface: inglês (padrão) e pt-BR.
- **RN24.** Toda a configuração é persistida e restaurada na execução seguinte.

### Não funcional
- **RN25.** Consumo mínimo de CPU e RAM é requisito forte. O app não faz trabalho de coleta para sensores desativados e não acorda com frequência maior que o menor intervalo de inspeção ativo. Meta numérica: ver DA-01.
- **RN26.** O repositório é público, sob licença MIT, e qualquer pessoa consegue compilar o executável a partir do código-fonte.

## 4. Edge cases

Comportamento proposto para cada caso. Itens com (DA-n) dependem de decisão em aberto.

| # | Situação | Comportamento proposto |
|---|---|---|
| EC01 | Volume removido (pendrive, disco externo, unidade de rede) | Sensores daquele volume param de produzir leitura, sem erro para o usuário e sem derrubar os demais. Ao voltar, a coleta é retomada. Identidade do volume no histórico: DA-06. |
| EC02 | Novo volume conectado durante a execução | Aparece na lista de sensores. Se já entra ativado ou não: DA-05. |
| EC03 | Máquina suspensa ou hibernada | Nenhum registro é fabricado para o período dormindo. Ao acordar, o intervalo de log em curso não mistura leituras de antes e depois da suspensão como se fossem contíguas. Como o buraco é representado: DA-08. |
| EC04 | Relógio alterado (ajuste manual, sincronização NTP, horário de verão, fuso) | A cadência de inspeção e de log não usa o relógio de parede, logo não dispara rajada nem trava. Efeito no timestamp gravado e na ordem do histórico: DA-09. |
| EC05 | Disco do log cheio | Falha de escrita não derruba o app nem corrompe registros já gravados. A coleta segue e a gravação é retentada. Como o usuário é avisado: DA-13. |
| EC06 | Log corrompido ou truncado (queda de energia, edição externa) | O app inicia mesmo assim. Não lê lixo como dado válido. Recuperar a parte válida ou recriar o log: DA-10. |
| EC07 | Pasta de config/log sem permissão de escrita (inclui modo portátil em pasta protegida, como Program Files) | O app não falha em silêncio. Informa o problema e permite escolher outro local. Fallback automático para `%APPDATA%` ou não: DA-12. |
| EC08 | Mudança de intervalo de log ou de método com log já existente | Registros antigos permanecem interpretáveis com o intervalo e método da época em que foram gravados. Como isso fica registrado no formato: DA-07. |
| EC09 | Redução do tamanho máximo do log com log já maior que o novo valor | São descartados os registros mais antigos até caber. Pedir confirmação antes (perda de dados): DA-11. |
| EC10 | Aumento do tamanho máximo do log | Histórico existente preservado. |
| EC11 | Mudança do local de config/log com dados já existentes | Mover, copiar ou começar do zero: DA-11. |
| EC12 | Sensor indisponível (API não responde, contador inexistente naquela máquina) | Sensor fica marcado como indisponível na lista, não grava valor falso (zero não é "sem leitura") e não afeta os demais. |
| EC13 | Número de núcleos lógicos muda (afinidade, VM, hot-add) ou difere entre execuções | Sensores por núcleo acompanham o número atual. Histórico dos núcleos que sumiram permanece. Depende de DA-03. |
| EC14 | Adaptador de rede aparece ou some (Wi-Fi, VPN, dock) | Leituras de rede continuam sem pico artificial na transição. Depende de DA-04. |
| EC15 | Intervalo de log que não é múltiplo do de inspeção (ex.: inspeção 7 s, log 1 min) | Aceitar e sumarizar as leituras que couberem, ou exigir múltiplo: DA-14. |
| EC16 | Intervalo global de inspeção elevado acima do intervalo de log próprio de um sensor | RN13 continua valendo. Bloquear a alteração ou ajustar o sensor: DA-14. |
| EC17 | Intervalo de log termina sem nenhuma leitura válida (sensor ficou indisponível o intervalo todo) | Não grava valor inventado. Pular o registro ou gravar marcador de ausência: DA-08. |
| EC18 | Contador cumulativo reinicia ou regride (bytes de rede, bytes de disco) | A taxa calculada nunca é negativa nem absurda; a leitura do salto é descartada. |
| EC19 | Encerramento do Windows, logoff ou morte do processo no meio de um intervalo de log | O log permanece íntegro. Perder ou gravar o intervalo parcial: DA-15. |
| EC20 | Segunda execução com a primeira já rodando | Vale RN04. O que a segunda faz antes de sair (abrir a janela de config da primeira, ou só sair): DA-16. |
| EC21 | Arquivo de config ausente, ilegível ou de versão desconhecida | App sobe com padrões e não sobrescreve o arquivo ilegível sem aviso. |
| EC22 | Explorer reiniciado (bandeja recriada) | O ícone reaparece sem reiniciar o app. |
| EC23 | Executável movido com "iniciar com o Windows" ligado, ou modo portátil levado para outra máquina | A entrada de inicialização não aponta para caminho morto sem o usuário saber. Comportamento exato: DA-17. |

## 5. Critérios de aceite

1. Um único `.exe`, executado por duplo clique em Windows 10 e Windows 11 x64 com usuário padrão, sobe sem prompt de UAC e mostra o ícone na bandeja.
2. Clique direito no ícone mostra "Abrir configurações" e "Sair"; ambos funcionam.
3. Executar o `.exe` de novo com o app já rodando resulta em um único processo coletor e um único ícone.
4. Todos os sensores de RN06 aparecem na janela de configuração e cada um pode ser ativado ou desativado isoladamente.
5. Com um sensor desativado, nenhum registro novo dele aparece no log.
6. Com inspeção 5 s, log 1 min e método média, após 10 minutos existem 10 registros por sensor ativo, cada um igual à média das leituras do respectivo minuto. O mesmo teste passa com mínimo e com máximo.
7. A interface recusa inspeção abaixo de 1 s e log abaixo da inspeção do mesmo sensor.
8. Sensor sem valor próprio muda de comportamento quando o padrão global muda; sensor com valor próprio não muda.
9. Com tamanho máximo configurado em N MB, o log em disco nunca passa de N MB, mesmo após gravar volume de dados várias vezes maior; os registros presentes são sempre os mais recentes.
10. Fechar e reabrir o app preserva o histórico e toda a configuração (sensores, intervalos, métodos, tamanho do log, local, autostart, idioma).
11. Os três locais de config/log funcionam: `%APPDATA%`, pasta escolhida e portátil. No modo portátil, nada é gravado fora da pasta do executável, exceto o que DA-18 decidir.
12. Na primeira execução, "iniciar com o Windows" está visível na primeira tela e desmarcado. Marcado, o app sobe no próximo logon; desmarcado, não sobe.
13. Interface abre em inglês por padrão e fica inteiramente em pt-BR ao trocar o idioma; a escolha persiste.
14. Cada edge case EC01 a EC23 se comporta como definido após o fechamento das decisões em aberto correspondentes, sem crash e sem corrupção do log.
15. Consumo de CPU e RAM em repouso dentro da meta definida em DA-01, medido com todos os sensores ativos nos intervalos padrão.
16. Repositório público com licença MIT; build a partir de clone limpo gera o executável.

## 6. Fora de escopo

- **Fatia 2:** temperaturas de CPU/GPU, uso de GPU e VRAM, bateria (envolve driver de kernel e UAC).
- **Fatia 3:** alertas com histerese, som e popup.
- **Fatia 4:** espiadinha com atalho de teclado.
- **Fatia 5:** tela de estimativa de dias de histórico, exportação CSV e do binário, `LOG_FORMAT.md` com prompt para IA, README passo a passo, binário em `releases/`.
- **Fora da v1:** RPM de ventoinha, gráfico de histórico, assinatura digital do executável.
- Qualquer sensor que exija administrador ou driver.
- Qualquer forma de visualizar o histórico gravado (na fatia 1 o log só é escrito).

## 7. Decisões em aberto

| # | Decisão | Impacta |
|---|---|---|
| DA-01 | Meta numérica de consumo (CPU média em repouso, RAM residente, tamanho do executável) e método de medição. | RN25, aceite 15 |
| DA-02 | Biblioteca/abordagem de interface (bandeja e janela) em Rust, dado o requisito de consumo mínimo e executável único. | RN01, RN25 |
| DA-03 | Granularidade de "CPU por núcleo": um sensor por núcleo lógico (cada um com ativar, intervalos e método) ou um único sensor que cobre todos. Núcleo lógico ou físico. Frequência da CPU: valor único ou por núcleo. | RN06, RN07, EC13 |
| DA-04 | Rede: total agregado ou por adaptador; quais adaptadores entram (loopback, virtuais, VPN). Unidade de rede. | RN06, EC14 |
| DA-05 | Quais sensores vêm ativados por padrão na primeira execução; se volume novo entra ativado; quais tipos de volume são listados (removível, rede, sem letra). | RN06, EC02 |
| DA-06 | Identidade de volume no histórico: letra, GUID do volume ou rótulo (pendrive que troca de letra, letra reaproveitada por outro disco). | EC01, EC13 |
| DA-07 | Layout do registro fixo e do cabeçalho do log: campos, tamanhos, timestamp, identificação do sensor, versão do formato, um arquivo único ou um por sensor, e como registrar mudança de intervalo/método. A definir no TRD, mas afeta as fatias 3 a 5. | RN16, EC08 |
| DA-08 | Representação de lacuna e de "sem leitura" no log (registro marcador, valor sentinela ou simples ausência). | EC03, EC12, EC17 |
| DA-09 | Timestamp gravado em UTC ou local, e tratamento de retrocesso do relógio na ordem do histórico. | EC04 |
| DA-10 | Política para log corrompido: recuperar a parte válida, recriar descartando tudo, ou preservar o arquivo antigo renomeado. Há verificação de integridade por registro? | EC06 |
| DA-11 | Mudanças que afetam dados existentes (reduzir tamanho do log, trocar local): migrar, descartar ou perguntar; exige confirmação explícita? | EC09, EC11 |
| DA-12 | Local sem permissão de escrita: fallback automático para `%APPDATA%` ou bloqueio até o usuário escolher. | EC07 |
| DA-13 | Canal de aviso de erro ao usuário na fatia 1 (não há popup de alerta até a fatia 3): estado do ícone, tooltip, mensagem na janela de configuração. | EC05, EC07, EC12 |
| DA-14 | Validação de intervalos: limites máximos; log precisa ser múltiplo da inspeção; o que acontece quando alterar o global invalida um sensor; unidades aceitas na interface (s, min, h). | RN12, RN13, EC15, EC16 |
| DA-15 | Intervalo de log parcial no encerramento ("Sair", desligamento, suspensão): gravar com as leituras disponíveis ou descartar. Política de flush em disco (durabilidade versus escrita frequente). | RN05, EC19 |
| DA-16 | Ação da segunda instância: apenas sair, ou trazer à frente a janela de configuração da primeira. | RN04, EC20 |
| DA-17 | Mecanismo de "iniciar com o Windows" (chave Run do usuário, atalho na pasta Inicializar, tarefa agendada) e comportamento quando o executável muda de caminho. | RN22, EC23 |
| DA-18 | Como o app descobre o local de config ao iniciar, já que o local é configurável (ponteiro fixo em `%APPDATA%`, arquivo marcador ao lado do exe para o modo portátil, registro). No modo portátil, a entrada de autostart conta como "gravar fora da pasta"? | RN21, aceite 11 |
| DA-19 | Primeira execução: a "primeira tela" é a própria janela de configuração aberta automaticamente, ou uma tela de boas-vindas separada. | RN22 |
| DA-20 | Aplicação de mudanças de config: imediata ou via botão salvar/aplicar; exige reinício da coleta? | RN20, RN24 |
| DA-21 | Padrões ainda sem valor: tamanho máximo do log (padrão, mínimo, máximo), método de sumarização padrão (o exemplo usa média, mas não foi fixado), idioma inicial sempre inglês ou detectado do sistema. | RN14, RN17, RN23 |
| DA-22 | Formato do arquivo de config e política de versionamento/migração entre versões do app. | RN24, EC21 |
| DA-23 | Unidades e definição exata de cada grandeza: CPU em %, frequência em MHz, RAM e commit em MB ou %, espaço ocupado em GB ou %, "commit/pagefile" como um sensor ou dois. | RN06 |
| DA-24 | Clique esquerdo ou duplo clique no ícone da bandeja faz algo (ex.: abrir configurações) ou nada. Conteúdo do tooltip. | RN02, RN03 |
