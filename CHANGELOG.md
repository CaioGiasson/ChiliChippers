# Changelog

Todas as versões publicadas do ChiliChippers, da mais nova para a mais antiga. As versões seguem o [versionamento semântico](https://semver.org/lang/pt-BR/); o executável de cada uma fica na [página de Releases](https://github.com/CaioGiasson/ChiliChippers/releases).

## Ainda não publicado

Mudanças que já estão na `main` e entram na próxima versão.

### Nomes dos sensores

- "RAM em uso" passa a "Memória - Em uso" e "Memória comprometida" a "Memória - Comprometida" (em inglês, "Memory - Used" e "Memory - Committed"), para as duas ficarem juntas na lista. Os nomes no arquivo de configuração e no histórico (`ram_used`, `commit`) não mudam.

### Bandeja

- Iniciado pelo Windows antes de a barra de tarefas existir (o que acontece ao sair da sessão e entrar de novo), o programa ficava rodando sem ícone. Agora ele insiste a cada 2 segundos, por até 5 minutos, até o ícone entrar.
- Rodando como administrador, o programa não recebia o aviso do Explorer de que a barra de tarefas foi recriada, nem o pedido de uma segunda execução para abrir a janela: o Windows barra mensagens de programas comuns para programas elevados. As duas mensagens passaram a ser aceitas.

### Exportação

- O CSV pode ser limitado a um período. Na aba Geral há dois campos de data, com a última semana sugerida; na linha de comando, `--from AAAA-MM-DD` e `--to AAAA-MM-DD`. Sem período, sai o histórico inteiro, como antes.
- A linha de status informa quantos registros foram exportados.
- "Exportar histórico" no menu da bandeja abre a janela na aba Geral, para o período ser escolhido, em vez de perguntar direto onde salvar.

### Janela de configurações

- A linha de status ganha destaque: faixa verde quando a ação deu certo (some depois de 4 segundos; o texto fica) e faixa vermelha quando não deu.

### Espiadinha

- As linhas podem ser arrastadas com o mouse para mudar a ordem, que fica gravada em `[peek] order` do `chilichippers.toml`. Um clique sem arrastar continua fechando a espiadinha, e o botão **Ordem alfabética** desfaz a ordem escolhida. Uma linha que não está na tela na hora do arrasto (disco removido, sensor ainda sem leitura) mantém a posição gravada. O arrasto termina sozinho se o botão for solto fora do alcance do programa ou se a espiadinha for fechada pelo atalho.

## 0.1.2 (18/12/2026)

Correções de robustez e de segurança. Nenhum sensor ou tela nova.

### Configuração

- Um `chilichippers.toml` com `schema_version` mais novo que o do programa é tratado como arquivo que não pode ser lido: o programa roda com os padrões e não mexe no arquivo. Se você clicar em **Aplicar** mesmo assim, o arquivo mais novo é antes guardado como `chilichippers.toml.v<número>`.

### Início com o Windows

- Desligar a temperatura da CPU, ou o próprio "Iniciar com o Windows", com o programa aberto sem privilégio de administrador não cria mais um segundo início. Antes, a tarefa agendada não podia ser removida e o programa ainda gravava o valor em `Run`: no login seguinte ele era iniciado duas vezes. Agora a tarefa fica como único início e, quando o pedido era desligar, a linha de status avisa que é preciso abrir o programa como administrador.

### Histórico

- Um `history.cclog` com cabeçalho de CRC válido e capacidade absurda é recusado como qualquer outro arquivo ilegível. Antes, a conta do tamanho esperado estourava.
- Uma gravação que falha com o programa rodando passa a aparecer na dica do ícone da bandeja, que volta ao normal quando a gravação seguinte dá certo. Antes, só a falha ao abrir o arquivo era avisada. O aviso de configuração inválida não some junto.
- Um `history.cclog` que não pôde ser aberto (preso por outro programa, sem permissão) não é mais renomeado para `history.bad-<número>`: só o arquivo que foi lido e não é um histórico válido recebe esse nome.

### Segurança

- O instalador do PawnIO é baixado para uma pasta criada na hora (`%TEMP%\ChiliChippers-setup-<aleatório>`) e fica travado desde a conferência do SHA-256 até o Windows iniciá-lo. Antes, a pasta tinha nome fixo e o arquivo ficava destravado: outro programa do mesmo usuário poderia trocar o arquivo, ou redirecionar a pasta, nesse intervalo e ser executado como administrador. A proteção termina quando o instalador começa a rodar.
- A pasta de uma instalação anterior é apagada antes de cada download.

### Testes

- A variável de ambiente `CHILICHIPPERS_NO_AUTOSTART` impede o programa de ler ou alterar o início com o Windows. Existe para os roteiros de `tests/windows`: sem ela, uma cópia de teste regravava o valor em `Run` do usuário apontando para si mesma.

## 0.1.1 (18/12/2026)

Sem mudança de comportamento no programa.

- O código-fonte do módulo do PawnIO embutido (`IntelMSR.p`) passa a acompanhar o repositório e cada versão publicada.
- Avisos de terceiros com o aviso de copyright do módulo.
- Uma função interna de leitura da GPU passa a declarar a exigência que faz a quem a chama.

## 0.1.0 (17/12/2026)

Primeira versão pública. O executável é compilado pelo GitHub Actions e publicado com atestado de origem.

### Sensores

- Uso de CPU total e por núcleo, frequência da CPU.
- RAM em uso e memória comprometida.
- Espaço usado, leitura e escrita por unidade de disco.
- Upload e download de rede.
- Temperatura, uso e memória da GPU, lidos do próprio Windows (NVIDIA, AMD e Intel).
- Carga da bateria.
- Temperatura da CPU em processadores Intel, opcional, pelo driver PawnIO, com aviso antes de ligar.

### Funcionalidades

- Ícone na bandeja, janela de configurações com abas, interface em português e inglês.
- Histórico em arquivo circular de tamanho configurável, com estimativa de quantos dias cabem.
- Intervalo de leitura e intervalo de gravação por sensor, com resumo por média, mínimo ou máximo.
- Alertas com valor de disparo, valor de dispensa e número de leituras seguidas; som único e aviso perto da bandeja.
- Espiadinha por atalho de teclado, com canto, monitor e tamanho de fonte configuráveis.
- Exportação do histórico em CSV ou cópia binária, pela tela, pelo menu ou por `--export-csv`.
- Início com o Windows; pasta de dados padrão, personalizada ou portátil.
