# Testes de integração no Windows

Os testes de `cargo test` cobrem a lógica: formato do histórico, resumo das leituras, alertas, configuração. Esta pasta cobre o que eles não alcançam: o **executável pronto**, com janela, bandeja, arquivos e códigos de saída.

## Como rodar

Pré-requisitos: Windows 10 ou 11, PowerShell 5.1 (já vem no Windows) e o executável compilado.

```powershell
cargo build --release
```

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\integration.ps1
```

O roteiro leva cerca de um minuto, imprime uma linha por verificação e termina com código 0 quando tudo passa, 1 quando algo falha. Para testar outro executável (por exemplo, o baixado da página de Releases), use `-Exe caminho\chilichippers.exe`. Com `-KeepSandbox` a pasta de teste não é apagada no fim.

O que o roteiro **não** faz:

- Não lê nem altera `%APPDATA%\ChiliChippers`: o programa é iniciado com `%APPDATA%` apontando para uma pasta descartável em `%TEMP%`, apagada no fim.
- Não altera o registro nem a tarefa agendada: os roteiros definem `CHILICHIPPERS_NO_AUTOSTART`, que impede o programa de ler ou alterar o início com o Windows (sem ela, uma cópia de teste corrigiria o valor em `Run` para apontar para si mesma). No fim, o roteiro confere que o valor em `Run` e a tarefa `ChiliChippers` ficaram como estavam.
- A pasta de `-Sandbox` não pode existir antes: ela é apagada inteira no fim.
- Não acessa a rede e não pede administrador: a temperatura da CPU nunca é ligada.
- Não fecha um ChiliChippers que já esteja aberto. O programa aceita uma instância por sessão, então o roteiro para com um aviso e pede que você saia pelo menu da bandeja.

Durante o teste, a janela de configuração e os painéis de alerta e espiadinha aparecem na tela por alguns segundos. Não é preciso tocar em nada.

## Como funciona

O roteiro copia o executável para a pasta de teste, inicia-o e opera a interface com mensagens do Windows: escreve nos campos (`WM_SETTEXT`), clica nos botões (`BM_CLICK`), responde às caixas de confirmação e manda o atalho da espiadinha (`WM_HOTKEY`) direto para a janela da bandeja. Os controles são achados pelos ids definidos em `crates/chilichippers/src/settings.rs`. Depois de cada ação ele confere o efeito observável: o texto da linha de status, o conteúdo de `chilichippers.toml`, o tamanho e o conteúdo do histórico, as janelas visíveis e o código de saída do processo.

## Cenários automatizados

| # | Cenário | O que é conferido |
|---|---|---|
| 1 | Primeira execução | A janela abre sozinha; `chilichippers.toml` e `history.cclog` (100 MB) são criados. |
| 2 | Validação do formulário | Campo vazio é recusado e nada é gravado. |
| 3 | Alteração de configuração | Intervalos e tamanho novos vão para o arquivo; encolher o histórico pede confirmação e o arquivo diminui. |
| 4 | Mudança de pasta | Pede confirmação; configuração e histórico vão para a pasta nova e a antiga fica só com o ponteiro. |
| 5 | Espiadinha | O botão Testar e o atalho mostram e escondem o painel. Arrastar uma linha grava a ordem sem fechar o painel, e o botão Ordem alfabética a apaga. |
| 6 | Alerta | Limites incoerentes são recusados; a regra é salva; o aviso aparece sem tomar o foco e some com um clique. |
| 7 | Histórico e exportação | Com o programa rodando, `--export-csv` devolve 0 e o CSV tem o cabeçalho documentado, o evento de início, leituras e o disparo do alerta. Com `--from` e `--to`, um período que cobre hoje traz os registros, um período no futuro traz só o cabeçalho, e data inválida devolve 1. |
| 8 | Segunda instância | A segunda sai sozinha e a primeira reabre a janela; continua havendo um processo. |
| 9 | Barra de tarefas recriada (simulado) | Ao receber `TaskbarCreated`, o programa continua vivo e responde ao atalho. |
| 10 | Encerramento limpo | Sair devolve 0 e o último registro do histórico é `clean_stop`. |
| 11 | Reinício | Com `--tray` não abre janela; sem argumento abre, com a configuração salva. |
| 12 | Histórico inacessível ao iniciar | Com o histórico preso por outro processo, o programa sobe, os alertas funcionam, a exportação devolve 1, o arquivo fica intacto e a gravação volta na execução seguinte. A falha de gravação com o programa já rodando (unidade removida) não é provocada pelo roteiro: é coberta pelos testes de `sampler.rs` e `main.rs`. |
| 13 | Configuração inválida | O programa sobe com os padrões e não sobrescreve o arquivo. |
| 14 | Histórico ilegível | O arquivo danificado é guardado como `history.bad-<número>` e um novo é criado. |
| 15 | Temperatura da CPU, aviso recusado | Ligar o sensor mostra o aviso do driver; responder Não deixa a configuração como estava. |
| 16 | Sair com uma confirmação aberta | Com o aviso na tela, Sair pela bandeja encerra com código 0 e nada é gravado. |

O cenário 9 é uma simulação: a mensagem que o Explorer difunde ao reiniciar é enviada só ao programa. Ele prova que o programa trata a mensagem sem cair, mas não que o ícone voltou à bandeja; isso está no procedimento manual abaixo.

O mesmo roteiro roda no GitHub Actions a cada mudança (`.github/workflows/ci.yml`), numa máquina sem placa de vídeo. Por isso ele só usa sensores que existem em qualquer Windows (CPU e memória).

## Procedimentos manuais

Estes cenários não são automatizados porque mexem na sessão de quem está usando a máquina, pedem a confirmação de administrador do Windows ou dependem de hardware.

| # | Cenário | Procedimento | Resultado esperado |
|---|---|---|---|
| M1 | Reinício real do Explorer | Com o programa na bandeja, abra o Gerenciador de Tarefas, selecione "Windows Explorer" e clique em **Reiniciar**. | O ícone da pimenta volta à bandeja em poucos segundos e o menu do botão direito funciona. |
| M2 | Iniciar com o Windows | Marque "Iniciar com o Windows" e clique em Aplicar. Teste dos dois jeitos: reiniciando o computador, e só saindo da sessão e entrando de novo. | Nos dois casos o programa sobe direto na bandeja, sem abrir a janela, e o ícone da pimenta aparece. |
| M3 | Instalação do PawnIO pelo programa | Marque o sensor, aceite o aviso e escolha **Sim** para baixar o instalador. | O instalador oficial abre depois da confirmação de administrador do Windows. Enquanto a confirmação está na tela, `%TEMP%\ChiliChippers-setup-<aleatório>\PawnIO_setup.exe` não pode ser apagado nem substituído. |
| M4 | Confirmação de administrador cancelada | No M3, ou na pergunta de reiniciar como administrador, cancele a confirmação do Windows. | O programa continua aberto, sem o sensor, e a linha de status explica o que falta. |
| M5 | Suspensão | Com o programa rodando, suspenda o computador por alguns minutos e retome. Exporte o CSV. | Há um evento `gap` no momento da retomada e nenhuma leitura resume o período suspenso. |
| M6 | Desligar o início elevado sem privilégio | Com a temperatura da CPU e "Iniciar com o Windows" ligados (a tarefa agendada `ChiliChippers` existe), abra o programa sem privilégio de administrador, desmarque "Iniciar com o Windows" e clique em Aplicar. | A linha de status avisa que é preciso abrir como administrador, `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` não ganha o valor `ChiliChippers` e a tarefa continua lá. |
| M7 | Arrastar com o mouse | Abra a espiadinha, segure uma linha e arraste para outra posição. Feche e abra de novo. | A linha acompanha o mouse com fundo destacado, a ordem nova continua depois de reabrir, e um clique sem arrastar fecha a espiadinha. |

## Medição de consumo

O `benchmark.ps1` mede CPU e memória do executável parado na bandeja, com os sensores padrão e com todos os sensores que não exigem driver. Usa a mesma pasta descartável e as mesmas garantias do roteiro de integração.

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\benchmark.ps1
```

Por padrão são 15 segundos de aquecimento e 60 de medição por perfil; `-Seconds` e `-WarmupSeconds` mudam isso. A CPU sai como porcentagem de um núcleo (tempo de processador do processo dividido pela duração). A saída traz o processador, a versão do Windows e a versão do executável, para o resultado poder ser comparado com o do README.

| Data | Máquina | Executável | Padrão | Todos sem driver |
|---|---|---|---|---|
| 18/12/2026 | Windows 10 Pro 22H2 (19045), Xeon E5-2690 v3, 24 processadores lógicos | compilado desta árvore, 648 KB | 0,026% de um núcleo, 9,3 MB de conjunto de trabalho, 1,9 MB privados | 0,104% de um núcleo, 9,4 MB, 2,2 MB |

## Registro de execuções

| Data | Máquina | Executável | Automatizados | Manuais |
|---|---|---|---|---|
| 18/12/2026 | Windows 10 Pro 22H2 (19045), Xeon E5-2690 v3, placa NVIDIA | compilado desta árvore, 0.1.1 | 66 de 66 verificações | Nenhum executado nesta rodada. |
| 18/12/2026 | Windows 10 Pro 22H2 (19045), Xeon E5-2690 v3, placa NVIDIA | compilado desta árvore, 0.1.2 | 66 de 66 verificações | Nenhum executado nesta rodada. |
| 20/12/2026 | Windows 10 Pro 22H2 (19045), Xeon E5-2690 v3, placa NVIDIA | 0.1.2 da página de Releases | Não executados nesta rodada. | M1, M3, M4, M5 e M6 passaram. M2 passou ao reiniciar o computador; saindo da sessão e entrando de novo, o programa subiu mas o ícone não apareceu na bandeja (corrigido depois da 0.1.2, a reconfirmar). |

Ao rodar em outra máquina (Windows 11, placa AMD ou Intel, notebook), acrescente uma linha aqui: é assim que a lista de "testado em" do README deixa de depender de uma máquina só.
