<p align="center"><img src="logos/logo-4-pimenta-chip-v2.svg" width="140" alt="Logo do ChiliChippers: uma pimenta com pinos de chip"></p>

<h1 align="center">ChiliChippers</h1>

<p align="center"><a href="README.md">English</a> · <b>Português</b></p>

<p align="center"><b>Chill your chips.</b><br>Monitor de hardware para Windows que mora na bandeja, guarda o histórico em um arquivo de tamanho fixo e avisa quando algo esquenta.</p>

<p align="center">
  <img alt="Versão 0.1.2" src="https://img.shields.io/badge/vers%C3%A3o-0.1.2-c0392b">
  <img alt="Windows 10 e 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <img alt="Feito em Rust" src="https://img.shields.io/badge/Rust-Win32%20puro-b7410e">
  <img alt="Executável de 650 KB" src="https://img.shields.io/badge/execut%C3%A1vel-650%20KB-2e7d32">
  <a href="https://github.com/CaioGiasson/ChiliChippers/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/CaioGiasson/ChiliChippers/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="Licença MIT" src="https://img.shields.io/badge/licen%C3%A7a-MIT-555">
</p>

## Download

Um único arquivo. Não tem instalador: baixe, dê dois cliques e ele já está medindo.

<!-- Manter aqui só as 10 versões mais recentes, a mais nova no topo. As anteriores continuam na página de Releases e no CHANGELOG.md. -->

| Versão | Lançamento | Download | Conferência |
|---|---|---|---|
| **0.1.2** | 18/12/2026 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.2/chilichippers.exe) (654 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.2/SHA256SUMS.txt) |
| 0.1.1 | 18/12/2026 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.1/chilichippers.exe) (650 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.1/SHA256SUMS.txt) |
| 0.1.0 | 17/12/2026 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.0/chilichippers.exe) (650 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.0/SHA256SUMS.txt) |

Todas as versões estão na [página de Releases](https://github.com/CaioGiasson/ChiliChippers/releases). O que mudou em cada uma está no [CHANGELOG.md](CHANGELOG.md). As versões seguem o [versionamento semântico](#versionamento).

Na primeira execução o Windows pode mostrar a tela azul "O Windows protegeu o computador". Isso acontece com qualquer programa sem assinatura digital paga. Clique em **Mais informações** e depois em **Executar assim mesmo**. Se preferir não confiar no binário pronto, [compile a sua própria cópia](#como-compilar-a-sua-própria-cópia): o código inteiro está aqui.

### Como conferir o arquivo baixado

Nenhum executável publicado é compilado em computador pessoal: cada versão é compilada pelo GitHub Actions a partir da etiqueta da versão, pelo roteiro em [.github/workflows/release.yml](.github/workflows/release.yml), e publicada junto com um atestado de origem.

Para conferir que o arquivo não foi alterado, compare o resultado deste comando com o conteúdo do `SHA256SUMS.txt` da versão:

```powershell
Get-FileHash .\chilichippers.exe -Algorithm SHA256
```

Para conferir que ele foi mesmo compilado pelo GitHub a partir deste repositório, use o [GitHub CLI](https://cli.github.com):

```powershell
gh attestation verify .\chilichippers.exe --repo CaioGiasson/ChiliChippers
```

### Por que ainda não há assinatura digital, e o plano

O executável não é assinado com um certificado de assinatura de código. É por isso que o SmartScreen avisa na primeira execução, e que a confirmação de administrador, que só aparece se você ligar o sensor de temperatura da CPU, diz "Fornecedor desconhecido".

O que existe hoje no lugar é a soma de verificação e o atestado de origem acima. Eles provam mais do que uma assinatura sobre *de onde o arquivo veio* (este repositório, esta etiqueta, compilado pelo GitHub e não no computador de alguém), mas o Windows não olha para eles, então os avisos continuam.

As opções, conferidas em dezembro de 2026:

| Opção | Custo | O que exige | Situação |
|---|---|---|---|
| [SignPath Foundation](https://signpath.org/terms) | Gratuita para projetos de código aberto | Política de assinatura de código publicada, builds feitos pelo CI, autenticação em dois fatores dos mantenedores e aprovação de cada pedido de assinatura. O certificado traz a SignPath Foundation como fornecedor. | Primeira escolha. Ainda não solicitada. |
| [Azure Artifact Signing](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options) (antigo Trusted Signing) | Cerca de US$ 10 por mês | Validação de identidade pela Microsoft. Para desenvolvedores individuais, só está aberto nos EUA e no Canadá. | Só se essa restrição cair. |
| Certificado OV de uma autoridade certificadora | Cerca de US$ 150 a 300 por ano | Validação de identidade e chave guardada em token físico ou HSM na nuvem. | Alternativa. |

O plano, acompanhado na [issue #5](https://github.com/CaioGiasson/ChiliChippers/issues/5):

1. Publicar a política de assinatura de código do projeto e fazer o pedido à SignPath Foundation.
2. Assinar no [release.yml](.github/workflows/release.yml), entre o build e o atestado, para o atestado cobrir o arquivo já assinado.
3. Dizer neste README e no changelog a partir de qual versão os executáveis são assinados. A partir daí, `Get-AuthenticodeSignature .\chilichippers.exe` responde `Valid`.

A assinatura não faz o aviso do SmartScreen sumir no primeiro dia: a reputação é construída por fornecedor, ao longo de semanas de downloads. O que muda de imediato é que o fornecedor passa a ter nome e que a reputação passa de uma versão para a seguinte, em vez de começar do zero a cada arquivo novo.

## Próximos passos
O que está planejado. Cada item tem uma [issue](https://github.com/CaioGiasson/ChiliChippers/issues) pública, onde ficam o andamento e a discussão:

- **Versão para macOS** ([#11](https://github.com/CaioGiasson/ChiliChippers/issues/11))
- **Versão para Linux** ([#12](https://github.com/CaioGiasson/ChiliChippers/issues/12))
- **Executável assinado** ([#5](https://github.com/CaioGiasson/ChiliChippers/issues/5))
- **Windows 11 testado, com o resultado registrado** ([#6](https://github.com/CaioGiasson/ChiliChippers/issues/6))
- **Temperatura da CPU em processadores AMD** ([#7](https://github.com/CaioGiasson/ChiliChippers/issues/7))
- **Sensores validados em placas AMD e Intel e em notebooks** ([#8](https://github.com/CaioGiasson/ChiliChippers/issues/8))
- **Gráfico do histórico dentro do programa** ([#9](https://github.com/CaioGiasson/ChiliChippers/issues/9))
- **Mais regras de alerta** ([#10](https://github.com/CaioGiasson/ChiliChippers/issues/10))

Para macOS e Linux, parte do caminho já está pronta. O formato do histórico, os alertas e a configuração não dependem do Windows (`crates/cc-logfmt` e `crates/cc-core`), e a leitura dos sensores está isolada em `crates/cc-platform`. O que falta é reescrever, para cada sistema, essa leitura de sensores e a interface (bandeja, janela de configurações, espiadinha e aviso de alerta), que hoje usa a API do Windows direto, em `crates/chilichippers`.

## Em resumo

| | |
|---|---|
| **Leve** | Cerca de 9 MB de memória e 0,03% de um núcleo de CPU com a configuração padrão. |
| **Sem instalação** | Um `.exe` de 650 KB, sem instalador e sem pedir administrador. |
| **Histórico que não cresce** | O arquivo nasce com o tamanho que você escolheu; quando enche, o mais antigo dá lugar ao mais novo. |
| **Auditável** | Licença MIT, três dependências, formato de arquivo documentado, nenhum envio de dados. |

<p align="center">
  <img src="docs/img/demo.pt-BR.gif" width="600" alt="Demonstração animada: a janela de configurações na primeira execução, a aba Sensores, um alerta sendo configurado, o aviso de alerta, a aba Espiadinha e a espiadinha">
</p>

<p align="center"><sub>Seis telas capturadas do programa rodando, 3 segundos cada: primeira execução, sensores, configuração de um alerta, o alerta disparando, as opções da espiadinha e a espiadinha.</sub></p>

<p align="center">
  <img src="docs/img/sensores.png" width="520" alt="Janela de configurações, aba Sensores: uma linha por sensor, com intervalo de leitura, intervalo de gravação, resumo e a opção de espiar">
</p>

<p align="center">
  <img src="docs/img/espiadinha.png" alt="Espiadinha: painel preto com fonte de terminal mostrando CPU, memória da GPU, temperatura da GPU, uso da GPU e RAM">
  &nbsp;&nbsp;&nbsp;
  <img src="docs/img/alerta.png" alt="Aviso de alerta: painel vermelho perto da bandeja listando os alertas ativos">
</p>

<p align="center"><sub>À esquerda, a espiadinha. À direita, o aviso de alerta. A interface existe em português e em inglês.</sub></p>

## O que ele faz

| Recurso | Como funciona |
|---|---|
| **Histórico rotativo** | Grava as medições em um arquivo de tamanho máximo que você escolhe (padrão 100 MB). Quando enche, os valores mais antigos dão lugar aos novos. A tela mostra quantos dias cabem com os sensores que você ligou. |
| **Duas velocidades por sensor** | "Ler a cada" é de quanto em quanto tempo o valor é medido. "Gravar a cada" é de quanto em quanto tempo vai para o histórico, resumido por média, mínimo ou máximo. Exemplo: ler a cada 5 s e gravar a cada 60 s com média faz 12 medições por minuto e grava uma, a média das 12. |
| **Alertas** | Você escolhe o sensor, o valor que dispara e o valor que dispensa. Ao disparar, toca um som uma vez e aparece um aviso perto da bandeja, sem tirar o teclado do que você está fazendo. |
| **Espiadinha** | Um atalho de teclado mostra um painel preto com os valores atuais; o mesmo atalho esconde. Você escolhe quais sensores aparecem, o canto da tela, o monitor e o tamanho da fonte. |
| **Exportação** | CSV (abre no Excel) ou cópia do arquivo binário, cujo formato está documentado em [LOG_FORMAT.md](LOG_FORMAT.md), junto com um prompt pronto para pedir a uma IA que analise o histórico. |

### Sensores

| Sensor | Ligado por padrão |
|---|---|
| Carga da bateria | não |
| Espaço em disco usado (cada unidade) | sim |
| Frequência da CPU | não |
| Leitura e escrita de disco (cada unidade) | não |
| Memória - Comprometida (RAM mais arquivo de paginação prometidos aos programas) | sim |
| Memória - Em uso (RAM física) | sim |
| Memória da GPU em uso | não |
| Temperatura da CPU (exige o driver PawnIO, [veja abaixo](#temperatura-da-cpu)) | não |
| Temperatura da GPU | sim |
| Upload e download de rede | não |
| Uso de CPU (cada núcleo) | não |
| Uso de CPU (total) | sim |
| Uso da GPU | não |

Os números de GPU vêm do próprio Windows (os mesmos do Gerenciador de Tarefas), então valem para NVIDIA, AMD e Intel sem instalar nada do fabricante.

## Como usar

1. Baixe o `chilichippers.exe` da [tabela acima](#download) e guarde em uma pasta sua, por exemplo `Documentos\ChiliChippers`.
2. Dê dois cliques. A janela de configurações abre e o programa já está gravando com os padrões.
3. Se quiser que ele inicie junto com o Windows, marque a opção no topo da aba **Geral** e clique em **Aplicar**.
4. Feche a janela. O programa continua na bandeja: procure o ícone da pimenta perto do relógio (pode estar atrás da setinha **^**).

### No dia a dia

- **Executar o programa** abre a janela de configurações. Quando é o Windows que o inicia no login, ele vai direto para a bandeja.
- **Dois cliques** no ícone da bandeja também abrem as configurações.
- **Botão direito** no ícone: Configurações, Espiar os valores atuais, Exportar histórico, Sair.
- Nada muda antes de você clicar em **Aplicar**.

### Configurar um alerta

Na aba **Alertas**, cada linha é um alerta:

1. Escolha o sensor.
2. Escolha "passar de" ou "cair abaixo de".
3. Em **Alertar em**, o valor que dispara. Em **Dispensar em**, o valor que encerra o alerta.
4. Em **Leituras**, quantas medições seguidas além do limite são necessárias (padrão 3), para um pico isolado não alertar.

Deixe **Dispensar em** um pouco abaixo de **Alertar em** (ou um pouco acima, nos alertas de "cair abaixo de"). Exemplo: alertar quando a temperatura da GPU passar de 90, dispensar quando baixar de 80. Com os dois valores iguais, uma temperatura oscilando entre 89 e 91 dispararia o alerta sem parar.

Os valores usam a unidade mostrada na linha: %, °C, MHz, MiB (memória), MiB/s (disco) ou B/s (rede, em bytes por segundo).

### Configurar a espiadinha

Na aba **Espiadinha**, clique no campo do atalho e pressione a combinação desejada (por exemplo Ctrl+Alt+P). Escolha canto, monitor e tamanho da fonte, e use **Testar** para ver o resultado na hora. Os sensores que aparecem são os marcados na coluna **Espiar** da aba **Sensores**.

As linhas vêm em ordem alfabética. Para mudar, segure uma linha da própria espiadinha com o mouse e arraste para cima ou para baixo: a ordem fica gravada. Um clique sem arrastar fecha a espiadinha, e o botão **Ordem alfabética** da aba desfaz a ordem escolhida.

### Temperatura da CPU

É o único sensor que não funciona sozinho. O Windows só entrega a temperatura do processador a um driver instalado no núcleo do sistema, e o ChiliChippers não tem um driver próprio (isso exige uma empresa e um certificado pago). Ele usa o [PawnIO](https://pawnio.eu), um driver de código aberto mantido por outra pessoa, o mesmo usado pelo LibreHardwareMonitor e pelo FanControl.

Por isso o sensor vem desligado. Ao marcá-lo e clicar em **Aplicar**:

1. Aparece um aviso explicando o que muda. Se você responder **Não**, nada é alterado.
2. Se o PawnIO ainda não estiver instalado, o programa pergunta como instalar: **Sim** faz o ChiliChippers baixar o instalador oficial (versão 2.2.0, do GitHub do autor), conferir o arquivo e abri-lo; **Não** abre pawnio.eu para você instalar por conta própria. Depois de instalar, clique em **Aplicar** de novo.
3. O programa pede para reiniciar como administrador.

O que você precisa saber antes de aceitar:

- O driver roda no núcleo do Windows e é instalado com permissão de administrador.
- Com o sensor ligado, o ChiliChippers roda como administrador e o Windows pede confirmação ao abri-lo. Com "Iniciar com o Windows" marcado, ele usa uma tarefa agendada para iniciar sem perguntar a cada login.
- Depois de instalado, o driver pode ser usado por qualquer programa que rode como administrador, inclusive para alterar limites de potência do processador. O ChiliChippers só lê três registradores de temperatura.
- Jogos com anti-cheat já bloquearam o PawnIO: em 2025 o FACEIT afirmou que o certificado do driver também assinava programas de trapaça. O autor declarou o problema resolvido em 2026, sem confirmação independente.
- Só processadores Intel são lidos nesta versão.

Para voltar atrás, desmarque o sensor e clique em **Aplicar**. O PawnIO sai por "Aplicativos e recursos" do Windows.

### Onde ficam os dados

Por padrão em `%APPDATA%\ChiliChippers` (cole isso na barra de endereço do Explorador de Arquivos):

- `chilichippers.toml`: as configurações, em texto.
- `history.cclog`: o histórico.

Na aba **Geral** você pode trocar para uma pasta sua ou para o modo portátil, em que os dois arquivos ficam ao lado do `.exe` (útil em pendrive).

### Exportar o histórico

Na aba **Geral**, escolha o período do CSV nos dois campos de data e clique em **Exportar histórico em CSV**. O período sugerido é a última semana. Cada data tem uma caixa de marcar: desmarcada, aquele lado fica em aberto (as duas desmarcadas exportam tudo). Os dias são os do relógio do computador e entram inteiros, do primeiro ao último. A linha de status mostra quantos registros foram escritos. A cópia do arquivo binário leva sempre o histórico inteiro.

### Exportar pela linha de comando

```powershell
.\chilichippers.exe --export-csv historico.csv
```

```powershell
.\chilichippers.exe --export-csv dezembro.csv --from 2026-12-01 --to 2026-12-31
```

`--from` e `--to` são opcionais e aceitam uma data `AAAA-MM-DD`, no horário do computador; sem eles, sai o histórico inteiro. Funciona com o programa rodando ou não. O código de saída é 0 quando o arquivo foi escrito e 1 quando o histórico não pôde ser lido, o destino não pôde ser criado ou o período é inválido.

### Quando o histórico não pode ser gravado

O histórico é a razão de o programa existir, então uma falha de gravação nunca interrompe a medição e nunca passa em silêncio. Enquanto houver algo errado, a dica do ícone na bandeja (pare o mouse sobre a pimenta) mostra **"ChiliChippers: não foi possível gravar o histórico"** no lugar do slogan.

| Situação | O que acontece | O que se perde | Quando volta |
|---|---|---|---|
| O arquivo não abre nem pode ser criado ao iniciar (preso por outro programa, sem permissão, pasta inexistente) | O programa roda sem histórico. Alertas e espiadinha continuam funcionando. | Tudo o que for medido enquanto durar. O arquivo existente não é tocado. | Na próxima vez que o programa iniciar, ou quando você clicar em **Aplicar**. |
| O arquivo existe mas não é um histórico legível (cabeçalho danificado, ou criado por uma versão incompatível) | Ele é guardado com o nome `history.bad-<número>` e um histórico novo, vazio, é criado. | Nada é apagado: o arquivo antigo continua na pasta. | Na hora. |
| Uma gravação falha com o programa rodando (pendrive removido no modo portátil, por exemplo) | Aquela gravação é pulada e a dica da bandeja mostra o aviso. | Só os valores daquela gravação. | Sozinho: cada gravação seguinte tenta de novo, e a dica volta ao normal quando uma dá certo. |
| O disco está cheio | Nada: o arquivo é criado já no tamanho total e nunca cresce. Disco cheio só impede criar o arquivo (a primeira linha) ou redimensioná-lo, e aí o **Aplicar** responde "Não foi possível salvar". | Nada do que já estava gravado. | Depois de liberar espaço, clique em **Aplicar** de novo. |
| Queda de energia ou desligamento forçado | Os valores gravados são entregues ao Windows na hora e forçados para o disco a cada 5 minutos (`flush_interval_s` no `chilichippers.toml`). | Até esses últimos minutos, mais no máximo um registro escrito pela metade, descartado na leitura. | Na próxima inicialização. |

Para investigar depois, exporte o CSV e olhe as linhas `event`: toda execução começa com `start` e termina com `clean_stop`, então um `start` que não vem depois de um `clean_stop` marca uma execução interrompida, e `gap` marca um trecho sem leituras: o computador ficou suspenso, ou o relógio foi adiantado em mais de 5 segundos, o que o programa não consegue distinguir de uma suspensão.

## Decisões técnicas

As escolhas que deram forma ao programa, cada uma com o motivo e, quando existe, o preço pago por ela. O registro completo dos requisitos e das alternativas consideradas está em [docs/refinement](docs/refinement).

- **Win32 direto, sem framework de interface.** Bandeja, janela com abas, atalho global e painéis sobrepostos são chamadas à API do Windows. É isso que mantém o executável em 650 KB e a memória em 9 MB. O preço: cada controle é posicionado à mão, e a interface terá de ser reescrita para outro sistema operacional.
- **Formato de histórico próprio, binário e circular.** Registros de 16 bytes em um arquivo de tamanho fixo, cada um com CRC. Uma queda de energia no meio de uma gravação estraga no máximo um registro, que o leitor descarta. Não existe ponteiro de "posição atual" para corromper: a ordem vem de um contador em cada registro. Um banco de dados ou um log de texto que só cresce dariam menos trabalho, mas nenhum dos dois entrega um arquivo com limite rígido de tamanho que sobrevive a uma queda de energia sem etapa de reparo. O preço: o formato precisa de documentação e de leitor próprios ([LOG_FORMAT.md](LOG_FORMAT.md)), e o tamanho inteiro é reservado no disco desde a primeira execução.
- **GPU sem biblioteca de fabricante.** Temperatura, uso e memória saem do kernel gráfico do Windows (D3DKMT), o mesmo caminho do Gerenciador de Tarefas. Um código só para NVIDIA, AMD e Intel, sem administrador.
- **Custo medido, não estimado.** Cada sensor teve o consumo medido isoladamente no executável final. Duas otimizações saíram daí: a GPU só consulta os motores que já trabalharam, e a rede consulta só as interfaces físicas em vez de varrer a tabela inteira (de 1,7 ms para 0,08 ms por leitura).
- **Alertas com histerese e sustentação.** Um valor para disparar, outro para dispensar e um número mínimo de leituras seguidas, para um pico isolado ou um valor oscilando no limite não virarem uma fila de avisos.
- **Um núcleo que não conhece o sistema operacional.** O formato do arquivo (`cc-logfmt`) e o resumo das leituras, os alertas e a configuração (`cc-core`) não sabem que o Windows existe. Tudo o que lê sensores está em um único crate, que seria trocado para Linux ou macOS. É também o que deixa a maior parte dos testes automatizados exercitar só a lógica, sem janela e sem sensor.
- **Leituras agendadas por um relógio monotônico.** A próxima leitura é agendada por um relógio que nunca anda para trás; o relógio de parede só carimba o que é gravado. Mudança de horário de verão, de fuso ou um acerto de relógio não pulam nem repetem leitura. Comparar os dois relógios a cada despertar é também como o programa percebe que o computador ficou suspenso (ele registra um `gap` e não faz média de leituras de antes e depois) ou que o relógio foi alterado: um ajuste pequeno, ou qualquer ajuste para trás, é registrado como `clock_jump`; um avanço de mais de 5 segundos é igual a uma suspensão e é registrado como `gap`.
- **Driver de terceiros só com consentimento.** O único sensor que depende de um driver de kernel vem desligado, explica os riscos antes de ligar, baixa o instalador para uma pasta criada para aquele download, confere o SHA-256 e mantém o arquivo travado desde a conferência até o Windows iniciá-lo, para outro programa não poder trocá-lo no meio do caminho.
- **Todo bloco `unsafe` justificado.** Chamar a API do Windows exige `unsafe`; cada bloco tem um comentário `SAFETY` com a condição que o torna correto, e o clippy recusa bloco sem ele.
- **Verificação e publicação automáticas.** Cada mudança passa por clippy, pelos testes e pelo roteiro de integração no GitHub Actions, e cada versão é compilada lá, com atestado de origem.
- **Testado em três níveis.** 87 testes automatizados no código: 86 rodam com `cargo test`, e um, que baixa um arquivo da internet, só roda a pedido. Nove dos 86 alimentam o leitor do histórico e o da configuração com arquivos estragados e valores fora dos limites, produzidos por um gerador de semente fixa. Além disso, [um roteiro dirige o executável real](tests/windows/README.md) por 16 cenários e 72 verificações, da primeira execução a um histórico que não pode ser aberto.

### Como o código está organizado

| Pasta | Conteúdo |
|---|---|
| `crates/cc-logfmt` | O formato do arquivo de histórico. Não depende de nada. |
| `crates/cc-core` | Sensores, resumo das leituras, alertas, configuração, exportação. Não depende do Windows. |
| `crates/cc-platform` | Tudo o que fala com o Windows para ler sensores. |
| `crates/chilichippers` | O programa: bandeja, janela de configurações, aviso de alerta, espiadinha. |
| `third_party/pawnio` | O módulo do PawnIO embutido no executável, com origem, licença e SHA-256. |
| `tests/windows` | O roteiro de integração que dirige o executável real, o roteiro de medição de consumo e os procedimentos de teste manual. |
| `.github/workflows` | A verificação automática (clippy, testes, build, roteiro de integração) e a publicação das versões. |
| `docs/refinement` | O refinamento do produto: requisitos, decisões técnicas e plano de entrega. |
| `assets`, `logos` | O ícone, o logo e as regras da marca. |

Dependências externas: `windows-sys` (as declarações das funções do Windows, mantidas pela Microsoft), `serde` e `toml` (leitura do arquivo de configuração).

O ChiliChippers não envia nada para lugar nenhum. O único acesso à rede é baixar o instalador do PawnIO, e só quando você pede isso depois do aviso da temperatura da CPU; o código está em [crates/chilichippers/src/driver.rs](crates/chilichippers/src/driver.rs).

### Consumo medido

Medido em 18/12/2026 pelo [tests/windows/benchmark.ps1](tests/windows/benchmark.ps1), em um Xeon E5-2690 v3 (24 processadores lógicos) com Windows 10 22H2. O programa fica 15 segundos na bandeja e depois é medido por 60 segundos:

| Configuração | CPU (de um núcleo) | Conjunto de trabalho | Memória privada |
|---|---|---|---|
| Padrão (5 sensores, leitura a cada 5 s) | 0,03% | 9,3 MB | 1,9 MB |
| Todos os 14 sensores que não exigem driver, leitura a cada 5 s | 0,10% | 9,4 MB | 2,2 MB |

O número de CPU é o tempo de processador que o processo usou dividido pela duração, então é uma fração de um núcleo, não da máquina inteira. O conjunto de trabalho é o que o processo ocupa na RAM, incluindo bibliotecas do Windows que ele divide com outros programas; a memória privada é o que pertence só a este processo.

Para repetir a medição na sua máquina (o roteiro imprime o processador e a versão do Windows junto dos números, e nunca toca nas suas configurações nem no início com o Windows):

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\benchmark.ps1
```
## Como compilar a sua própria cópia

Você não precisa saber programar. São três instalações e um comando. Reserve uns 20 minutos, a maior parte esperando downloads.

**1. Abra o PowerShell.** Aperte a tecla Windows, digite `powershell` e pressione Enter.

**2. Instale as ferramentas de compilação da Microsoft** (são gratuitas; o download tem alguns GB):

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"
```

**3. Instale o Rust**, a linguagem em que o programa é escrito:

```powershell
winget install Rustlang.Rustup
```

**4. Feche o PowerShell e abra de novo**, para ele enxergar o que foi instalado.

**5. Baixe o código.** Nesta página, clique no botão verde **Code** e em **Download ZIP**. Extraia o arquivo e entre na pasta, trocando o caminho pelo lugar onde você a extraiu:

```powershell
cd C:\caminho\para\ChiliChippers
```

**6. Compile:**

```powershell
cargo build --release
```

Na primeira vez o Rust baixa algumas bibliotecas pequenas e a compilação leva cerca de um minuto. Ao terminar aparece uma linha começando com `Finished`.

**7. O programa está em `target\release\chilichippers.exe`.** Copie para onde quiser.

Se algo der errado:

- *"cargo não é reconhecido"*: você pulou o passo 4, ou a instalação do Rust falhou. Rode `rustc --version` para conferir.
- *"linker `link.exe` not found"*: as ferramentas do passo 2 não foram instaladas por completo. Rode o comando do passo 2 de novo.
- *Aviso "rc.exe not found"*: o programa compila e funciona, só fica sem ícone no Explorador de Arquivos.

Para rodar os testes automatizados (86 testes, cerca de 20 segundos depois da compilação):

```powershell
cargo test --workspace
```

Um teste a mais confere o caminho de baixar e conferir contra um arquivo real no GitHub (84 KB). Ele é pulado por padrão, para os testes nunca dependerem de internet:

```powershell
cargo test -p chilichippers -- --ignored
```

Para dirigir o executável que você acabou de compilar pelos cenários de integração (cerca de um minuto; trabalha em uma pasta temporária e não toca nas suas configurações nem no início com o Windows):

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\integration.ps1
```

## Versionamento

As versões seguem o [versionamento semântico](https://semver.org/lang/pt-BR/), no formato `MAIOR.MENOR.CORREÇÃO`:

- **CORREÇÃO** sobe quando só há correções.
- **MENOR** sobe quando entra funcionalidade nova sem quebrar o que existe.
- **MAIOR** sobe quando uma mudança impede uma versão nova de ler a configuração ou o histórico de uma anterior.

Enquanto a versão começar com `0.`, o programa está em desenvolvimento inicial e uma versão MENOR pode trazer mudanças incompatíveis.

Cada versão tem uma etiqueta no Git (`v0.1.0`), um [Release](https://github.com/CaioGiasson/ChiliChippers/releases) com o executável compilado pelo GitHub Actions e o SHA-256, e uma entrada no [CHANGELOG.md](CHANGELOG.md).

### Compatibilidade de configuração e histórico

Os dois arquivos têm um número de versão próprio, separado do número do programa: `schema_version` no `chilichippers.toml` e `version_major.version_minor` no cabeçalho do `history.cclog`. Os dois estão na primeira versão (`1` e `1.0`), então nenhuma conversão foi necessária até agora e não existe código de conversão. Estas são as regras que o programa segue hoje e que as próximas versões vão manter.

**Configuração (`chilichippers.toml`)**

- **Opção nova não muda o esquema.** Ela chega como chave opcional, com valor padrão. Um arquivo escrito por uma versão mais antiga funciona em uma mais nova (chave ausente recebe o padrão), e um arquivo escrito por uma versão mais nova funciona em uma mais antiga (chave desconhecida é ignorada). Uma ressalva: o **Aplicar** reescreve o arquivo com as chaves que aquela versão conhece, então voltar para uma versão antiga e clicar em **Aplicar** descarta as opções mais novas.
- **Mudança que remove uma chave ou altera o significado dela sobe o `schema_version`**, e com ele a versão MAIOR do programa. A versão que faz a mudança converte o arquivo na primeira execução e guarda o original ao lado, como `chilichippers.toml.v<número antigo>`.
- **Um programa mais antigo que encontra um `schema_version` mais novo não tenta adivinhar.** Ele roda com os padrões, avisa na dica da bandeja e não mexe no arquivo, exatamente como faz com um arquivo que não consegue ler. O arquivo só é substituído se você clicar em **Aplicar**, e nesse caso o arquivo mais novo é antes guardado ao lado como `chilichippers.toml.v<número>`.

**Histórico (`history.cclog`)**

- **`version_minor` sobe em acréscimos que um leitor mais antigo pode pular**: um código novo de sensor ou de unidade, ou um uso para bytes hoje reservados. Um programa mais antigo continua lendo e gravando o arquivo, e mostra como `unknown` no CSV o sensor que não conhece.
- **`version_major` sobe quando o layout muda.** Um programa nunca grava em um arquivo de versão maior que ele não conhece: guarda o arquivo como `history.bad-<número>` e começa um histórico novo, então nada é destruído por instalar uma versão mais antiga ou mais nova por engano.
- **A versão que sobe o `version_major` traz a conversão** do formato anterior, e a descrição de todo formato já publicado continua em [LOG_FORMAT.md](LOG_FORMAT.md).
- **Redimensionar não é mudança de formato.** Mudar o tamanho mantém os registros mais novos que couberem, no mesmo formato.
- **A exportação CSV é a cópia de longo prazo.** As colunas estão documentadas em [LOG_FORMAT.md](LOG_FORMAT.md); coluna nova só entra no fim.

## Limitações conhecidas

- **Temperatura da CPU** depende do driver PawnIO e de administrador ([seção acima](#temperatura-da-cpu)), e só lê processadores Intel ([#7](https://github.com/CaioGiasson/ChiliChippers/issues/7)). Testada em um Xeon E5-2690 v3.
- **Rotação de ventoinhas** não é medida.
- **Temperatura da GPU** depende de o driver da placa informá-la ao Windows (drivers de 2018 em diante, Windows 10 versão 1803 ou mais novo). Se a placa não informa, o sensor simplesmente não aparece.
- **Frequência da CPU** não mostra turbo: o valor para na frequência nominal.
- **O executável não tem assinatura digital**, por isso o aviso do SmartScreen na primeira execução. O plano está [acima](#por-que-ainda-não-há-assinatura-digital-e-o-plano).
- Testado em Windows 10 com placa NVIDIA. Windows 11, placas AMD e Intel, notebooks (bateria) e telas com escala acima de 100% usam os mesmos caminhos de código, mas ainda não foram testados ([#6](https://github.com/CaioGiasson/ChiliChippers/issues/6), [#8](https://github.com/CaioGiasson/ChiliChippers/issues/8)). As máquinas e os cenários testados ficam registrados em [tests/windows/README.md](tests/windows/README.md).
- São 8 linhas de alerta na tela. Mais do que isso, só editando o `chilichippers.toml` (as regras extras são preservadas; [#10](https://github.com/CaioGiasson/ChiliChippers/issues/10)).

## Licença

[MIT](LICENSE). O executável embute um arquivo de terceiros, o módulo do PawnIO em `third_party/pawnio`, que tem licença própria (LGPL-2.1-or-later): os detalhes estão em [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), que acompanha cada versão publicada. O nome e o logo seguem as regras de [logos/BRAND.md](logos/BRAND.md).
