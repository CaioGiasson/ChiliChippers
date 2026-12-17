# Slice 0: spike de sensores sem admin

Rodado em 2026-12-14 com [spike.ps1](spike.ps1) (P/Invoke via PowerShell; as APIs são as mesmas que o Rust chamará).

Máquina: Windows 10 Pro 10.0.19045, Intel Xeon E5-2690 v3 (24 processadores lógicos, 1 grupo), 3 volumes fixos. Processo **não elevado** (`elevado=False`).

## Resultado

| API | Sem admin | Veredito | Evidência |
|---|---|---|---|
| `DeviceIoControl(IOCTL_DISK_PERFORMANCE)` em `\\.\C:` com acesso 0 | Funciona | **Usar API direta.** PDH não é necessário para disco. | `C:`, `D:`, `E:` e `\\.\PhysicalDrive0` devolveram `BytesRead`/`BytesWritten`; delta de 2 s em `C:`: 49 152 B lidos, 815 104 B escritos. Contadores por volume diferem do disco físico, como esperado. |
| `NtQuerySystemInformation(SystemProcessorPerformanceInformation)` | Funciona | **Usar API direta.** | 24 entradas de 48 B. `ΔKernel+ΔUser` por núcleo em 1 s: 1,000 a 1,016 s, logo **`KernelTime` inclui o tempo ocioso**; fórmula `1 - ΔIdle/(ΔKernel+ΔUser)` vale por núcleo. Soma dos núcleos igual a `GetSystemTimes` até a unidade (idle 216 718 750, kernel 220 156 250, user 22 968 750). Núcleo sob carga artificial leu 100%. |
| `CallNtPowerInformation(ProcessorInformation)`, `CurrentMhz` | Funciona | **Usar, com ressalva: não mostra turbo.** | Varia por núcleo entre 1200 e 2601 MHz, mas o teto é o nominal (`MaxMhz=2601`); este processador chega a 3,5 GHz em turbo e o valor nunca passou de 2601, nem com um núcleo a 100%. |

## Consequências para a slice 4

- Disco I/O e CPU por núcleo: implementar como o TRD propõe, sem plano B.
- Frequência: a grandeza gravada é "frequência limitada pelo throttle", não a frequência real. Duas saídas, a decidir na slice 4:
  1. manter `CurrentMhz` e rotular o sensor de forma honesta na interface;
  2. buscar a frequência efetiva com turbo. Candidato não testado: contador PDH `\Processor Information(*)\% Processor Performance` multiplicado pelo nominal. A leitura exata (MSR APERF/MPERF) exige o driver de kernel da fatia 2.
- Sumarização de frequência com vários núcleos: gravar um canal só (média ou máximo entre núcleos) ou um por núcleo. Pela decisão DA-03 (ativação por tipo), um canal agregado.

## Não coberto

- Só uma máquina, Windows 10, CPU Intel, 1 grupo de processadores. Windows 11, AMD e mais de 64 processadores lógicos não testados.
- Volumes removíveis, de rede e sem letra não testados.
- Efeito de "habilitar contadores" do `IOCTL_DISK_PERFORMANCE` em máquina onde estejam desligados (`diskperf -n`) não testado.
- Custo de CPU de cada chamada não medido.
- Plano B por PDH não testado.
