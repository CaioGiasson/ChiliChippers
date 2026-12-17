# TRD-fast: ChiliChippers, Fatia 1

Status: PROPOSTA de desenho. Greenfield, nenhum código existe. Tudo abaixo é proposta, salvo o que está marcado "Verificado" com URL (lido em 2026-12-12). "A verificar" significa não confirmado em fonte primária. Nenhuma medição de RAM, CPU ou tamanho de exe foi feita.

Versões de crates foram lidas da API do crates.io por um resumidor automático; confirmar no `Cargo.lock` ao criar o projeto.

## 1. Arquitetura (proposta)

### Workspace

| Crate | Conteúdo | Depende de SO |
|---|---|---|
| `cc-logfmt` | Formato do log: header, catálogo, registro, leitura e escrita do ring, CRC. Reutilizável pelo exportador futuro e por terceiros. | Não (só `std`) |
| `cc-core` | Trait de sensor, agendador, sumarizador, modelo de config, i18n. | Não |
| `cc-platform` | Trait `Platform` e implementação `windows` (fontes de sensores, paths, autostart, instância única). `linux` e `macos` entram depois como módulos irmãos com `#[cfg(target_os)]`. | Sim |
| `chilichippers` (bin) | Bandeja, menu, janela de config, loop de mensagens, ligação entre os crates. | Sim (UI Win32) |

### Threads

- **Thread de UI (main):** loop `GetMessageW`, bloqueia sem consumir CPU. É dona do ícone de bandeja, do menu e da janela de config. A janela é criada sob demanda e destruída ao fechar.
- **Thread de amostragem:** bloqueia em `WaitForMultipleObjects([timer, control_event], INFINITE)`. Sem busy loop e sem `Sleep` em laço.
- **UI para amostragem:** `std::sync::mpsc` com `ConfigChanged` e `Shutdown`, mais `SetEvent(control_event)`.
- **Amostragem para UI:** nada na fatia 1. O último valor de cada canal fica num snapshot compartilhado (`Mutex<Vec<f32>>`), já pensando em espiadinha e alertas.

### Agendador (um timer só)

- Um waitable timer one-shot criado com `CreateWaitableTimerExW` (flags 0) e rearmado com `SetWaitableTimerEx`, due time relativo negativo em unidades de 100 ns.
- A cada despertar: executa as fontes vencidas, alimenta os acumuladores, grava os canais cujo intervalo de log venceu, calcula o próximo vencimento como o mínimo entre todos e rearma.
- Vencimentos seguem uma grade fixa (`t0 + n*intervalo`, alinhada a segundo inteiro), não `agora + intervalo`. Evita deriva e agrupa sensores no mesmo despertar.
- `TolerableDelay` (ms) deixa o SO coalescer despertares. Valor proposto: 100 ms, a calibrar.
- Em suspensão e retomada, ou salto de relógio (delta de relógio de parede incompatível com o esperado): descartar o delta dos sensores de taxa e gravar um registro de evento.

Verificado:
- `CreateWaitableTimerExW`, flags `MANUAL_RESET` e `HIGH_RESOLUTION` (este último 1803+): https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw
- `SetWaitableTimerEx`: `lpDueTime` negativo é relativo, em 100 ns; `TolerableDelay` em ms; no Windows 8+ o tempo relativo não conta período em baixo consumo: https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-setwaitabletimerex

### Interface de sensor e fronteira de SO (esboço, não é assinatura final)

Uma chamada de SO costuma render vários valores (por exemplo, todos os núcleos). Por isso há dois níveis: `Source` (uma coleta) e `Channel` (uma série logável).

```rust
pub enum Privilege { User, Elevated, KernelDriver }      // fatia 1 só usa User
pub enum Availability { Ready, NeedsElevation, Unsupported }
pub enum Unit { Percent, Mhz, MiB, MiBPerSec, BytesPerSec }

pub struct ChannelKey { kind: SensorKind, instance: [u8; 16] } // id estável: índice do núcleo, GUID da interface, id do volume
pub struct ChannelInfo { key: ChannelKey, unit: Unit, label: String }

pub trait Source: Send {
    fn kind(&self) -> SourceKind;
    fn privilege(&self) -> Privilege;
    fn availability(&self) -> Availability;
    fn discover(&mut self) -> Vec<ChannelInfo>;          // re-chamado em mudança de topologia
    fn sample(&mut self, out: &mut dyn FnMut(&ChannelKey, f32)) -> Result<(), SourceError>;
}

pub trait Platform {
    fn sources(&self) -> Vec<Box<dyn Source>>;
    fn data_dirs(&self) -> DataDirs;
    fn set_autostart(&self, on: bool) -> Result<(), PlatformError>;
    fn single_instance(&self) -> Result<InstanceGuard, AlreadyRunning>;
}
```

- **Sumarizador por canal:** `{sum, count, min, max}`. No tick de log emite média, mínimo ou máximo e zera.
- **Sensores de taxa (CPU, disco, rede):** guardam o contador anterior. A primeira amostra, ou uma amostra com contador menor que o anterior, não gera valor.
- **Ganchos para fatias futuras:** `Privilege` e `Availability` (driver, UAC), um observador `on_inspect(channel, value)` no agendador (alertas com histerese), o snapshot compartilhado (espiadinha), `RegisterHotKey` no loop de UI (a verificar) e `cc-logfmt` como leitor (exportação).

## 2. Fonte de cada sensor no Windows

Nenhuma das APIs abaixo documenta exigência de admin, exceto onde indicado. Confirmar todas num spike com usuário padrão.

| Sensor | API proposta | Custo relativo | Admin | Situação |
|---|---|---|---|---|
| CPU total % | `GetSystemTimes`; `busy = 1 - Δidle/(Δkernel+Δuser)` | 1 chamada, sem alocação | Não | Verificado: o tempo de kernel inclui o ocioso; com mais de 64 processadores soma só o grupo primário da thread. |
| CPU por núcleo % | `NtQuerySystemInformation(SystemProcessorPerformanceInformation)`, array com `IdleTime`, `KernelTime`, `UserTime` por processador | 1 chamada, buffer reutilizado | Não (a verificar) | Struct verificada. A Microsoft avisa que a função pode mudar e pede link dinâmico via `GetProcAddress`. Se `KernelTime` inclui ocioso nesta struct: a verificar. Mais de 64 processadores: a verificar. |
| Frequência (MHz) | `CallNtPowerInformation(ProcessorInformation)`, um `PROCESSOR_POWER_INFORMATION` por processador, campo `CurrentMhz` | 1 chamada | A verificar (a doc não cita privilégio) | Verificado: struct e semântica ("máximo especificado vezes throttle atual"); a struct não está em header público. Risco: pode não refletir turbo. |
| RAM em uso | `GetPerformanceInfo`: `(PhysicalTotal - PhysicalAvailable) * PageSize` | 1 chamada, compartilhada com commit | Não | Verificado: campos em páginas. `GlobalMemoryStatusEx` é equivalente para RAM física. |
| Commit | `GetPerformanceInfo`: `CommitTotal` e `CommitLimit` vezes `PageSize` | mesma chamada | Não | Verificado. `MEMORYSTATUSEX.ullTotalPageFile` é limitado pelo processo; a doc manda usar `GetPerformanceInfo` para o valor do sistema. |
| Uso real do pagefile | Não definido | n/d | n/d | Não apurado. Candidatos: `NtQuerySystemInformation(SystemPageFileInformation)` ou PDH `\Paging File(_Total)\% Usage`. |
| Espaço por volume | `GetDiskFreeSpaceExW`: `lpTotalNumberOfBytes - lpTotalNumberOfFreeBytes` | 1 chamada por volume | Não (exige `FILE_LIST_DIRECTORY` no diretório) | Verificado. Com cota por usuário, o total reflete a cota. |
| Disco leitura e escrita MB/s | `DeviceIoControl(IOCTL_DISK_PERFORMANCE)`, delta de `BytesRead` e `BytesWritten` | 1 IOCTL por volume, handle mantido aberto | Não apurado | Struct verificada. A doc não diz se aceita handle de volume (`\\.\C:`) com acesso 0 sem admin. Diz que o IOCTL "habilita" contadores. Exige spike. Plano B: PDH `\LogicalDisk(*)\Disk Read Bytes/sec`. |
| Rede upload e download | `GetIfTable2`, delta de `InOctets` e `OutOctets` (`ULONG64`), depois `FreeMibTable` | 1 chamada, aloca a tabela inteira a cada vez | Não (a verificar) | Verificado. Identidade por `InterfaceGuid` ou `InterfaceLuid`; `InterfaceIndex` não é persistente. Filtrar por `HardwareInterface`, `Type` e `OperStatus` para não contar em dobro interfaces de filtro. Alternativa por linha: `GetIfEntry2` (a verificar). |

Enumeração de volumes e id estável: `GetLogicalDrives`, `GetDriveTypeW` e `GetVolumeNameForVolumeMountPointW`, todos a verificar. `GetVolumeInformationW` devolve o serial atribuído na formatação (verificado). Proposta: só volumes fixos por padrão.

URLs verificadas:
- https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getsystemtimes
- https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation
- https://learn.microsoft.com/en-us/windows/win32/api/powerbase/nf-powerbase-callntpowerinformation
- https://learn.microsoft.com/en-us/windows/win32/power/processor-power-information-str
- https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/ns-sysinfoapi-memorystatusex
- https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getperformanceinfo
- https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-performance_information
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_disk_performance
- https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-disk_performance
- https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getiftable2
- https://learn.microsoft.com/en-us/windows/win32/api/netioapi/ns-netioapi-mib_if_row2
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumeinformationw

### PDH contra APIs diretas

- **O que é o PDH (verificado):** camada de alto nível que faz parsing de query, cache de metadados, casamento de instâncias entre amostras e formatação. Por baixo usa funções de registro (provedores V1) ou PerfLib V2. Fonte: https://learn.microsoft.com/en-us/windows/win32/perfctrs/using-the-pdh-functions-to-consume-counter-data
- **Nomes de contador (verificado):** são localizados; para caminho neutro é preciso `PdhAddEnglishCounterW`, e wildcards pedem um fluxo extra de expansão. Fonte: https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw
- **Custo:** a camada extra (carga de `pdh.dll`, cache de metadados, strings) sugere mais RAM residente e mais CPU por coleta que uma syscall direta com buffer reutilizado. A magnitude não foi medida.
- **Proposta:** APIs diretas em todos os sensores da fatia 1. PDH só como plano B isolado atrás de `Source` e carregado sob demanda, para disco (se o IOCTL falhar sem admin) e frequência (se `CurrentMhz` for inútil).

## 3. UI e bandeja

| Critério | Win32 puro (`windows-sys`) | `native-windows-gui` | `egui`/`eframe` |
|---|---|---|---|
| RAM e CPU em repouso | Menor possível: sem runtime, `GetMessageW` bloqueia | Semelhante (controles nativos), mais a camada do wrapper | Maior esperado: renderizador GPU e redesenho em modo imediato. Não medido. |
| Tamanho do exe | Menor | Um pouco maior (não medido) | Bem maior esperado (não medido) |
| Portabilidade | Nenhuma | Nenhuma (só Windows) | Boa |
| Manutenção | Microsoft | Último release 1.0.13 em 2022-09-05 (lido do crates.io) | Ativo |
| Esforço | Mais boilerplate | Menor | Menor |

Recomendação: **Win32 puro via `windows-sys`**.

- A meta dura é repouso mínimo e exe pequeno.
- A UI da fatia 1 é pequena: um menu e uma janela.
- NWG não dá portabilidade e está parado desde 2022.
- egui só paga o custo quando houver UI rica multiplataforma. Bandeja e janelas são específicas de SO de qualquer forma; o que se porta é `cc-core` e `cc-logfmt`.
- `windows-sys` em vez de `windows`: só bindings crus, sem wrappers COM. O ganho em tempo de build é a verificar.

Detalhes propostos:
- **Bandeja:** `Shell_NotifyIconW` com `NIM_ADD` e depois `NIM_SETVERSION` (`NOTIFYICON_VERSION_4`); menu com `CreatePopupMenu` e `TrackPopupMenu`. Verificado que `NIM_SETVERSION` é exigido a cada `NIM_ADD`: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw
- **Reinício do Explorer:** re-adicionar o ícone ao receber a mensagem registrada `TaskbarCreated`. A verificar; a página lida não cita.
- **Instância única:** `CreateMutexW` com nome `Local\ChiliChippers-<GUID fixo>` e teste de `ERROR_ALREADY_EXISTS`. A segunda instância pede à primeira que abra a config (mensagem registrada) e sai. Verificado, inclusive o aviso de que outro processo pode criar o mutex antes e bloquear a inicialização: https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw
- **Janela de config:** controles comuns (checkbox, edit, combobox), criada sob demanda. Manifesto embutido para Common Controls v6 e DPI: a verificar.

## 4. Formato do log binário (proposta v1)

Arquivo único pré-alocado, little-endian, nome `history.cclog`. A especificação normativa vai em `LOG_FORMAT.md`.

```
offset 0        Header     4096 B   imutável após a criação
offset 4096     Catalog    catalog_capacity * 128 B   append-only
data_offset     Ring       record_capacity * 16 B     (data_offset múltiplo de 4096)
```

### Header (campos iniciais; resto zerado)

```
magic            [u8; 8]  = "CCLOG\0\r\n"
version_major    u16      = 1     (quebra de compatibilidade)
version_minor    u16      = 0     (adições compatíveis)
header_size      u32      = 4096
catalog_offset   u64
catalog_entry_sz u32      = 128
catalog_capacity u32      (padrão proposto 1024)
data_offset      u64
record_size      u32      = 16
record_capacity  u64
created_unix_s   u64
header_crc32     u32      (CRC-32/ISO-HDLC dos bytes anteriores)
```

### Entrada de catálogo (128 B)

```
channel_id       u16      (1..65535; 0 reservado para eventos)
kind             u16      (CpuTotal, CpuCore, CpuFreq, RamUsed, Commit, VolUsed, DiskRead, DiskWrite, NetUp, NetDown, ...)
unit             u8
method           u8       (0 média, 1 mínimo, 2 máximo)
reserved         u16
log_interval_s   u32
first_seen_unix  u32
instance_key     [u8; 16] (índice do núcleo, GUID da interface, id do volume)
label_utf8       [u8; 92] (terminado em zero, informativo)
entry_crc32      u32
```

- O catálogo é append-only. Entrada com CRC inválido marca o fim do catálogo.
- Um `channel_id` tem semântica imutável. Mudar intervalo ou método, ou surgir núcleo, volume ou interface, gera nova entrada com novo id. Isso cobre intervalos diferentes por sensor e lista mutável.
- A entrada é gravada e sincronizada (`FlushFileBuffers`) antes de qualquer registro que a referencie.

### Registro (16 B, fixo)

```
seq         u32   contador monotônico; começa em 1; 0 = slot vazio; comparação com aritmética serial
ts_unix_s   u32   UTC em segundos (suficiente: intervalo mínimo é 1 s)
channel_id  u16
crc16       u16   CRC-16/CCITT-FALSE dos outros 14 bytes
value       f32   valor sumarizado na unidade do catálogo; NaN = sem dado
```

- Slot do registro: `(seq - 1) mod record_capacity`.
- `channel_id = 0` é registro de evento; `value` carrega o código: início, parada limpa, retomada de suspensão, salto de relógio, mudança de config. Marca lacunas sem inventar amostras.
- Um registro por canal por tick de log. Todos os canais do tick saem num único `WriteFile`.

### Queda de energia

- Não existe ponteiro de cabeça gravado. Ao abrir, a cabeça é o registro válido de maior `seq`, achado por busca binária (o ring é uma sequência ordenada rotacionada), com varredura linear se houver inconsistência.
- Registro rasgado tem CRC inválido e é ignorado. Como 16 divide 4096 e `data_offset` é alinhado, nenhum registro cruza setor.
- O header nunca é reescrito, então não pode rasgar.
- Durabilidade: `FlushFileBuffers` periódico (proposto: a cada 5 min, configurável), no encerramento, em `WM_ENDSESSION` e antes de suspender. Sem flush a cada escrita. Perde-se no máximo a janela desde o último flush; a estrutura nunca corrompe.
- Verificado que a Microsoft desaconselha flush após cada escrita: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers
- Mudar o tamanho máximo: criar arquivo novo, copiar os registros mais recentes que couberem e trocar por rename atômico (`ReplaceFileW` ou `MoveFileExW`, a verificar).

### Estimativa de dias

```
record_capacity = floor((max_bytes - data_offset) / 16)
records_per_day = soma, para cada canal ativo c, de 86400 / log_interval_s(c)
days            = record_capacity / records_per_day
```

- Exata para a config vigente com a máquina ligada continuamente. Tempo desligado aumenta a cobertura de calendário.
- Cobertura real do que já está gravado: `ts(mais novo) - ts(mais antigo)`.
- Exemplo: 26 canais a 60 s geram 37 440 registros/dia, 599 040 B/dia. Com 100 MiB e `data_offset` de 135 168 B cabem 6 545 152 registros, cerca de 174,8 dias.

## 5. Config (proposta)

Formato TOML via `toml` e `serde`. Gravação atômica por arquivo temporário e rename.

```toml
schema_version = 1
language = "en"              # en | pt-BR (inglês é o padrão, decisão de produto)

[defaults]
inspect_interval_s = 5       # mínimo 1
log_interval_s = 60          # mínimo = inspect_interval_s
method = "avg"               # avg | min | max

[log]
max_size_mb = 100
flush_interval_s = 300

[sensors.cpu_total]          # idem cpu_core, cpu_freq, ram_used, commit, volume_used, disk_io, net
enabled = true
# inspect_interval_s, log_interval_s e method são opcionais; ausentes herdam de [defaults]
```

Validação na carga: limites, `log >= inspect`, chave desconhecida ignorada com aviso. Arquivo inválido cai nos padrões sem sobrescrever o original.

### Resolução do local, nesta ordem

1. **Portátil:** existe `chilichippers.toml` ao lado do exe. Config e log ficam ali.
2. **Pasta escolhida:** existe `%APPDATA%\ChiliChippers\location.toml` contendo só `dir = "..."`. Config e log ficam nessa pasta.
3. **Padrão:** `%APPDATA%\ChiliChippers\`.

`%APPDATA%` via `SHGetKnownFolderPath` (liberar com `CoTaskMemFree`, verificado; o identificador `FOLDERID_RoamingAppData` é a verificar) ou via variável de ambiente `APPDATA`. Trocar o local pela UI move config e log, e cria ou remove o marcador. Fonte: https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath

### Autostart

- **Proposta:** valor `ChiliChippers` em `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` com o caminho do exe entre aspas. Não exige admin. Desligado por padrão. Não é espelhado no TOML: o registro é a fonte da verdade.
- **Verificado:** linha de comando limitada a 260 caracteres; chaves ignoradas em modo de segurança; o sistema pode atrasar a execução. Fonte: https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys
- Ao iniciar, se o valor existe e aponta para outro caminho (exe movido), corrigir.
- No modo portátil, avisar que o autostart grava no registro.
- **Descartado na fatia 1:** atalho na pasta Inicializar (exige COM `IShellLink`); Agendador de Tarefas (só se justifica para iniciar elevado sem UAC, em fatia futura); HKLM Run (exige admin).

## 6. i18n (proposta)

- Sem crate e sem arquivo externo. `enum Msg` mais uma função `tr(lang, msg) -> &'static str` com dois `match`. O compilador acusa chave faltando.
- Idioma padrão é inglês; pt-BR por escolha do usuário. Sem detecção automática do idioma do sistema.
- Trocar idioma recria o menu e a janela. Conversão UTF-8 para UTF-16 só na fronteira Win32.

## 7. Dependências e perfil de release

| Crate | Para quê | Licença | Situação |
|---|---|---|---|
| `windows-sys` | Bindings Win32 | MIT OR Apache-2.0 | Existe; versão lida 0.101.0, confirmar. Features por módulo: a verificar. https://crates.io/crates/windows-sys |
| `serde` | Desserializar config | MIT OR Apache-2.0 | Versão lida 1.0.230. Impacto no exe: a medir. |
| `toml` | Parser e escritor TOML | MIT OR Apache-2.0 | Versão lida 1.2.3. Impacto no exe: a medir. |
| `winresource` (build-dep) | Embutir ícone, versão e manifesto | MIT | Versão lida 0.1.34. Exigência de `rc.exe` no build e suporte a manifesto: a verificar. Afeta a meta de build com um comando. |
| `crc32fast` (opcional) | CRC32 de header e catálogo | MIT OR Apache-2.0 | Versão lida 1.5.6. Preferência: implementação própria de CRC32 e CRC16 (poucas linhas, zero dependência). |

Descartadas: `windows` (0.101.0), `native-windows-gui` (1.0.13, MIT), `eframe` (0.38.0), `tray-icon` (0.28.0; árvore de dependências não analisada), `sysinfo` (não analisada; abstração genérica contraria o controle fino de custo).

Perfil de release (valores válidos conferidos em https://doc.rust-lang.org/cargo/reference/profiles.html):

```toml
[profile.release]
opt-level = "z"      # medir contra "s"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

- `panic = "abort"`: um panic derruba o processo. Aceitável porque o log é consistente por construção.
- `build-std` e `panic=immediate-abort` ficam fora: exigem nightly e quebram a meta de build com um comando em stable. Fonte: https://github.com/johnthagen/min-sized-rust
- CRT estático (`-C target-feature=+crt-static`), para o exe não depender do redistribuível VC: a verificar.

## 8. Decisões, alternativas descartadas, riscos, não apurado

### Decisões propostas

| Decisão | Alternativa descartada | Motivo |
|---|---|---|
| APIs diretas | PDH como base | Camada extra e nomes localizados; fica como plano B. |
| Win32 puro com `windows-sys` | NWG, egui | Ver seção 3. |
| Duas threads e um waitable timer | `SetTimer` na thread de UI; runtime async | Coleta lenta travaria o menu; runtime infla o exe. |
| Um registro de 16 B por canal por tick | Quadro por tick com todos os canais | Quadro deixa de ser fixo quando a lista de canais muda e não comporta intervalos diferentes. Custo aceito: 12 B de overhead por amostra. |
| Cabeça do ring por `seq` e CRC | Ponteiro de cabeça no header | Ponteiro exige reescrita frequente e pode rasgar. |
| Catálogo append-only com id imutável | Config embutida em cada registro | Mantém o registro pequeno e o arquivo autodescritivo. |
| TOML | INI próprio, JSON, registro | Legível e editável; custo em tamanho a medir. |
| HKCU Run | Agendador, pasta Inicializar | Mais simples, sem admin. |
| i18n em tabela estática | `fluent`, `rust-i18n`, gettext | Dois idiomas não justificam dependência. |

### Riscos

1. `IOCTL_DISK_PERFORMANCE` pode exigir admin ou não aceitar handle de volume. Bloqueia o sensor de disco sem PDH. Fazer spike antes de fechar o desenho.
2. `CurrentMhz` pode ficar preso no valor nominal em CPUs modernas. O sensor pode nascer pouco útil.
3. `NtQuerySystemInformation` é interface interna sujeita a mudança. Mitigar com link dinâmico e fallback para `GetSystemTimes` (perde o por-núcleo).
4. CPU % calculada por tempo pode divergir do Gerenciador de Tarefas. Documentar a diferença. A hipótese de que ele usa "% Processor Utility" é a verificar.
5. Catálogo cheio (1024 entradas) em máquinas com interfaces efêmeras (VPN, contêineres). Política de reciclagem de ids ainda indefinida.
6. Metas de RAM e de tamanho do exe não validadas. `serde` e `toml` podem pesar; reavaliar após medir.
7. Mutex nomeado pode ser criado antes por outro processo (risco documentado). Aceito.
8. Flush periódico perde até `flush_interval_s` de dados em queda de energia. Decisão de produto.
9. `GetIfTable2` aloca a tabela inteira a cada inspeção. Em máquinas com muitas interfaces pode pesar no intervalo de 1 s.

### Não apurado

- Consumo real de RAM e CPU e tamanho do exe de qualquer opção (Win32 puro, NWG, egui, PDH, `serde` com `toml`).
- Se `IOCTL_DISK_PERFORMANCE` funciona sem admin em handle de volume, e o efeito de "habilitar contadores".
- Se `CallNtPowerInformation(ProcessorInformation)` exige privilégio, e a fidelidade de `CurrentMhz`.
- Semântica de `KernelTime` em `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`, e comportamento com mais de 64 processadores ou grupos de processadores.
- Fonte para uso real do pagefile (distinto de commit).
- APIs de enumeração e identificação estável de volumes; se `GetDiskFreeSpaceExW` acorda disco em repouso.
- Mensagem `TaskbarCreated`, manifesto (Common Controls v6, DPI), `RegisterHotKey`, `GetUserDefaultUILanguage`, `ReplaceFileW`/`MoveFileExW`, `GetIfEntry2`.
- Interação do autostart com a tela de aplicativos de inicialização do Windows (o usuário desabilitar por lá).
- Pré-alocação em NTFS (custo de zerar, valid data length) e comportamento em FAT/exFAT no modo portátil em pendrive.
- Versões exatas e features dos crates; se `winresource` exige ferramenta externa no build.
- Granularidade de ativação: por tipo de sensor (assumido aqui) ou por instância (cada núcleo, volume, interface). Decisão de produto pendente.
- Política quando o catálogo enche, e o tamanho máximo aceito do log (proposto: até 16 GiB para manter `seq` em `u32`).
