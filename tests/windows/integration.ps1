<#
.SYNOPSIS
Testes de integração: dirige o chilichippers.exe real numa pasta temporária.

.DESCRIPTION
Inicia o executável com %APPDATA% apontando para uma pasta descartável, opera a
janela de configuração por mensagens do Windows e confere arquivos, janelas e
códigos de saída. Não toca na configuração real do usuário, no registro nem na
rede: o programa roda com CHILICHIPPERS_NO_AUTOSTART, que o impede de ler ou
alterar o início com o Windows, e o roteiro confere no fim que nada mudou. Procedimento, cenários e limites em tests/windows/README.md.

.PARAMETER Exe
Executável a testar. Padrão: target\release\chilichippers.exe do repositório.

.PARAMETER Sandbox
Pasta descartável, que não pode existir antes: o roteiro a cria e a apaga no
fim, a menos de -KeepSandbox.

.EXAMPLE
cargo build --release
powershell -ExecutionPolicy Bypass -File tests\windows\integration.ps1
#>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\chilichippers.exe'),
    [string]$Sandbox = (Join-Path $env:TEMP "chilichippers-it-$PID"),
    [switch]$KeepSandbox
)

$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;

public static class CcWin {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr w, string l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] public static extern IntPtr SendMessageSb(IntPtr window, uint message, IntPtr w, StringBuilder l);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string name);

    public static string Text(IntPtr window) {
        var sb = new StringBuilder(4096);
        SendMessageSb(window, 0x000D, (IntPtr)4096, sb);
        return sb.ToString();
    }

    public static uint Owner(IntPtr window) {
        uint processId;
        GetWindowThreadProcessId(window, out processId);
        return processId;
    }

    // Janelas visíveis de nível superior da classe dada que pertencem ao processo.
    public static List<IntPtr> Windows(string cls, uint processId) {
        var found = new List<IntPtr>();
        IntPtr window = IntPtr.Zero;
        while ((window = FindWindowExW(IntPtr.Zero, window, cls, null)) != IntPtr.Zero) {
            if (IsWindowVisible(window) && Owner(window) == processId) found.Add(window);
        }
        return found;
    }

    // Texto mais longo entre os rótulos de uma caixa de mensagem.
    public static string BoxText(IntPtr box) {
        string longest = "";
        IntPtr child = IntPtr.Zero;
        while ((child = FindWindowExW(box, child, "Static", null)) != IntPtr.Zero) {
            string text = Text(child);
            if (text.Length > longest.Length) longest = text;
        }
        return longest;
    }
}
'@

# Mensagens e ids usados abaixo. Os ids dos controles são os de crates/chilichippers/src/settings.rs.
$WM_SETTEXT = 0x000C; $WM_CLOSE = 0x0010; $WM_COMMAND = 0x0111; $WM_MOUSEMOVE = 0x0200; $WM_LBUTTONDOWN = 0x0201; $WM_LBUTTONUP = 0x0202; $WM_HOTKEY = 0x0312
$BM_GETCHECK = 0x00F0; $BM_CLICK = 0x00F5; $CB_FINDSTRING = 0x014C; $CB_SETCURSEL = 0x014E
$IDYES = 6; $IDNO = 7; $MENU_EXIT = 1; $BM_SETCHECK = 0x00F1; $ID_ENABLE = 100; $SENSOR_ROWS = 15
$ID_APPLY = 1; $ID_DEFAULT_INSPECT = 12; $ID_DEFAULT_LOG = 13; $ID_LOG_SIZE = 15; $ID_LOCATION = 16; $ID_PATH = 17
$ID_STATUS = 19; $ID_TEST = 44; $ID_PEEK_RESET = 45
$ID_ALERT_ENABLED = 600; $ID_ALERT_SENSOR = 620; $ID_ALERT_DIRECTION = 640; $ID_ALERT_TRIGGER = 660
$ID_ALERT_CLEAR = 680; $ID_ALERT_SUSTAIN = 700
$CSV_HEADER = 'timestamp_utc,unix_s,record,sensor,instance,summary,interval_s,unit,value'

$script:failures = 0
$script:checks = 0
$script:app = $null

function Assert-That([string]$What, [bool]$Condition, [string]$Detail = '') {
    $script:checks++
    if ($Condition) {
        Write-Host "  ok    $What"
    } else {
        $script:failures++
        Write-Host "  FALHA $What $(if ($Detail) { "($Detail)" })" -ForegroundColor Red
    }
}

function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs = 5000) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 100
    }
    return [bool](& $Condition)
}

function Get-AppWindow([string]$Class) {
    if (-not $script:app -or $script:app.HasExited) { return [IntPtr]::Zero }
    $windows = [CcWin]::Windows($Class, [uint32]$script:app.Id)
    if ($windows.Count -gt 0) { return $windows[0] }
    return [IntPtr]::Zero
}

# A janela da bandeja é oculta: é procurada pelo nome e conferida pelo dono.
function Get-TrayWindow {
    $window = [CcWin]::FindWindowW('ChiliChippersTray', 'ChiliChippers')
    if ($window -ne [IntPtr]::Zero -and $script:app -and [CcWin]::Owner($window) -eq $script:app.Id) { return $window }
    return [IntPtr]::Zero
}

function Get-SettingsWindow { Get-AppWindow 'ChiliChippersSettings' }
function Get-PanelCount { if (-not $script:app -or $script:app.HasExited) { 0 } else { [CcWin]::Windows('ChiliChippersPanel', [uint32]$script:app.Id).Count } }
function Get-Control([int]$Id) { [CcWin]::GetDlgItem((Get-SettingsWindow), $Id) }
function Get-FieldText([int]$Id) { [CcWin]::Text((Get-Control $Id)) }
function Set-FieldText([int]$Id, [string]$Text) { [void][CcWin]::SendMessageW((Get-Control $Id), $WM_SETTEXT, [IntPtr]::Zero, $Text) }

function Select-ComboIndex([int]$Id, [int]$Index) {
    [void][CcWin]::Send((Get-Control $Id), $CB_SETCURSEL, [IntPtr]$Index, [IntPtr]::Zero)
    # CBN_SELCHANGE (1) na palavra alta, como o Windows manda quando o usuário escolhe.
    [void][CcWin]::Send((Get-SettingsWindow), $WM_COMMAND, [IntPtr](0x10000 + $Id), (Get-Control $Id))
}

function Select-ComboText([int]$Id, [string]$Prefix) {
    $index = [CcWin]::SendMessageW((Get-Control $Id), $CB_FINDSTRING, [IntPtr](-1), $Prefix).ToInt64()
    if ($index -lt 0) { throw "A lista $Id não tem item começando com '$Prefix'." }
    Select-ComboIndex $Id $index
}

# Linha da aba Sensores cujo rótulo começa com o texto dado.
function Find-SensorRow([string]$Prefix) {
    foreach ($row in 0..($SENSOR_ROWS - 1)) {
        if ((Get-FieldText ($ID_ENABLE + $row)).StartsWith($Prefix)) { return $row }
    }
    throw "Nenhum sensor começa com '$Prefix'."
}

function Invoke-Click([int]$Id) { [void][CcWin]::PostMessageW((Get-Control $Id), $BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero) }

# Clica em Aplicar e espera a linha de status mudar para algo não vazio.
function Invoke-Apply {
    Set-FieldText $ID_STATUS ''
    Invoke-Click $ID_APPLY
}

function Wait-Status([string]$Prefix, [int]$TimeoutMs = 8000) {
    [void](Wait-Until { (Get-SettingsWindow) -ne [IntPtr]::Zero -and (Get-FieldText $ID_STATUS).StartsWith($Prefix) } $TimeoutMs)
    return Get-FieldText $ID_STATUS
}

function Wait-MessageBox([int]$TimeoutMs = 5000) {
    [void](Wait-Until { (Get-AppWindow '#32770') -ne [IntPtr]::Zero } $TimeoutMs)
    return Get-AppWindow '#32770'
}

function Start-App([string[]]$Arguments = @()) {
    if ($Arguments.Count -gt 0) {
        $script:app = Start-Process $script:exeCopy -ArgumentList $Arguments -PassThru
    } else {
        $script:app = Start-Process $script:exeCopy -PassThru
    }
    [void](Wait-Until { (Get-TrayWindow) -ne [IntPtr]::Zero } 8000)
}

# Encerra pelo mesmo caminho do "Sair" do menu. Devolve o código de saída, ou $null se não saiu.
function Stop-App {
    if (-not $script:app -or $script:app.HasExited) { return $null }
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
    if ($script:app.WaitForExit(10000)) { return $script:app.ExitCode }
    return $null
}

function Export-History([string]$Destination, [string[]]$Period = @()) {
    $export = Start-Process $script:exeCopy -ArgumentList (@('--export-csv', "`"$Destination`"") + $Period) -PassThru -Wait
    return $export.ExitCode
}

function Get-Sha256([string]$Path) { (Get-FileHash $Path -Algorithm SHA256).Hash }

# O início com o Windows deste usuário: o valor em Run e a tarefa agendada, só para comparar.
function Get-AutostartState {
    $run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).ChiliChippers
    $task = (& cmd.exe /c 'schtasks.exe /Query /TN ChiliChippers /XML 2>nul') -join "`n"
    "$run|$task"
}

if (-not (Test-Path $Exe)) { throw "Executável não encontrado: $Exe. Rode 'cargo build --release' antes." }
if (Get-Process chilichippers -ErrorAction SilentlyContinue) {
    throw 'Há um ChiliChippers em execução. O programa aceita uma instância por sessão: feche-o pelo menu Sair e rode de novo.'
}

# A pasta é apagada inteira no fim: só serve uma que este roteiro tenha criado.
if (Test-Path $Sandbox) { throw "A pasta $Sandbox já existe. Escolha um caminho novo para -Sandbox." }
$autostartBefore = Get-AutostartState
$env:CHILICHIPPERS_NO_AUTOSTART = '1'
$appDir = Join-Path $Sandbox 'app'
$roaming = Join-Path $Sandbox 'roaming'
$custom = Join-Path $Sandbox 'pasta escolhida'
New-Item -ItemType Directory -Force $appDir, $roaming, $custom | Out-Null
Copy-Item $Exe $appDir
$script:exeCopy = Join-Path $appDir 'chilichippers.exe'
$realAppData = $env:APPDATA
$env:APPDATA = $roaming
$data = Join-Path $roaming 'ChiliChippers'
$toml = Join-Path $data 'chilichippers.toml'
$history = Join-Path $data 'history.cclog'
$lock = $null

Write-Host "Executável: $((Resolve-Path $Exe).Path) ($((Get-Item $Exe).VersionInfo.FileVersion))"
Write-Host "Pasta de teste: $Sandbox"

try {
    Write-Host "`n1. Primeira execução"
    Start-App
    Assert-That 'a janela de configuração abre sozinha' (Wait-Until { (Get-SettingsWindow) -ne [IntPtr]::Zero })
    Assert-That 'a linha de status dá as boas-vindas' ((Wait-Status 'Welcome').StartsWith('Welcome')) (Get-FieldText $ID_STATUS)
    Assert-That 'o arquivo de configuração é criado' (Wait-Until { Test-Path $toml })
    Assert-That 'o histórico é criado com os 100 MB padrão' ((Wait-Until { Test-Path $history }) -and (Get-Item $history).Length -eq 100MB) "$((Get-Item $history -ErrorAction SilentlyContinue).Length) bytes"

    Write-Host "`n2. Validação do formulário"
    $before = Get-Sha256 $toml
    Set-FieldText $ID_DEFAULT_LOG ''
    Invoke-Apply
    Assert-That 'campo vazio é recusado' ((Wait-Status 'Not saved').StartsWith('Not saved')) (Get-FieldText $ID_STATUS)
    Assert-That 'a configuração recusada não é gravada' ((Get-Sha256 $toml) -eq $before)

    Write-Host "`n3. Alterar a configuração e encolher o histórico"
    Set-FieldText $ID_DEFAULT_INSPECT '1'
    Set-FieldText $ID_DEFAULT_LOG '5'
    Set-FieldText $ID_LOG_SIZE '1'
    Invoke-Apply
    $box = Wait-MessageBox
    Assert-That 'encolher o histórico pede confirmação' ($box -ne [IntPtr]::Zero -and [CcWin]::BoxText($box) -match 'smaller') ([CcWin]::BoxText($box))
    [void][CcWin]::PostMessageW($box, $WM_COMMAND, [IntPtr]$IDYES, [IntPtr]::Zero)
    Assert-That 'a configuração é salva' ((Wait-Status 'Saved.').StartsWith('Saved.')) (Get-FieldText $ID_STATUS)
    $text = Get-Content $toml -Raw
    Assert-That 'os intervalos novos estão no arquivo' ($text -match 'inspect_interval_s = 1\b' -and $text -match 'log_interval_s = 5\b')
    Assert-That 'o tamanho novo está no arquivo' ($text -match 'max_size_mb = 1\b')
    Assert-That 'o histórico passa a ocupar no máximo 1 MB' ((Get-Item $history).Length -le 1MB) "$((Get-Item $history).Length) bytes"

    Write-Host "`n4. Mover os dados para outra pasta"
    Select-ComboIndex $ID_LOCATION 1
    Set-FieldText $ID_PATH $custom
    Invoke-Apply
    $box = Wait-MessageBox
    Assert-That 'mover os dados pede confirmação' ($box -ne [IntPtr]::Zero -and [CcWin]::BoxText($box) -match 'moved') ([CcWin]::BoxText($box))
    [void][CcWin]::PostMessageW($box, $WM_COMMAND, [IntPtr]$IDYES, [IntPtr]::Zero)
    Assert-That 'a mudança de pasta é salva' ((Wait-Status 'Saved.').StartsWith('Saved.')) (Get-FieldText $ID_STATUS)
    $toml = Join-Path $custom 'chilichippers.toml'
    $history = Join-Path $custom 'history.cclog'
    Assert-That 'configuração e histórico estão na pasta nova' ((Test-Path $toml) -and (Test-Path $history))
    Assert-That 'a pasta antiga guarda só o ponteiro' (((Get-ChildItem $data).Name -join ',') -eq 'location.toml') ((Get-ChildItem $data).Name -join ',')

    Write-Host "`n5. Espiadinha"
    Invoke-Click $ID_TEST
    Assert-That 'o botão Testar mostra o painel' (Wait-Until { (Get-PanelCount) -eq 1 })
    Invoke-Click $ID_TEST
    Assert-That 'o botão Testar de novo esconde o painel' (Wait-Until { (Get-PanelCount) -eq 0 })
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_HOTKEY, [IntPtr]1, [IntPtr]::Zero)
    Assert-That 'o atalho mostra o painel' (Wait-Until { (Get-PanelCount) -eq 1 })
    # Segura a primeira linha e solta bem abaixo do painel: ela vai para o fim. A altura vai na palavra alta.
    Start-Sleep -Seconds 2
    $panel = Get-AppWindow 'ChiliChippersPanel'
    [void][CcWin]::PostMessageW($panel, $WM_LBUTTONDOWN, [IntPtr]1, [IntPtr]::Zero)
    [void][CcWin]::PostMessageW($panel, $WM_MOUSEMOVE, [IntPtr]1, [IntPtr](2000 -shl 16))
    [void][CcWin]::PostMessageW($panel, $WM_LBUTTONUP, [IntPtr]::Zero, [IntPtr](2000 -shl 16))
    Assert-That 'arrastar uma linha grava a ordem' (Wait-Until { (Get-Content $toml -Raw) -match '(?m)^order = \[' })
    Assert-That 'arrastar não fecha o painel' ((Get-PanelCount) -eq 1)
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_HOTKEY, [IntPtr]1, [IntPtr]::Zero)
    Assert-That 'o atalho de novo esconde o painel' (Wait-Until { (Get-PanelCount) -eq 0 })
    Set-FieldText $ID_STATUS ''
    Invoke-Click $ID_PEEK_RESET
    Assert-That 'o botão de ordem alfabética apaga a ordem gravada' ((Wait-Status 'The peek window').StartsWith('The peek window') -and (Get-Content $toml -Raw) -notmatch '(?m)^order = \[') (Get-FieldText $ID_STATUS)

    Write-Host "`n6. Alerta"
    # Uso de CPU abaixo de 100% é sempre verdade: o alerta dispara na primeira leitura.
    Select-ComboText $ID_ALERT_SENSOR 'CPU usage (total)'
    Select-ComboIndex $ID_ALERT_DIRECTION 1
    Set-FieldText $ID_ALERT_TRIGGER '100'
    Set-FieldText $ID_ALERT_CLEAR '99'
    Invoke-Apply
    Assert-That 'limite de dispensa do lado errado é recusado' ((Wait-Status 'Not saved').StartsWith('Not saved')) (Get-FieldText $ID_STATUS)
    Set-FieldText $ID_ALERT_CLEAR '101'
    Set-FieldText $ID_ALERT_SUSTAIN '1'
    Invoke-Apply
    Assert-That 'o alerta é salvo' ((Wait-Status 'Saved.').StartsWith('Saved.')) (Get-FieldText $ID_STATUS)
    Assert-That 'a regra está no arquivo' ((Get-Content $toml -Raw) -match 'sensor = "cpu_total"')
    $focus = [CcWin]::GetForegroundWindow()
    Assert-That 'o aviso aparece sozinho' (Wait-Until { (Get-PanelCount) -eq 1 } 8000)
    Assert-That 'o aviso não rouba o foco do teclado' ([CcWin]::GetForegroundWindow() -eq $focus -or [CcWin]::GetForegroundWindow() -ne (Get-AppWindow 'ChiliChippersPanel'))
    [void][CcWin]::PostMessageW((Get-AppWindow 'ChiliChippersPanel'), $WM_LBUTTONUP, [IntPtr]::Zero, [IntPtr]::Zero)
    Assert-That 'um clique dispensa o aviso' (Wait-Until { (Get-PanelCount) -eq 0 })

    Write-Host "`n7. Histórico e exportação CSV com o programa rodando"
    Start-Sleep -Seconds 7
    $csvPath = Join-Path $Sandbox 'rodando.csv'
    Assert-That 'a exportação termina com código 0' ((Export-History $csvPath) -eq 0)
    $csv = @(Get-Content $csvPath)
    Assert-That 'o CSV começa pelo cabeçalho documentado' ($csv[0] -eq $CSV_HEADER) $csv[0]
    Assert-That 'o CSV registra o início do programa' (@($csv -match ',event,start,').Count -ge 1)
    Assert-That 'o CSV tem leituras de CPU' (@($csv -match ',sample,cpu_total,').Count -ge 1) "$($csv.Count) linhas"
    Assert-That 'o CSV tem o disparo do alerta' (@($csv -match ',alert,cpu_total,.*alert_raised').Count -ge 1)
    $partPath = Join-Path $Sandbox 'periodo.csv'
    Assert-That 'um período que cobre hoje traz os registros' ((Export-History $partPath @('--from', '2000-01-01', '--to', '2099-12-31')) -eq 0 -and @(Get-Content $partPath).Count -ge $csv.Count) "$(@(Get-Content $partPath).Count) linhas"
    Assert-That 'um período no futuro traz só o cabeçalho' ((Export-History $partPath @('--from', '2099-01-01')) -eq 0 -and (@(Get-Content $partPath) -join '|') -eq $CSV_HEADER) (@(Get-Content $partPath) -join '|')
    Assert-That 'data inválida ou período invertido falha com código 1' ((Export-History $partPath @('--from', 'ontem')) -eq 1 -and (Export-History $partPath @('--from', '2026-02-01', '--to', '2026-01-01')) -eq 1)

    Write-Host "`n8. Segunda instância"
    [void][CcWin]::PostMessageW((Get-SettingsWindow), $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
    Assert-That 'fechar a janela não encerra o programa' ((Wait-Until { (Get-SettingsWindow) -eq [IntPtr]::Zero }) -and -not $script:app.HasExited)
    $second = Start-Process $script:exeCopy -PassThru
    Assert-That 'a segunda instância sai sozinha' ($second.WaitForExit(5000))
    Assert-That 'a primeira reabre a janela' (Wait-Until { (Get-SettingsWindow) -ne [IntPtr]::Zero })
    Assert-That 'continua havendo um só processo' (@(Get-Process chilichippers).Count -eq 1)

    Write-Host "`n9. Recriação da barra de tarefas (simulada)"
    # O Explorer difunde "TaskbarCreated" ao reiniciar; aqui a mensagem vai só para o programa.
    $taskbarCreated = [CcWin]::RegisterWindowMessageW('TaskbarCreated')
    [void][CcWin]::PostMessageW((Get-TrayWindow), $taskbarCreated, [IntPtr]::Zero, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 500
    Assert-That 'o programa continua vivo' (-not $script:app.HasExited)
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_HOTKEY, [IntPtr]1, [IntPtr]::Zero)
    Assert-That 'e continua respondendo ao atalho' (Wait-Until { (Get-PanelCount) -ge 1 })
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_HOTKEY, [IntPtr]1, [IntPtr]::Zero)

    Write-Host "`n10. Encerramento limpo"
    Assert-That 'sair termina o processo com código 0' ((Stop-App) -eq 0)
    $csvPath = Join-Path $Sandbox 'parado.csv'
    Assert-That 'a exportação funciona com o programa fechado' ((Export-History $csvPath) -eq 0)
    $csv = @(Get-Content $csvPath)
    Assert-That 'o último registro é o encerramento limpo' ($csv[-1] -match ',event,clean_stop,') $csv[-1]
    $rowsBefore = $csv.Count

    Write-Host "`n11. Reinício"
    Start-App @('--tray')
    Start-Sleep -Seconds 2
    Assert-That 'com --tray o programa sobe sem janela' (-not $script:app.HasExited -and (Get-SettingsWindow) -eq [IntPtr]::Zero)
    Assert-That 'sai limpo' ((Stop-App) -eq 0)
    Start-App
    Assert-That 'sem argumento a janela abre' (Wait-Until { (Get-SettingsWindow) -ne [IntPtr]::Zero })
    Assert-That 'com a configuração que foi salva' ((Get-FieldText $ID_DEFAULT_LOG) -eq '5' -and (Get-FieldText $ID_PATH) -eq $custom) "$(Get-FieldText $ID_DEFAULT_LOG) / $(Get-FieldText $ID_PATH)"
    Assert-That 'sai limpo' ((Stop-App) -eq 0)

    Write-Host "`n12. Falha de gravação: histórico inacessível"
    $hashBefore = Get-Sha256 $history
    # Outro processo segura o arquivo sem compartilhar: abrir, renomear e recriar falham.
    $lock = [IO.File]::Open($history, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    Start-App @('--tray')
    Start-Sleep -Seconds 3
    Assert-That 'o programa sobe mesmo sem conseguir abrir o histórico' (-not $script:app.HasExited)
    Assert-That 'os alertas continuam funcionando sem o histórico' (Wait-Until { (Get-PanelCount) -ge 1 } 8000)
    Assert-That 'a exportação falha com código 1' ((Export-History (Join-Path $Sandbox 'bloqueado.csv')) -eq 1)
    Assert-That 'sai limpo' ((Stop-App) -eq 0)
    $lock.Dispose(); $lock = $null
    Assert-That 'o histórico existente fica intacto' ((Get-Sha256 $history) -eq $hashBefore)
    Assert-That 'nenhum arquivo extra é deixado na pasta' (@(Get-ChildItem $custom).Count -eq 2) ((Get-ChildItem $custom).Name -join ',')
    Start-App @('--tray')
    Start-Sleep -Seconds 7
    Assert-That 'sai limpo' ((Stop-App) -eq 0)
    $csvPath = Join-Path $Sandbox 'retomado.csv'
    Assert-That 'liberado o arquivo, a gravação volta na execução seguinte' ((Export-History $csvPath) -eq 0 -and @(Get-Content $csvPath).Count -gt $rowsBefore)

    Write-Host "`n13. Configuração inválida"
    $valid = Get-Content $toml -Raw
    [IO.File]::WriteAllText($toml, 'defaults = 3')
    Start-App @('--tray')
    Start-Sleep -Seconds 2
    Assert-That 'o programa sobe com os padrões' (-not $script:app.HasExited)
    Assert-That 'sai limpo' ((Stop-App) -eq 0)
    Assert-That 'o arquivo inválido não é sobrescrito' ((Get-Content $toml -Raw) -eq 'defaults = 3')
    [IO.File]::WriteAllText($toml, $valid)

    Write-Host "`n14. Histórico ilegível"
    $bytes = [IO.File]::ReadAllBytes($history)
    for ($i = 0; $i -lt 8; $i++) { $bytes[$i] = 0x58 }
    [IO.File]::WriteAllBytes($history, $bytes)
    $damaged = Get-Sha256 $history
    Start-App @('--tray')
    Start-Sleep -Seconds 3
    Assert-That 'sai limpo' ((Stop-App) -eq 0)
    $kept = @(Get-ChildItem $custom -Filter 'history.bad-*')
    Assert-That 'o arquivo ilegível é guardado com outro nome' ($kept.Count -eq 1 -and (Get-Sha256 $kept[0].FullName) -eq $damaged) ((Get-ChildItem $custom).Name -join ',')
    Assert-That 'um histórico novo é criado e pode ser exportado' ((Export-History (Join-Path $Sandbox 'novo.csv')) -eq 0)

    Write-Host "`n15. Temperatura da CPU: aviso recusado"
    Start-App
    [void](Wait-Until { (Get-SettingsWindow) -ne [IntPtr]::Zero })
    $before = Get-Sha256 $toml
    $cpuTemp = $ID_ENABLE + (Find-SensorRow 'CPU temperature')
    Assert-That 'o sensor vem desligado' ([CcWin]::Send((Get-Control $cpuTemp), $BM_GETCHECK, [IntPtr]::Zero, [IntPtr]::Zero) -eq [IntPtr]::Zero)
    [void][CcWin]::Send((Get-Control $cpuTemp), $BM_SETCHECK, [IntPtr]1, [IntPtr]::Zero)
    Invoke-Apply
    $box = Wait-MessageBox
    Assert-That 'ligar o sensor mostra o aviso do driver' ($box -ne [IntPtr]::Zero -and [CcWin]::BoxText($box) -match 'third-party driver') ([CcWin]::BoxText($box))
    [void][CcWin]::PostMessageW($box, $WM_COMMAND, [IntPtr]$IDNO, [IntPtr]::Zero)
    Assert-That 'a caixa fecha' (Wait-Until { (Get-AppWindow '#32770') -eq [IntPtr]::Zero })
    Assert-That 'responder Não deixa a configuração como estava' ((Get-Sha256 $toml) -eq $before)

    Write-Host "`n16. Sair com uma confirmação aberta"
    Invoke-Apply
    $box = Wait-MessageBox
    Assert-That 'o aviso aparece de novo' ($box -ne [IntPtr]::Zero)
    [void][CcWin]::PostMessageW((Get-TrayWindow), $WM_COMMAND, [IntPtr]$MENU_EXIT, [IntPtr]::Zero)
    Assert-That 'o programa encerra com código 0' ($script:app.WaitForExit(10000) -and $script:app.ExitCode -eq 0)
    Assert-That 'e a configuração não é alterada' ((Get-Sha256 $toml) -eq $before)
}
catch {
    $script:failures++
    Write-Host "  ERRO  $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace
}
finally {
    if ($lock) { $lock.Dispose() }
    # Só o processo que este roteiro iniciou é encerrado.
    if ($script:app -and -not $script:app.HasExited) {
        if ($null -eq (Stop-App)) { Stop-Process -Id $script:app.Id -Force }
    }
    $env:APPDATA = $realAppData
    Remove-Item Env:\CHILICHIPPERS_NO_AUTOSTART -ErrorAction SilentlyContinue
    Write-Host "`nInício com o Windows"
    Assert-That 'o valor em Run e a tarefa agendada do usuário ficaram como estavam' ((Get-AutostartState) -eq $autostartBefore)
    if (-not $KeepSandbox) { Remove-Item -Recurse -Force $Sandbox -ErrorAction SilentlyContinue }
}

Write-Host "`n$($script:checks) verificações, $($script:failures) falha(s)."
exit [Math]::Min($script:failures, 1)
