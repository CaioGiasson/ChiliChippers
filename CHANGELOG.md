# Changelog

Todas as versões publicadas do ChiliChippers, da mais nova para a mais antiga. As versões seguem o [versionamento semântico](https://semver.org/lang/pt-BR/); o executável de cada uma fica na [página de Releases](https://github.com/CaioGiasson/ChiliChippers/releases).

## Ainda não publicado

Mudanças que já estão na `main` e entram na próxima versão.

### Configuração

- Um `chilichippers.toml` com `schema_version` mais novo que o do programa é tratado como arquivo que não pode ser lido: o programa roda com os padrões e não mexe no arquivo.

### Histórico

- Um `history.cclog` com cabeçalho de CRC válido e capacidade absurda é recusado como qualquer outro arquivo ilegível. Antes, a conta do tamanho esperado estourava.
- Uma gravação que falha com o programa rodando passa a aparecer na dica do ícone da bandeja, que volta ao normal quando a gravação seguinte dá certo. Antes, só a falha ao abrir o arquivo era avisada.

### Segurança

- O instalador do PawnIO baixado pelo programa fica travado desde a conferência do SHA-256 até o Windows iniciá-lo. Antes, outro programa do mesmo usuário poderia trocar o arquivo nesse intervalo e ser executado como administrador.
- Um arquivo deixado por uma tentativa anterior é apagado antes de cada download.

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
