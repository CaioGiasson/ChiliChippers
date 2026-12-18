//! Textos da interface. Dois idiomas não justificam dependência: uma tabela
//! estática resolve, e o compilador acusa mensagem sem tradução.

use cc_core::SensorKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    PtBr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::PtBr];

    /// Qualquer valor desconhecido cai no inglês, que é o padrão.
    pub fn from_code(code: &str) -> Lang {
        if code.eq_ignore_ascii_case("pt-BR") { Lang::PtBr } else { Lang::En }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::PtBr => "Português (Brasil)",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Msg {
    MenuSettings,
    MenuPeek,
    MenuExport,
    MenuExit,
    TipOk,
    TipLogUnavailable,
    TipConfigInvalid,
    Title,
    TabGeneral,
    TabSensors,
    TabAlerts,
    TabPeek,
    Autostart,
    Language,
    ColSensor,
    ColInspect,
    ColLog,
    ColMethod,
    ColPeek,
    DefaultsRow,
    SensorsHint,
    MethodInherit,
    MethodAvg,
    MethodMin,
    MethodMax,
    LogSize,
    DataFolder,
    LocDefault,
    LocCustom,
    LocPortable,
    Browse,
    PickFolder,
    ExportCsv,
    ExportBinary,
    ExportHint,
    Exported,
    ErrExport,
    AlertWhen,
    AlertTrigger,
    AlertClear,
    AlertSustain,
    AlertNone,
    DirAbove,
    DirBelow,
    AlertHint,
    ErrAlertNumber,
    ErrHysteresis,
    PeekHotkey,
    PeekCorner,
    PeekMonitor,
    PeekFont,
    PeekTest,
    PeekHint,
    CornerTopLeft,
    CornerTopRight,
    CornerBottomLeft,
    CornerBottomRight,
    MonitorPrimary,
    ErrHotkey,
    NoData,
    AlertTitle,
    AlertDismiss,
    Apply,
    Close,
    Welcome,
    Saved,
    Adjusted,
    ErrNumber,
    ErrFolder,
    ErrLocation,
    ErrSave,
    ErrAutostart,
    ConfirmShrink,
    ConfirmMove,
    ConfirmDriver,
    AskInstall,
    ConfirmElevate,
    InstallerStarted,
    SiteOpened,
    ErrDownload,
    DriverPending,
}

pub fn tr(lang: Lang, msg: Msg) -> &'static str {
    match lang {
        Lang::En => match msg {
            Msg::MenuSettings => "Settings...",
            Msg::MenuPeek => "Peek at current values",
            Msg::MenuExport => "Export history (CSV)...",
            Msg::MenuExit => "Exit",
            Msg::TipOk => "ChiliChippers: Chill your chips",
            Msg::TipLogUnavailable => "ChiliChippers: cannot write the history log",
            Msg::TipConfigInvalid => "ChiliChippers: invalid config file, using defaults",
            Msg::Title => "ChiliChippers settings",
            Msg::TabGeneral => "General",
            Msg::TabSensors => "Sensors",
            Msg::TabAlerts => "Alerts",
            Msg::TabPeek => "Peek",
            Msg::Autostart => "Start with Windows",
            Msg::Language => "Language",
            Msg::ColSensor => "Sensor (checked = saved to history)",
            Msg::ColInspect => "Read every (s)",
            Msg::ColLog => "Save every (s)",
            Msg::ColMethod => "Summary",
            Msg::ColPeek => "Peek",
            Msg::DefaultsRow => "Default for all sensors",
            Msg::SensorsHint => "Leave a field empty to use the default. \"Save every\" must be a multiple of \"Read every\": the readings of each period are summarized into one saved value.",
            Msg::MethodInherit => "(default)",
            Msg::MethodAvg => "Average",
            Msg::MethodMin => "Minimum",
            Msg::MethodMax => "Maximum",
            Msg::LogSize => "Maximum history size (MB)",
            Msg::DataFolder => "Settings and history folder",
            Msg::LocDefault => "AppData (default)",
            Msg::LocCustom => "Folder of my choice",
            Msg::LocPortable => "Portable (next to the program)",
            Msg::Browse => "Browse...",
            Msg::PickFolder => "Choose the folder for settings and history",
            Msg::ExportCsv => "Export history as CSV...",
            Msg::ExportBinary => "Export a copy of the binary file...",
            Msg::ExportHint => "CSV opens in Excel and similar programs. The binary file format is described in LOG_FORMAT.md, which also has a ready-made prompt for asking an AI to analyze it.",
            Msg::Exported => "Exported to",
            Msg::ErrExport => "Could not export. Check the destination folder.",
            Msg::AlertWhen => "When the value",
            Msg::AlertTrigger => "Alert at",
            Msg::AlertClear => "Clear at",
            Msg::AlertSustain => "Readings",
            Msg::AlertNone => "(none)",
            Msg::DirAbove => "goes above",
            Msg::DirBelow => "drops below",
            Msg::AlertHint => "An alert fires after that many readings in a row beyond \"Alert at\": a sound plays once and a notice appears next to the tray. It ends only when the value comes back past \"Clear at\".\n\nSet \"Clear at\" a little below \"Alert at\" (or a little above it, for \"drops below\" alerts). Example: alert at 90, clear at 80. With both equal, a value hovering at the limit alerts again and again.\n\nValues use the unit shown on each row.",
            Msg::ErrAlertNumber => "Not saved: every alert needs numbers in \"Alert at\" and \"Clear at\".",
            Msg::ErrHysteresis => "Not saved: \"Clear at\" must be below \"Alert at\" (above it, for \"drops below\" alerts).",
            Msg::PeekHotkey => "Keyboard shortcut (click and press the keys)",
            Msg::PeekCorner => "Screen corner",
            Msg::PeekMonitor => "Monitor",
            Msg::PeekFont => "Font size",
            Msg::PeekTest => "Test",
            Msg::PeekHint => "Press the shortcut once to see the current values, and again to hide them. Only sensors with \"Peek\" checked on the Sensors tab appear. \"Test\" shows and hides the window with the position and font chosen here; newly checked sensors appear after \"Apply\".",
            Msg::CornerTopLeft => "Top left",
            Msg::CornerTopRight => "Top right",
            Msg::CornerBottomLeft => "Bottom left",
            Msg::CornerBottomRight => "Bottom right",
            Msg::MonitorPrimary => "Primary",
            Msg::ErrHotkey => "The keyboard shortcut is already used by another program; choose another one.",
            Msg::NoData => "No readings yet",
            Msg::AlertTitle => "ChiliChippers alert",
            Msg::AlertDismiss => "(click to dismiss)",
            Msg::Apply => "Apply",
            Msg::Close => "Close",
            Msg::Welcome => "Welcome! ChiliChippers is already recording with these settings.",
            Msg::Saved => "Saved.",
            Msg::Adjusted => "\"Save every\" adjusted to a multiple of \"Read every\":",
            Msg::ErrNumber => "Not saved: fill the default intervals, the history size and the font size with whole numbers.",
            Msg::ErrFolder => "Not saved: choose a folder.",
            Msg::ErrLocation => "Could not use that folder (no write permission?). Nothing was moved.",
            Msg::ErrSave => "Could not save. Check the folder permissions and free disk space.",
            Msg::ErrAutostart => "\"Start with Windows\" could not be changed. If it was turned on while ChiliChippers ran as administrator, open it as administrator and click Apply again.",
            Msg::ConfirmShrink => "The new history size is smaller than the current one. The oldest records that do not fit will be discarded.\n\nContinue?",
            Msg::ConfirmMove => "Settings and history will be moved to the new folder.\n\nContinue?",
            Msg::ConfirmDriver => "CPU temperature depends on a third-party driver.\n\nWindows only gives this number to a driver installed in the system kernel. ChiliChippers uses PawnIO (pawnio.eu), which is open source and maintained by someone else. Before you continue:\n\n- The driver runs in the Windows kernel and is installed with administrator permission.\n- ChiliChippers will run as administrator, and Windows asks for confirmation when it starts.\n- Once installed, the driver can be used by any program running as administrator, including to change processor power limits.\n- Games with anti-cheat have blocked PawnIO: in 2025 FACEIT said the driver's certificate also signed cheat software. The author declared the problem solved in 2026, without independent confirmation.\n- Only Intel processors are read for now.\n\nNo other sensor depends on any of this.\n\nTurn on CPU temperature anyway?",
            Msg::AskInstall => "The PawnIO driver is not installed.\n\nYes: ChiliChippers downloads the official installer (version 2.2.0, 3.4 MB, from the author's GitHub), checks the file's integrity and opens it. Windows will ask for confirmation.\n\nNo: opens pawnio.eu in your browser so you can download and install it yourself.\n\nCancel: do not install now. CPU temperature stays without readings until the driver exists.",
            Msg::ConfirmElevate => "To read the CPU temperature, ChiliChippers has to restart as administrator. Windows will ask for confirmation.\n\nRestart now?",
            Msg::InstallerStarted => "PawnIO installer opened. When it finishes, click Apply again.",
            Msg::SiteOpened => "pawnio.eu opened in your browser. After installing, click Apply again.",
            Msg::ErrDownload => "Could not download or validate the PawnIO installer. Install it from pawnio.eu.",
            Msg::DriverPending => "CPU temperature stays without readings until PawnIO is installed and ChiliChippers runs as administrator.",
        },
        Lang::PtBr => match msg {
            Msg::MenuSettings => "Configurações...",
            Msg::MenuPeek => "Espiar os valores atuais",
            Msg::MenuExport => "Exportar histórico (CSV)...",
            Msg::MenuExit => "Sair",
            Msg::TipOk => "ChiliChippers: Chill your chips",
            Msg::TipLogUnavailable => "ChiliChippers: não foi possível gravar o histórico",
            Msg::TipConfigInvalid => "ChiliChippers: configuração inválida, usando os padrões",
            Msg::Title => "Configurações do ChiliChippers",
            Msg::TabGeneral => "Geral",
            Msg::TabSensors => "Sensores",
            Msg::TabAlerts => "Alertas",
            Msg::TabPeek => "Espiadinha",
            Msg::Autostart => "Iniciar com o Windows",
            Msg::Language => "Idioma",
            Msg::ColSensor => "Sensor (marcado = grava no histórico)",
            Msg::ColInspect => "Ler a cada (s)",
            Msg::ColLog => "Gravar a cada (s)",
            Msg::ColMethod => "Resumo",
            Msg::ColPeek => "Espiar",
            Msg::DefaultsRow => "Padrão para todos os sensores",
            Msg::SensorsHint => "Campo vazio usa o padrão. \"Gravar a cada\" deve ser múltiplo de \"Ler a cada\": as leituras de cada período são resumidas em um único valor gravado.",
            Msg::MethodInherit => "(padrão)",
            Msg::MethodAvg => "Média",
            Msg::MethodMin => "Mínimo",
            Msg::MethodMax => "Máximo",
            Msg::LogSize => "Tamanho máximo do histórico (MB)",
            Msg::DataFolder => "Pasta de configurações e histórico",
            Msg::LocDefault => "AppData (padrão)",
            Msg::LocCustom => "Pasta à minha escolha",
            Msg::LocPortable => "Portátil (ao lado do programa)",
            Msg::Browse => "Procurar...",
            Msg::PickFolder => "Escolha a pasta para configurações e histórico",
            Msg::ExportCsv => "Exportar histórico em CSV...",
            Msg::ExportBinary => "Exportar cópia do arquivo binário...",
            Msg::ExportHint => "O CSV abre no Excel e similares. O formato do arquivo binário está descrito em LOG_FORMAT.md, que também traz um prompt pronto para pedir a uma IA que o analise.",
            Msg::Exported => "Exportado para",
            Msg::ErrExport => "Não foi possível exportar. Confira a pasta de destino.",
            Msg::AlertWhen => "Quando o valor",
            Msg::AlertTrigger => "Alertar em",
            Msg::AlertClear => "Dispensar em",
            Msg::AlertSustain => "Leituras",
            Msg::AlertNone => "(nenhum)",
            Msg::DirAbove => "passar de",
            Msg::DirBelow => "cair abaixo de",
            Msg::AlertHint => "O alerta dispara depois desse número de leituras seguidas além de \"Alertar em\": toca um som uma vez e aparece um aviso perto da bandeja. Ele só termina quando o valor volta além de \"Dispensar em\".\n\nDeixe \"Dispensar em\" um pouco abaixo de \"Alertar em\" (ou um pouco acima, nos alertas de \"cair abaixo de\"). Exemplo: alertar em 90, dispensar em 80. Com os dois iguais, um valor oscilando no limite alerta sem parar.\n\nOs valores usam a unidade mostrada em cada linha.",
            Msg::ErrAlertNumber => "Não salvo: todo alerta precisa de números em \"Alertar em\" e \"Dispensar em\".",
            Msg::ErrHysteresis => "Não salvo: \"Dispensar em\" deve ficar abaixo de \"Alertar em\" (acima, nos alertas de \"cair abaixo de\").",
            Msg::PeekHotkey => "Atalho de teclado (clique e pressione as teclas)",
            Msg::PeekCorner => "Canto da tela",
            Msg::PeekMonitor => "Monitor",
            Msg::PeekFont => "Tamanho da fonte",
            Msg::PeekTest => "Testar",
            Msg::PeekHint => "Pressione o atalho uma vez para ver os valores atuais e outra para escondê-los. Só aparecem os sensores com \"Espiar\" marcado na aba Sensores. \"Testar\" mostra e esconde a janela com a posição e a fonte escolhidas aqui; sensores recém-marcados aparecem depois de \"Aplicar\".",
            Msg::CornerTopLeft => "Superior esquerdo",
            Msg::CornerTopRight => "Superior direito",
            Msg::CornerBottomLeft => "Inferior esquerdo",
            Msg::CornerBottomRight => "Inferior direito",
            Msg::MonitorPrimary => "Principal",
            Msg::ErrHotkey => "O atalho de teclado já é usado por outro programa; escolha outro.",
            Msg::NoData => "Ainda sem leituras",
            Msg::AlertTitle => "Alerta do ChiliChippers",
            Msg::AlertDismiss => "(clique para dispensar)",
            Msg::Apply => "Aplicar",
            Msg::Close => "Fechar",
            Msg::Welcome => "Bem-vindo! O ChiliChippers já está gravando com estas configurações.",
            Msg::Saved => "Salvo.",
            Msg::Adjusted => "\"Gravar a cada\" ajustado para múltiplo de \"Ler a cada\":",
            Msg::ErrNumber => "Não salvo: preencha os intervalos padrão, o tamanho do histórico e o tamanho da fonte com números inteiros.",
            Msg::ErrFolder => "Não salvo: escolha uma pasta.",
            Msg::ErrLocation => "Não foi possível usar essa pasta (sem permissão de escrita?). Nada foi movido.",
            Msg::ErrSave => "Não foi possível salvar. Confira as permissões da pasta e o espaço em disco.",
            Msg::ErrAutostart => "Não foi possível alterar \"Iniciar com o Windows\". Se ele foi ligado com o ChiliChippers rodando como administrador, abra-o como administrador e clique em Aplicar de novo.",
            Msg::ConfirmShrink => "O novo tamanho do histórico é menor que o atual. Os registros mais antigos que não couberem serão descartados.\n\nContinuar?",
            Msg::ConfirmMove => "As configurações e o histórico serão movidos para a nova pasta.\n\nContinuar?",
            Msg::ConfirmDriver => "A temperatura da CPU depende de um driver de terceiros.\n\nO Windows só entrega esse número a um driver instalado no núcleo do sistema. O ChiliChippers usa o PawnIO (pawnio.eu), de código aberto e mantido por outra pessoa. Antes de continuar, saiba que:\n\n- O driver roda no núcleo do Windows e é instalado com permissão de administrador.\n- O ChiliChippers passa a rodar como administrador, e o Windows pede confirmação ao abri-lo.\n- Depois de instalado, o driver pode ser usado por qualquer programa que rode como administrador, inclusive para alterar limites de potência do processador.\n- Jogos com anti-cheat já bloquearam o PawnIO: em 2025 o FACEIT afirmou que o certificado do driver também assinava programas de trapaça. O autor declarou o problema resolvido em 2026, sem confirmação independente.\n- Por enquanto só processadores Intel são lidos.\n\nNenhum outro sensor depende disso.\n\nLigar a temperatura da CPU mesmo assim?",
            Msg::AskInstall => "O driver PawnIO não está instalado.\n\nSim: o ChiliChippers baixa o instalador oficial (versão 2.2.0, 3,4 MB, do GitHub do autor), confere a integridade do arquivo e o abre. O Windows vai pedir confirmação.\n\nNão: abre pawnio.eu no navegador para você baixar e instalar por conta própria.\n\nCancelar: não instala agora. A temperatura da CPU fica sem leitura até o driver existir.",
            Msg::ConfirmElevate => "Para ler a temperatura da CPU, o ChiliChippers precisa reiniciar como administrador. O Windows vai pedir confirmação.\n\nReiniciar agora?",
            Msg::InstallerStarted => "Instalador do PawnIO aberto. Quando ele terminar, clique em Aplicar de novo.",
            Msg::SiteOpened => "pawnio.eu aberto no navegador. Depois de instalar, clique em Aplicar de novo.",
            Msg::ErrDownload => "Não foi possível baixar ou validar o instalador do PawnIO. Instale por pawnio.eu.",
            Msg::DriverPending => "A temperatura da CPU fica sem leitura até o PawnIO estar instalado e o ChiliChippers rodar como administrador.",
        },
    }
}

pub fn sensor_name(lang: Lang, kind: SensorKind) -> &'static str {
    match (lang, kind) {
        (Lang::En, SensorKind::CpuTotal) => "CPU usage (total)",
        (Lang::En, SensorKind::CpuCore) => "CPU usage (each core)",
        (Lang::En, SensorKind::CpuFreq) => "CPU frequency (no turbo)",
        (Lang::En, SensorKind::RamUsed) => "RAM in use",
        (Lang::En, SensorKind::Commit) => "Committed memory",
        (Lang::En, SensorKind::VolumeUsed) => "Disk space used (each drive)",
        (Lang::En, SensorKind::DiskRead) => "Disk read (each drive)",
        (Lang::En, SensorKind::DiskWrite) => "Disk write (each drive)",
        (Lang::En, SensorKind::NetUp) => "Network upload",
        (Lang::En, SensorKind::NetDown) => "Network download",
        (Lang::En, SensorKind::GpuTemp) => "GPU temperature",
        (Lang::En, SensorKind::GpuUsage) => "GPU usage",
        (Lang::En, SensorKind::GpuMemory) => "GPU memory in use",
        (Lang::En, SensorKind::Battery) => "Battery charge",
        (Lang::En, SensorKind::CpuTemp) => "CPU temperature (needs the PawnIO driver)",
        (Lang::PtBr, SensorKind::CpuTotal) => "Uso de CPU (total)",
        (Lang::PtBr, SensorKind::CpuCore) => "Uso de CPU (cada núcleo)",
        (Lang::PtBr, SensorKind::CpuFreq) => "Frequência da CPU (sem turbo)",
        (Lang::PtBr, SensorKind::RamUsed) => "RAM em uso",
        (Lang::PtBr, SensorKind::Commit) => "Memória comprometida",
        (Lang::PtBr, SensorKind::VolumeUsed) => "Espaço em disco usado (cada unidade)",
        (Lang::PtBr, SensorKind::DiskRead) => "Leitura de disco (cada unidade)",
        (Lang::PtBr, SensorKind::DiskWrite) => "Escrita de disco (cada unidade)",
        (Lang::PtBr, SensorKind::NetUp) => "Upload de rede",
        (Lang::PtBr, SensorKind::NetDown) => "Download de rede",
        (Lang::PtBr, SensorKind::GpuTemp) => "Temperatura da GPU",
        (Lang::PtBr, SensorKind::GpuUsage) => "Uso da GPU",
        (Lang::PtBr, SensorKind::GpuMemory) => "Memória da GPU em uso",
        (Lang::PtBr, SensorKind::Battery) => "Carga da bateria",
        (Lang::PtBr, SensorKind::CpuTemp) => "Temperatura da CPU (exige o driver PawnIO)",
    }
}

/// Os sensores na ordem alfabética dos nomes neste idioma.
pub fn sorted_kinds(lang: Lang) -> Vec<SensorKind> {
    let mut kinds = SensorKind::ALL.to_vec();
    kinds.sort_by_key(|&kind| sensor_name(lang, kind).to_lowercase());
    kinds
}

/// Nome curto, para a espiadinha e o aviso de alerta.
fn short_name(lang: Lang, kind: SensorKind) -> &'static str {
    match (lang, kind) {
        (_, SensorKind::CpuTotal) => "CPU",
        (Lang::En, SensorKind::CpuCore) => "Core",
        (Lang::PtBr, SensorKind::CpuCore) => "Núcleo",
        (Lang::En, SensorKind::CpuFreq) => "CPU freq",
        (Lang::PtBr, SensorKind::CpuFreq) => "Freq CPU",
        (_, SensorKind::RamUsed) => "RAM",
        (Lang::En, SensorKind::Commit) => "Committed",
        (Lang::PtBr, SensorKind::Commit) => "Comprometida",
        (Lang::En, SensorKind::VolumeUsed) => "Disk used",
        (Lang::PtBr, SensorKind::VolumeUsed) => "Disco usado",
        (Lang::En, SensorKind::DiskRead) => "Disk read",
        (Lang::PtBr, SensorKind::DiskRead) => "Disco leitura",
        (Lang::En, SensorKind::DiskWrite) => "Disk write",
        (Lang::PtBr, SensorKind::DiskWrite) => "Disco escrita",
        (Lang::En, SensorKind::NetUp) => "Net up",
        (Lang::PtBr, SensorKind::NetUp) => "Rede envio",
        (Lang::En, SensorKind::NetDown) => "Net down",
        (Lang::PtBr, SensorKind::NetDown) => "Rede receb.",
        (_, SensorKind::GpuTemp) => "GPU temp",
        (Lang::En, SensorKind::GpuUsage) => "GPU usage",
        (Lang::PtBr, SensorKind::GpuUsage) => "GPU uso",
        (Lang::En, SensorKind::GpuMemory) => "GPU memory",
        (Lang::PtBr, SensorKind::GpuMemory) => "GPU memória",
        (Lang::En, SensorKind::Battery) => "Battery",
        (Lang::PtBr, SensorKind::Battery) => "Bateria",
        (_, SensorKind::CpuTemp) => "CPU temp",
    }
}

/// Nome de uma leitura, com a instância quando o sensor tem várias.
pub fn reading_name(lang: Lang, kind: SensorKind, instance: &[u8; 16], label: &str) -> String {
    let base = short_name(lang, kind);
    match kind {
        SensorKind::CpuCore => format!("{base} {}", u32::from_le_bytes([instance[0], instance[1], instance[2], instance[3]])),
        _ if instance.iter().all(|&b| b == 0) => base.to_string(),
        _ => format!("{base} {label}"),
    }
}

/// Texto da estimativa de quanto histórico cabe no arquivo.
pub fn estimate_text(lang: Lang, days: f64, values_per_day: f64) -> String {
    if values_per_day <= 0.0 {
        return match lang {
            Lang::En => "No sensor is being saved to history.".into(),
            Lang::PtBr => "Nenhum sensor está sendo gravado no histórico.".into(),
        };
    }
    let span = match (lang, days) {
        (Lang::En, d) if d >= 3650.0 => "more than 10 years".to_string(),
        (Lang::PtBr, d) if d >= 3650.0 => "mais de 10 anos".to_string(),
        (Lang::En, d) if d >= 2.0 => format!("about {d:.0} days"),
        (Lang::PtBr, d) if d >= 2.0 => format!("cerca de {d:.0} dias"),
        (Lang::En, d) => format!("about {:.0} hours", d * 24.0),
        (Lang::PtBr, d) => format!("cerca de {:.0} horas", d * 24.0),
    };
    match lang {
        Lang::En => format!(
            "This size holds {span} of history with the computer always on ({values_per_day:.0} values saved per day with the current sensors). After that, the oldest values give way to the new ones."
        ),
        Lang::PtBr => format!(
            "Este tamanho guarda {span} de histórico com o computador sempre ligado ({values_per_day:.0} valores gravados por dia com os sensores atuais). Depois disso, os valores mais antigos dão lugar aos novos."
        ),
    }
}
