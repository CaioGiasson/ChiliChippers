# Formato do histórico (`history.cclog`), versão 1

O ChiliChippers grava o histórico em um único arquivo binário de tamanho fixo. Este documento descreve o arquivo por inteiro, para que qualquer pessoa ou programa consiga lê-lo sem o ChiliChippers. No fim há um prompt pronto para pedir a uma IA que analise o arquivo.

A implementação de referência está em [crates/cc-logfmt/src/lib.rs](crates/cc-logfmt/src/lib.rs) (sem dependências), e [crates/cc-logfmt/examples/dump.rs](crates/cc-logfmt/examples/dump.rs) é um leitor de poucas linhas.

## Visão geral

Todos os números são little-endian. O arquivo tem três regiões:

| Início | Região | Tamanho | Comportamento |
|---|---|---|---|
| 0 | Cabeçalho | 4096 bytes | Gravado uma vez, na criação |
| 4096 | Catálogo de canais | `catalog_capacity` × 128 bytes | Só cresce |
| `data_offset` | Registros | `record_capacity` × 16 bytes | Circular: o mais novo sobrescreve o mais antigo |

Um **canal** é uma série: um sensor, uma instância (um núcleo, uma unidade de disco), um intervalo e um método de resumo. Um **registro** é um valor de um canal em um instante.

O arquivo nasce com o tamanho final e nunca cresce. Não existe ponteiro de "posição atual" gravado: quem lê descobre a ordem pelo campo `seq` de cada registro.

## Compatibilidade entre versões

- `version_minor` sobe em acréscimos que um leitor mais antigo pode pular: um código novo de sensor ou de unidade, ou um uso para bytes hoje reservados. Um leitor deve aceitar qualquer `version_minor` e tratar código desconhecido como "desconhecido", sem recusar o arquivo.
- `version_major` sobe quando o layout muda. Um leitor deve recusar um `version_major` que não conhece. O ChiliChippers, nesse caso, guarda o arquivo como `history.bad-<número>` e começa outro, sem gravar no original.
- A descrição de cada versão já publicada do formato permanece neste documento.

## Cabeçalho (64 bytes usados, o resto é zero)

| Offset | Tamanho | Campo | Valor |
|---|---|---|---|
| 0 | 8 | `magic` | `43 43 4C 4F 47 00 0D 0A` (`CCLOG\0\r\n`) |
| 8 | 2 | `version_major` | 1. Leitor deve recusar outro valor |
| 10 | 2 | `version_minor` | 0 |
| 12 | 4 | `header_size` | 4096 |
| 16 | 8 | `catalog_offset` | 4096 |
| 24 | 4 | `catalog_entry_size` | 128 |
| 28 | 4 | `catalog_capacity` | Entradas que cabem no catálogo (1024) |
| 32 | 8 | `data_offset` | Onde começam os registros (múltiplo de 4096) |
| 40 | 4 | `record_size` | 16 |
| 44 | 8 | `record_capacity` | Quantos registros cabem |
| 52 | 8 | `created_unix_s` | Criação do arquivo, segundos desde 1970 (UTC) |
| 60 | 4 | `crc32` | CRC-32 dos bytes 0 a 59 |

## Catálogo: uma entrada de 128 bytes por canal

As entradas são gravadas em sequência a partir do offset 4096. A primeira entrada cujo CRC não confere (em geral, 128 bytes zerados) marca o fim do catálogo.

| Offset | Tamanho | Campo | Significado |
|---|---|---|---|
| 0 | 2 | `id` | Número do canal, a partir de 1. É o que os registros citam |
| 2 | 2 | `kind` | Sensor (tabela abaixo). Com o bit `0x8000` ligado, é um canal de alerta daquele sensor |
| 4 | 1 | `unit` | Unidade (tabela abaixo) |
| 5 | 1 | `method` | 0 média, 1 mínimo, 2 máximo. Em canal de alerta: 10 disparou, 11 terminou |
| 6 | 2 | reservado | Zero |
| 8 | 4 | `log_interval_s` | De quantos em quantos segundos o canal grava. 0 em canal de alerta |
| 12 | 4 | `first_seen_unix_s` | Quando o canal apareceu |
| 16 | 16 | `instance_key` | Identificador estável da instância (ver abaixo) |
| 32 | 92 | `label` | Nome legível em UTF-8, terminado em zero |
| 124 | 4 | `crc32` | CRC-32 dos bytes 0 a 123 |

Um canal nunca muda depois de criado. Se o usuário troca o intervalo ou o método de um sensor, nasce um canal novo e o antigo para de receber registros.

### Sensores (`kind`)

| `kind` | Nome no CSV e na configuração | O que mede | Unidade |
|---|---|---|---|
| 1 | `cpu_total` | Uso de CPU, todos os núcleos | % |
| 2 | `cpu_core` | Uso de CPU de um núcleo lógico | % |
| 3 | `cpu_freq` | Frequência média dos núcleos (não mostra turbo) | MHz |
| 4 | `ram_used` | Memória física em uso | MiB |
| 5 | `commit` | Memória comprometida (física + arquivo de paginação) | MiB |
| 6 | `volume_used` | Espaço ocupado de uma unidade fixa | % |
| 7 | `disk_read` | Leitura de uma unidade | MiB/s |
| 8 | `disk_write` | Escrita de uma unidade | MiB/s |
| 9 | `net_up` | Envio, soma das interfaces físicas ativas | bytes/s |
| 10 | `net_down` | Recebimento, soma das interfaces físicas ativas | bytes/s |
| 11 | `gpu_temp` | Temperatura da GPU | °C |
| 12 | `gpu_usage` | Uso da GPU (o motor mais ocupado) | % |
| 13 | `gpu_memory` | Memória dedicada da GPU em uso | MiB |
| 14 | `battery` | Carga da bateria | % |
| 15 | `cpu_temp` | Temperatura da CPU (encapsulamento) | °C |

### Unidades (`unit`)

| `unit` | Unidade |
|---|---|
| 1 | % |
| 2 | MHz |
| 3 | MiB (1 048 576 bytes) |
| 4 | MiB por segundo |
| 5 | bytes por segundo |
| 6 | graus Celsius |

### `instance_key`

Serve para reconhecer a mesma instância entre execuções; para leitura humana, use `label`.

- Sensor de instância única (`cpu_total`, `ram_used`, rede...): 16 bytes zerados.
- `cpu_core`: índice do núcleo como inteiro de 4 bytes, resto zero.
- Unidades de disco: GUID do volume (não muda se a letra mudar).
- GPU: hash do nome da placa nos 8 primeiros bytes, posição entre placas de mesmo nome nos 4 seguintes.
- Canal de alerta: a chave do sensor com os 4 últimos bytes combinados (XOR) com o limite do alerta. Limite diferente gera canal diferente.

## Registro (16 bytes)

| Offset | Tamanho | Campo | Significado |
|---|---|---|---|
| 0 | 4 | `seq` | Contador crescente. 0 significa posição nunca usada |
| 4 | 4 | `ts_unix_s` | Instante, segundos desde 1970 (UTC) |
| 8 | 2 | `channel_id` | `id` do catálogo, ou 0 para evento |
| 10 | 2 | `crc16` | CRC-16 dos bytes 0 a 9 seguidos dos bytes 12 a 15 |
| 12 | 4 | `value` | Número de ponto flutuante de 32 bits (IEEE 754) |

Como ler:

1. Percorra as `record_capacity` posições de 16 bytes a partir de `data_offset`.
2. Ignore as de `seq` igual a 0 e as de CRC errado (uma gravação interrompida por queda de energia fica assim).
3. Ordene o que sobrou por `seq`. Essa é a ordem cronológica de gravação.

Significado de `value`:

- **Canal comum:** o resumo (média, mínimo ou máximo) das leituras do intervalo que terminou em `ts_unix_s`. `NaN` quer dizer que o intervalo passou sem nenhuma leitura.
- **Canal de alerta:** o valor lido no momento em que o alerta disparou ou terminou.
- **Evento (`channel_id` = 0):** um código. 1 o programa iniciou; 2 o programa encerrou normalmente; 3 houve uma lacuna na coleta (suspensão, hibernação); 4 o relógio do sistema foi alterado.

Um início (1) sem um encerramento (2) antes dele indica que o programa foi interrompido à força, por exemplo por falta de energia.

## CRCs

- **CRC-32:** o comum (ISO-HDLC, o mesmo do zip e do PNG). Polinômio refletido `0xEDB88320`, valor inicial `0xFFFFFFFF`, resultado invertido bit a bit.
- **CRC-16:** CCITT-FALSE. Polinômio `0x1021`, valor inicial `0xFFFF`, sem reflexão, sem inversão final.

## CSV

A exportação em CSV (aba Geral, menu da bandeja ou `chilichippers.exe --export-csv arquivo.csv`) traz os mesmos dados, uma linha por registro, do mais antigo ao mais novo:

```
timestamp_utc,unix_s,record,sensor,instance,summary,interval_s,unit,value
2026-12-14T23:26:04Z,1797290764,event,start,,,,,
2026-12-14T23:26:18Z,1797290778,sample,gpu_temp,"NVIDIA GeForce RTX 3050",avg,5,C,39.56
2026-12-14T23:26:04Z,1797290764,alert,cpu_total,"CPU total < 100",alert_raised,0,%,6.282051
```

`record` é `sample`, `alert` ou `event`. Valor vazio em `sample` é o `NaN` do binário. Os horários estão em UTC.

## Prompt para análise por IA

Copie o texto abaixo, anexe o CSV exportado (ou o `.cclog` junto com este documento) e troque a última linha pela sua pergunta.

```
Você vai analisar o histórico de hardware de um computador com Windows, gravado
pelo programa ChiliChippers.

Formato do CSV anexo, uma linha por registro, em ordem cronológica:
- timestamp_utc e unix_s: instante em UTC.
- record: "sample" (medição), "alert" (um alerta disparou ou terminou) ou
  "event" (start = programa iniciou; clean_stop = encerrou normalmente;
  gap = o computador suspendeu ou hibernou; clock_jump = relógio alterado).
- sensor: cpu_total, cpu_core, cpu_freq, ram_used, commit, volume_used,
  disk_read, disk_write, net_up, net_down, gpu_temp, gpu_usage, gpu_memory,
  battery, cpu_temp.
- instance: qual núcleo, unidade de disco ou placa.
- summary: como as leituras do intervalo foram resumidas (avg, min ou max).
  Em alertas: alert_raised ou alert_cleared.
- interval_s: de quantos em quantos segundos aquele sensor é gravado.
- unit: %, MHz, MiB, MiB/s, B/s (bytes por segundo) ou C (graus Celsius).
- value: o valor. Vazio significa que não houve leitura naquele intervalo.

Cuidados:
- Um "start" sem "clean_stop" antes indica desligamento forçado ou queda de
  energia naquele ponto.
- Entre um "gap" e o registro seguinte o computador estava suspenso: não
  interprete a ausência de dados como zero.
- cpu_freq não mostra turbo: o valor fica limitado à frequência nominal.
- Sensores diferentes podem ter intervalos diferentes; alinhe por horário
  antes de correlacionar.

Converta os horários para o fuso de Brasília ao apresentar resultados.

Minha pergunta: [escreva aqui, por exemplo: "em que horários a GPU passou de
80 graus e o que a CPU e a memória estavam fazendo nesses momentos?"]
```
