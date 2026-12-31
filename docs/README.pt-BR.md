<div align="center">

[简体中文](../README.md) · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · **Português (Brasil)**

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Monitore o computador, anote tarefas e acompanhe seus servidores em um pequeno painel na área de trabalho.**

[Instalação](#download-e-primeira-execução) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![Monitor, tarefas e seleção de idioma no tema claro e modo Mini no tema escuro](images/overview.png)

<sub>Quatro visualizações da mesma janela com dados de exemplo.</sub>

⭐ Se o PulsePad ajuda você, dê uma [estrela no GitHub](https://github.com/1137725141/pulse_pad) para que mais pessoas o conheçam.

Na primeira vez, o PulsePad abre em inglês. Escolha um dos oito idiomas em **Settings → Language** (Ajustes → Idioma). A mudança é imediata e sua escolha fica salva.

<sub>English · 简体中文 · 繁體中文 · 日本語 · 한국어 · Español · Français · Português (Brasil)</sub>

</div>

## Primeiros passos

- **[Investigar lentidão](guide.en.md#compare-the-last-minute)** Em **Monitor**, passe o mouse sobre um gráfico para comparar CPU, memória e rede no mesmo instante dos últimos **60 segundos**. Abra CPU ou Memória para ver os 10 primeiros. Clique no nome e depois em **+ Fixar** para fixá-lo. É possível fixar até três itens.

- **[Conferir disco e tráfego](guide.en.md#follow-disk-usage)** Em **Disco**, explore as cinco maiores subpastas de cada nível. [Rede](guide.en.md#network-and-traffic) mostra os cinco aplicativos com maior tráfego em tempo real e listas separadas de envios e downloads de hoje ou do mês.

- **[Transformar um trecho em tarefa](guide.en.md#clipboard-and-privacy)** Em **Notas → Cópias**, escolha **+ Tarefa** ou **+ Nota** ao lado do texto copiado. Clique no relógio ao lado da tarefa para criar um lembrete recorrente ou iniciar uma sessão de foco.

- **[Usar uma só linha](guide.en.md#mini-pill)** Clique em **−** ao lado da engrenagem ou clique duas vezes na área vazia da barra de título para entrar no modo **Mini**. Clique na CPU, na memória ou na velocidade da rede para abrir os detalhes. Outro clique duplo restaura o painel.

- **[Verificar um servidor](vps.en.md)** Acompanhe até três máquinas em **VPS**. Clique na latência para ver os últimos cinco minutos de conexão. O agente opcional de somente leitura permite consultar até 24 horas de uso de recursos, os principais processos e as cotas de tráfego.

O painel tem 320 pixels lógicos de largura, ou 272 no modo compacto. Use o sol ou a lua para mudar de tema ou acompanhe a aparência do sistema. Cada tema mantém sua própria opacidade.

## Download e primeira execução

Baixe o arquivo da sua plataforma pelos links acima e o **SHA256SUMS.txt** da mesma [versão](https://github.com/1137725141/pulse_pad/releases/latest). Abra o terminal na pasta de download. O monitor local e o bloco de notas funcionam sem conta ou servidor.

### Ubuntu · x86_64

O comando só inicia o PulsePad se a verificação for bem-sucedida. Para adicionar um ícone ao menu de aplicativos, consulte a [instalação pelo código-fonte](development.en.md#ubuntu).

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

Baixe **`pulse_pad-windows-x86_64.exe`** e o arquivo de somas da mesma versão. Abra o PowerShell na pasta de downloads e execute os comandos abaixo. Após a verificação, clique duas vezes no executável. Não é preciso instalar o Rust. Use uma pasta com permissão de gravação para atualizar pelo aplicativo.

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

O executável ainda não tem assinatura digital. Confira a origem e a soma de verificação e siga as orientações de segurança do Windows. Os dados ficam em `%LOCALAPPDATA%\PulsePad`. No Windows, você vê as velocidades em tempo real, o tráfego total e o histórico dos últimos sete dias. Os rankings por aplicativo estão disponíveis apenas no Ubuntu e no macOS.

### macOS · Apple Silicon

Na primeira instalação, verifique o arquivo `PulsePad-macos-arm64.tar.gz`.

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

Quando aparecer `OK`, descompacte o arquivo, arraste **PulsePad.app** para Aplicativos e abra o app. Ele usa uma assinatura ad hoc e não passou pela notarização da Apple. Se o macOS bloquear a primeira execução, confirme que confia na origem antes de escolher **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim**.

Nas três plataformas, clique na engrenagem e em **Atualizações** para buscar atualizações. Abrir o PulsePad novamente mostra ou oculta a janela existente.

## Atalhos do teclado

Com a janela em foco, use `Ctrl+1`, `Ctrl+2` e `Ctrl+3` para acessar as abas Monitor, Notas e VPS. No Mac, também dá para usar `⌘` no lugar de `Ctrl` nos atalhos abaixo.

- `Ctrl+T` adiciona uma tarefa, `Ctrl+N` cria uma nota e `Ctrl+F` pesquisa nas tarefas, nas notas e no histórico da área de transferência.
- `Ctrl+Shift+P` ativa ou desativa o modo de privacidade. Durante o compartilhamento de tela, ele oculta as anotações, os dados das máquinas e os nomes dos processos e pausa o registro da área de transferência.

## Dados e privacidade

- **No dispositivo.** Configurações, tarefas, notas e favoritos ficam em arquivos locais sem criptografia. O histórico guarda até 25 entradas de texto simples. As temporárias são descartadas ao sair do app. Clique em **Pausa 10 min** antes de copiar conteúdo sensível.
- **Conexões.** Você pode desativar a verificação de atualizações no GitHub ao iniciar. O monitoramento de VPS e os testes de rede são opcionais. Para medir a latência, use a porta de um serviço que já esteja no seu servidor. Conecte o agente por uma rede privada criptografada como o Tailscale. Mantenha a porta do agente e o token de acesso fora do alcance público.

## Uso de recursos

O PulsePad usa Rust, renderização por software com Slint e contadores nativos do sistema. Cada célula mostra o **uso médio de CPU em um núcleo / pico de memória do processo** no [Desktop CI da v1.9.0](development.en.md#reading-the-benchmarks).

| Modo | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Painel escuro | 0,197% / 22,01 MB | 1,106% / 24,73 MB |
| Mini | 0,115% / 21,99 MB | 0,378% / 19,07 MB |
| Oculto | 0,033% / 22,38 MB | 0,133% / 24,68 MB |

Cada execução teve 10 segundos de aquecimento e pelo menos 61 segundos de medição. O Linux informa o VmHWM e o macOS, o pico de memória física atribuída ao processo. Os resultados variam conforme o hardware, o sistema e a carga.

## Saiba mais

[Guia do aplicativo](guide.en.md) · [Configuração e diagnóstico de VPS](vps.en.md) · [Compilação e desempenho](development.en.md) (guias em inglês) · [Relatar um problema](https://github.com/1137725141/pulse_pad/issues)

Informe a versão do aplicativo, o sistema e os passos para reproduzir o problema. Oculte dados pessoais nas capturas e evite anexar arquivos de configuração ou notas.

## Licença

O PulsePad é distribuído sob a Licença Pública Geral GNU, versão 3 exclusivamente (GPL-3.0-only). Os componentes e recursos de terceiros mantêm suas respectivas licenças.

[Licença completa](../LICENSE) · [Avisos de terceiros](../THIRD_PARTY_NOTICES.md) · [Licenças e código-fonte correspondente](licensing.md)
