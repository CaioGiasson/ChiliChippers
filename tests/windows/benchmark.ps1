<#
.SYNOPSIS
Mede o consumo de CPU e de memória do chilichippers.exe em repouso na bandeja.

.DESCRIPTION
Para cada perfil de sensores, inicia o executável numa pasta temporária (com
%APPDATA% redirecionado, sem tocar na configuração real), espera o aquecimento
e mede o processo pelo tempo pedido:

  CPU      tempo de processador gasto no período, dividido pela duração:
           porcentagem de UM núcleo, não da máquina inteira.
  Memória  conjunto de trabalho (o que o processo ocupa na RAM) e memória
           privada (o que ele reservou só para si), lidos no fim do período.

Os números valem para a máquina e o momento em que foram medidos; o roteiro
imprime a máquina junto para o resultado poder ser comparado.

.PARAMETER Exe
Executável a medir. Padrão: target\release\chilichippers.exe do repositório.

.PARAMETER Seconds
Duração de cada medição. Padrão: 60.

.PARAMETER WarmupSeconds
Espera antes de medir, para a inicialização não entrar na conta. Padrão: 15.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tests\windows\benchmark.ps1 -Seconds 120
#>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\chilichippers.exe'),
    [int]$Seconds = 60,
    [int]$WarmupSeconds = 15
)

$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Runtime.InteropServices;

public static class CcBench {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
}
'@

# Todos os sensores que não dependem de driver; a temperatura da CPU fica de fora.
$driverless = 'battery', 'commit', 'cpu_core', 'cpu_freq', 'cpu_total', 'disk_read', 'disk_write', 'gpu_memory',
    'gpu_temp', 'gpu_usage', 'net_down', 'net_up', 'ram_used', 'volume_used'
$profiles = [ordered]@{
    'Padrão (5 sensores, leitura a cada 5 s)' = "schema_version = 1`n"
    'Todos os 14 sensores sem driver, leitura a cada 5 s' =
        "schema_version = 1`n" + (($driverless | ForEach-Object { "[sensors.$_]`nenabled = true`n" }) -join '')
}

if (-not (Test-Path $Exe)) { throw "Executável não encontrado: $Exe. Rode 'cargo build --release' antes." }
if (Get-Process chilichippers -ErrorAction SilentlyContinue) {
    throw 'Há um ChiliChippers em execução. O programa aceita uma instância por sessão: feche-o pelo menu Sair e rode de novo.'
}

$sandbox = Join-Path $env:TEMP "chilichippers-bench-$PID"
$realAppData = $env:APPDATA
$processor = Get-CimInstance Win32_Processor | Select-Object -First 1
$system = Get-CimInstance Win32_OperatingSystem
$file = Get-Item $Exe

Write-Host "Máquina:    $($processor.Name.Trim()), $($processor.NumberOfLogicalProcessors) processadores lógicos"
Write-Host "Sistema:    $($system.Caption) $($system.Version)"
Write-Host "Executável: versão $($file.VersionInfo.FileVersion), $([Math]::Round($file.Length / 1KB)) KB"
Write-Host "Medição:    $Seconds s por perfil, depois de $WarmupSeconds s de aquecimento`n"

$results = @()
try {
    foreach ($name in $profiles.Keys) {
        Remove-Item -Recurse -Force $sandbox -ErrorAction SilentlyContinue
        $data = Join-Path $sandbox 'roaming\ChiliChippers'
        New-Item -ItemType Directory -Force $data | Out-Null
        [IO.File]::WriteAllText((Join-Path $data 'chilichippers.toml'), $profiles[$name])
        $env:APPDATA = Join-Path $sandbox 'roaming'
        # Sem isto, a cópia medida regravaria o início com o Windows do usuário apontando para si.
        $env:CHILICHIPPERS_NO_AUTOSTART = '1'

        # --tray: sem a janela de configuração, como no dia a dia.
        $app = Start-Process $Exe -ArgumentList '--tray' -PassThru
        try {
            Start-Sleep -Seconds $WarmupSeconds
            $app.Refresh()
            if ($app.HasExited) { throw "O programa saiu durante o aquecimento (código $($app.ExitCode))." }
            $cpuBefore = $app.TotalProcessorTime
            $clock = [Diagnostics.Stopwatch]::StartNew()
            Start-Sleep -Seconds $Seconds
            $app.Refresh()
            $elapsed = $clock.Elapsed.TotalSeconds
            $results += [pscustomobject]@{
                'Perfil' = $name
                'CPU (de um núcleo)' = '{0:N3} %' -f (($app.TotalProcessorTime - $cpuBefore).TotalSeconds / $elapsed * 100)
                'Conjunto de trabalho' = '{0:N1} MB' -f ($app.WorkingSet64 / 1MB)
                'Memória privada' = '{0:N1} MB' -f ($app.PrivateMemorySize64 / 1MB)
            }
        }
        finally {
            # Só o processo que este roteiro iniciou é encerrado, pelo mesmo caminho do "Sair".
            if (-not $app.HasExited) {
                [void][CcBench]::PostMessageW([CcBench]::FindWindowW('ChiliChippersTray', 'ChiliChippers'), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                if (-not $app.WaitForExit(10000)) { Stop-Process -Id $app.Id -Force }
            }
        }
    }
}
finally {
    $env:APPDATA = $realAppData
    Remove-Item Env:\CHILICHIPPERS_NO_AUTOSTART -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $sandbox -ErrorAction SilentlyContinue
}

$results | Format-Table -AutoSize
