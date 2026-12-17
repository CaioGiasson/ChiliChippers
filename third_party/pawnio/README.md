# Módulo do PawnIO

`IntelMSR.bin` é o módulo oficial do [PawnIO](https://pawnio.eu) que lê registradores do processador Intel. O ChiliChippers o embute no executável e o entrega ao driver PawnIO para ler a temperatura da CPU. Sem o driver instalado, o arquivo não é usado.

| | |
|---|---|
| Origem | https://github.com/namazso/PawnIO.Modules, release 0.2.12, arquivo `release_0_2_12.zip` |
| Código-fonte | https://github.com/namazso/PawnIO.Modules/blob/0.2.12/IntelMSR.p (na etiqueta da release embutida) |
| Licença | LGPL-2.1-or-later (texto em `COPYING`, vindo do mesmo pacote) |
| SHA-256 do pacote | `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d` |
| SHA-256 do módulo | `30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12` |

O arquivo é assinado pelo autor do PawnIO e não pode ser alterado: o driver oficial recusa módulo sem a assinatura dele. Para atualizar, baixe o pacote de uma release mais nova, substitua o arquivo e ajuste esta tabela e o teste `module_is_the_pinned_release`.

O driver PawnIO em si não faz parte deste repositório. Ele é instalado pelo usuário, depois de um aviso, pelo instalador oficial.